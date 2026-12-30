//! Ultra-fast parallel disk indexing engine:
//! 1. Windows NTFS MFT/USN enumeration (`FSCTL_ENUM_USN_DATA`, 1 MB buffer)
//!    - Uses a fast u64 FxHasher instead of SipHash
//!    - Only indexes *directories* in the HashMap; files go straight into a flat Vec
//! 2. Zero-copy `Arc<Vec<FileEntry>>` delivery to UI + background cache write (zero cloning!)
//! 3. Multi-threaded parallel `FindFirstFileExW` fallback (`FindExInfoBasic` + `FIND_FIRST_EX_LARGE_FETCH`)

use std::collections::HashMap;
use std::fs::{self, File};
use std::hash::{BuildHasherDefault, Hasher};
use std::io::{BufReader, BufWriter, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use crossbeam_channel::Sender;

use crate::model::{index_cache_path, FileEntry};
use crate::platform::list_drives;

const CACHE_MAGIC: &[u8; 8] = b"SDFDB001";

/// Fast non-cryptographic hasher for integer FRN keys (5x+ faster than SipHash).
#[derive(Default)]
struct FxHasher(u64);

impl Hasher for FxHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h = (h.rotate_left(5) ^ (b as u64)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
        self.0 = h;
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type FxHashMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;

#[derive(Debug)]
pub enum IndexEvent {
    Status(String),
    LoadedFromCache(Arc<Vec<FileEntry>>),
    ReplaceAll(Arc<Vec<FileEntry>>),
    ScanFinished(usize),
}

pub fn load_cache() -> Option<Vec<FileEntry>> {
    let path = index_cache_path();
    let file = File::open(&path).ok()?;
    let mut r = BufReader::with_capacity(1024 * 1024, file);
    let mut magic = [0u8; 8];
    r.read_exact(&mut magic).ok()?;
    if &magic != CACHE_MAGIC {
        return None;
    }
    let mut buf4 = [0u8; 4];
    r.read_exact(&mut buf4).ok()?;
    let count = u32::from_le_bytes(buf4) as usize;
    let mut entries = Vec::with_capacity(count.min(3_000_000));

    let mut buf8 = [0u8; 8];
    let mut buf2 = [0u8; 2];
    let mut buf1 = [0u8; 1];
    let mut str_buf = Vec::with_capacity(512);

    for _ in 0..count {
        r.read_exact(&mut buf1).ok()?;
        let is_dir = buf1[0] != 0;

        r.read_exact(&mut buf8).ok()?;
        let size = u64::from_le_bytes(buf8);

        r.read_exact(&mut buf8).ok()?;
        let modified_unix = i64::from_le_bytes(buf8);

        r.read_exact(&mut buf2).ok()?;
        let name_len = u16::from_le_bytes(buf2) as usize;
        str_buf.resize(name_len, 0);
        r.read_exact(&mut str_buf).ok()?;
        let name = String::from_utf8_lossy(&str_buf).into_owned();

        r.read_exact(&mut buf2).ok()?;
        let dir_len = u16::from_le_bytes(buf2) as usize;
        str_buf.resize(dir_len, 0);
        r.read_exact(&mut str_buf).ok()?;
        let dir = String::from_utf8_lossy(&str_buf).into_owned();

        entries.push(FileEntry::new(name, dir, size, modified_unix, is_dir));
    }

    Some(entries)
}

pub fn save_cache(entries: &[FileEntry]) {
    let path = index_cache_path();
    let tmp = path.with_extension("tmp");
    let Ok(file) = File::create(&tmp) else {
        return;
    };
    let mut w = BufWriter::with_capacity(1024 * 1024, file);
    if w.write_all(CACHE_MAGIC).is_err() {
        return;
    }
    let count = entries.len().min(u32::MAX as usize) as u32;
    if w.write_all(&count.to_le_bytes()).is_err() {
        return;
    }
    for e in entries.iter().take(count as usize) {
        let nb = e.name.as_bytes();
        let db = e.dir.as_bytes();
        if nb.len() > u16::MAX as usize || db.len() > u16::MAX as usize {
            continue;
        }
        let _ = w.write_all(&[if e.is_dir { 1 } else { 0 }]);
        let _ = w.write_all(&e.size.to_le_bytes());
        let _ = w.write_all(&e.modified_unix.to_le_bytes());
        let _ = w.write_all(&(nb.len() as u16).to_le_bytes());
        let _ = w.write_all(nb);
        let _ = w.write_all(&(db.len() as u16).to_le_bytes());
        let _ = w.write_all(db);
    }
    let _ = w.flush();
    drop(w);
    let _ = fs::rename(&tmp, &path);
}

pub fn start_scan_thread(
    tx: Sender<IndexEvent>,
    cancel: Arc<AtomicBool>,
    load_cache_first: bool,
) {
    thread::spawn(move || {
        if load_cache_first {
            let t0 = Instant::now();
            if let Some(cached) = load_cache() {
                if !cached.is_empty() {
                    let n = cached.len();
                    let arc = Arc::new(cached);
                    let _ = tx.send(IndexEvent::LoadedFromCache(arc));
                    let _ = tx.send(IndexEvent::Status(format!(
                        "好家伙，已加载缓存 {} 个项目 · {:.2}s（设置里可重扫）",
                        n,
                        t0.elapsed().as_secs_f32()
                    )));
                    return;
                }
            }
        }

        let t0 = Instant::now();
        let drives = list_drives();
        let labels: String = drives
            .iter()
            .filter_map(|d| d.chars().next())
            .map(|c| format!("{}:", c))
            .collect::<Vec<_>>()
            .join(" ");
        let _ = tx.send(IndexEvent::Status(format!(
            "别催，正在翻你那乱七八糟的硬盘... ({})",
            labels
        )));

        // One worker thread per drive in parallel
        let mut handles = Vec::with_capacity(drives.len());
        for drive in drives {
            let cancel_c = cancel.clone();
            handles.push(thread::spawn(move || {
                #[cfg(windows)]
                {
                    if let Some(usn) = scan_drive_ntfs_usn(&drive) {
                        if !usn.is_empty() {
                            return (usn, true);
                        }
                    }
                    let walked = scan_drive_win32_fast(&drive, &cancel_c);
                    (walked, false)
                }
                #[cfg(not(windows))]
                {
                    let _ = cancel_c;
                    (Vec::new(), false)
                }
            }));
        }

        let mut all_entries: Vec<FileEntry> = Vec::with_capacity(500_000);
        let mut used_usn_count = 0usize;
        let mut walk_count = 0usize;
        for h in handles {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            if let Ok((list, is_usn)) = h.join() {
                if is_usn {
                    used_usn_count += 1;
                } else {
                    walk_count += 1;
                }
                all_entries.extend(list);
            }
        }

        if cancel.load(Ordering::Relaxed) {
            return;
        }

        let total = all_entries.len();
        let elapsed = t0.elapsed().as_secs_f32();
        let mode_note = if used_usn_count > 0 && walk_count == 0 {
            "NTFS USN 秒扫"
        } else if used_usn_count > 0 {
            "混合模式: USN+遍历"
        } else {
            "普通遍历，以管理员运行可启用 USN 秒扫"
        };

        // Zero-copy Arc sharing between UI and background cache writer!
        let arc = Arc::new(all_entries);
        let arc_for_cache = arc.clone();
        let _ = tx.send(IndexEvent::ReplaceAll(arc));
        let _ = tx.send(IndexEvent::ScanFinished(total));
        let _ = tx.send(IndexEvent::Status(if total > 10_000 {
            format!("好家伙，一共 {} 个，你自己慢慢翻吧。（{} · {:.2}s）", total, mode_note, elapsed)
        } else {
            format!("全在这了，就这？一共 {} 个（{} · {:.2}s）", total, mode_note, elapsed)
        }));

        thread::spawn(move || {
            save_cache(&arc_for_cache);
        });
    });
}

#[inline]
fn should_skip_dir(name: &str) -> bool {
    name.eq_ignore_ascii_case("$recycle.bin")
        || name.eq_ignore_ascii_case("system volume information")
}

#[cfg(windows)]
#[inline]
fn filetime_to_unix(ft: windows_sys::Win32::Foundation::FILETIME) -> i64 {
    let ticks = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
    const WINDOWS_TO_UNIX_EPOCH_100NS: u64 = 116_444_736_000_000_000;
    if ticks <= WINDOWS_TO_UNIX_EPOCH_100NS {
        0
    } else {
        ((ticks - WINDOWS_TO_UNIX_EPOCH_100NS) / 10_000_000) as i64
    }
}

/// Fast Windows directory traversal using `FindFirstFileExW` (`FindExInfoBasic` + `FIND_FIRST_EX_LARGE_FETCH`).
#[cfg(windows)]
fn scan_drive_win32_fast(root: &str, cancel: &Arc<AtomicBool>) -> Vec<FileEntry> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FIND_FIRST_EX_LARGE_FETCH,
        WIN32_FIND_DATAW,
    };

    let mut out = Vec::with_capacity(150_000);
    let clean_root = root.trim_end_matches('\\').to_string();
    let mut stack = vec![(format!("{}\\", clean_root), format!("{}\\", clean_root.to_lowercase()))];

    const MAX_PER_DRIVE: usize = 1_500_000;

    while let Some((dir, dir_lower)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) || out.len() >= MAX_PER_DRIVE {
            break;
        }
        let pattern = if dir.ends_with('\\') {
            format!("{}*", dir)
        } else {
            format!("{}\\*", dir)
        };
        let wide_pat: Vec<u16> = OsStr::new(&pattern)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut fd: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
        let hfind = unsafe {
            FindFirstFileExW(
                wide_pat.as_ptr(),
                FindExInfoBasic,
                &mut fd as *mut _ as *mut _,
                FindExSearchNameMatch,
                std::ptr::null(),
                FIND_FIRST_EX_LARGE_FETCH,
            )
        };
        if hfind == INVALID_HANDLE_VALUE {
            continue;
        }

        let store_dir = if dir.len() > 3 {
            dir.trim_end_matches('\\').to_string()
        } else {
            dir.clone()
        };
        let store_dir_lower = if dir_lower.len() > 3 {
            dir_lower.trim_end_matches('\\').to_string()
        } else {
            dir_lower.clone()
        };

        loop {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let len = fd
                .cFileName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(fd.cFileName.len());
            let name = String::from_utf16_lossy(&fd.cFileName[..len]);

            if name != "." && name != ".." {
                let attrs = fd.dwFileAttributes;
                let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
                let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;

                if !(is_dir && (is_reparse || should_skip_dir(&name))) {
                    let size = if is_dir {
                        0
                    } else {
                        ((fd.nFileSizeHigh as u64) << 32) | (fd.nFileSizeLow as u64)
                    };
                    let modified_unix = filetime_to_unix(fd.ftLastWriteTime);

                    if is_dir {
                        let child = if store_dir.ends_with('\\') {
                            format!("{}{}", store_dir, name)
                        } else {
                            format!("{}\\{}", store_dir, name)
                        };
                        let child_lower = child.to_lowercase();
                        stack.push((child, child_lower));
                    }

                    out.push(FileEntry::new_with_dir_lower(
                        name,
                        store_dir.clone(),
                        store_dir_lower.clone(),
                        size,
                        modified_unix,
                        is_dir,
                    ));
                    if out.len() >= MAX_PER_DRIVE {
                        break;
                    }
                }
            }

            if unsafe { FindNextFileW(hfind, &mut fd) } == 0 {
                break;
            }
        }

        unsafe {
            FindClose(hfind);
        }
    }

    out
}

/// Ultra-fast Windows NTFS MFT/USN enumeration via `FSCTL_ENUM_USN_DATA`:
/// - Uses 1 MB kernel buffer
/// - Only stores *directories* in the FxHashMap; *files* go straight into a flat Vec
/// - Skips SipHash completely!
#[cfg(windows)]
fn scan_drive_ntfs_usn(drive: &str) -> Option<Vec<FileEntry>> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Ioctl::{FSCTL_ENUM_USN_DATA, MFT_ENUM_DATA_V0};
    use windows_sys::Win32::System::IO::DeviceIoControl;

    let letter = drive.chars().next()?;
    let vol_path = format!("\\\\.\\{}:", letter);
    let wide: Vec<u16> = OsStr::new(&vol_path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    const GENERIC_READ: u32 = 0x8000_0000;
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }

    let mut med = MFT_ENUM_DATA_V0 {
        StartFileReferenceNumber: 0,
        LowUsn: 0,
        HighUsn: i64::MAX,
    };

    // 1 MB buffer for minimal DeviceIoControl overhead
    let mut buf = vec![0u8; 1024 * 1024];
    let mut bytes_ret: u32 = 0;

    // Only directories need to be looked up by FRN!
    let mut dirs: FxHashMap<u64, (u64, String)> = FxHashMap::with_capacity_and_hasher(65_536, Default::default());
    // All entries (files + dirs) stored sequentially in a flat Vec — ZERO hashing for files!
    let mut raw: Vec<(u64, String, bool)> = Vec::with_capacity(300_000);
    let mut name_u16_buf: Vec<u16> = Vec::with_capacity(260);
    const ROOT_FRN: u64 = 5;

    loop {
        let ok = unsafe {
            DeviceIoControl(
                handle,
                FSCTL_ENUM_USN_DATA,
                &mut med as *mut _ as *mut _,
                std::mem::size_of::<MFT_ENUM_DATA_V0>() as u32,
                buf.as_mut_ptr() as *mut _,
                buf.len() as u32,
                &mut bytes_ret,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 || bytes_ret <= 8 {
            break;
        }

        let next_ref = u64::from_le_bytes(buf[0..8].try_into().ok()?);
        med.StartFileReferenceNumber = next_ref;

        let mut offset = 8usize;
        let total = bytes_ret as usize;
        while offset + 60 <= total {
            let rec_len = u32::from_le_bytes(buf[offset..offset + 4].try_into().ok()?) as usize;
            if rec_len < 60 || offset + rec_len > total {
                break;
            }
            let major_ver = u16::from_le_bytes(buf[offset + 4..offset + 6].try_into().ok()?);
            if major_ver != 2 {
                offset += rec_len;
                continue;
            }
            let frn = u64::from_le_bytes(buf[offset + 8..offset + 16].try_into().ok()?)
                & 0x0000_FFFF_FFFF_FFFF;
            let parent_frn = u64::from_le_bytes(buf[offset + 16..offset + 24].try_into().ok()?)
                & 0x0000_FFFF_FFFF_FFFF;
            let attrs = u32::from_le_bytes(buf[offset + 52..offset + 56].try_into().ok()?);
            let name_len =
                u16::from_le_bytes(buf[offset + 56..offset + 58].try_into().ok()?) as usize;
            let name_off =
                u16::from_le_bytes(buf[offset + 58..offset + 60].try_into().ok()?) as usize;

            if offset + name_off + name_len <= offset + rec_len && name_len >= 2 {
                let name_bytes = &buf[offset + name_off..offset + name_off + name_len];
                name_u16_buf.clear();
                for c in name_bytes.chunks_exact(2) {
                    name_u16_buf.push(u16::from_le_bytes([c[0], c[1]]));
                }
                let name = String::from_utf16_lossy(&name_u16_buf);
                let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;
                if is_dir {
                    dirs.insert(frn, (parent_frn, name.clone()));
                }
                raw.push((parent_frn, name, is_dir));
            }
            offset += rec_len;
        }
    }

    unsafe {
        CloseHandle(handle);
    }

    if raw.is_empty() {
        return None;
    }

    let drive_root = format!("{}:\\", letter);
    let mut path_cache: FxHashMap<u64, (String, String)> =
        FxHashMap::with_capacity_and_hasher(dirs.len() + 1, Default::default());
    path_cache.insert(ROOT_FRN, (drive_root.clone(), drive_root.to_lowercase()));

    let mut resolve_dir = |start_frn: u64| -> Option<(String, String)> {
        if let Some(p) = path_cache.get(&start_frn) {
            return Some(p.clone());
        }
        let mut chain = Vec::with_capacity(8);
        let mut cur = start_frn;
        let mut base = drive_root.clone();
        let mut resolved = false;
        for _ in 0..64 {
            if cur == ROOT_FRN {
                resolved = true;
                break;
            }
            if let Some((cached, _)) = path_cache.get(&cur) {
                base = cached.clone();
                resolved = true;
                break;
            }
            if let Some((parent, name)) = dirs.get(&cur) {
                chain.push(name.as_str());
                if *parent == cur {
                    break;
                }
                cur = *parent;
            } else {
                break;
            }
        }
        if !resolved {
            return None;
        }
        let mut full = base;
        for part in chain.into_iter().rev() {
            if !full.ends_with('\\') {
                full.push('\\');
            }
            full.push_str(part);
        }
        let full_lower = full.to_lowercase();
        path_cache.insert(start_frn, (full.clone(), full_lower.clone()));
        Some((full, full_lower))
    };

    let mut out = Vec::with_capacity(raw.len());
    for (parent_frn, name, is_dir) in raw {
        if let Some((dir, dir_lower)) = resolve_dir(parent_frn) {
            out.push(FileEntry::new_with_dir_lower(
                name,
                dir,
                dir_lower,
                0,
                0,
                is_dir,
            ));
        }
    }
    Some(out)
}
