//! Windows platform integration (Shell, Properties, Clipboard, Registry, Folder Picker).

#[cfg(windows)]
pub fn to_wide_null(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn open_file(path: &str) {
    #[cfg(windows)]
    unsafe {
        let op = to_wide_null("open");
        let file = to_wide_null(path);
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
}

pub fn explore_and_select(path: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // explorer.exe requires /select,"C:\path with spaces\file.ext"
        // Standard Command::arg() would wrongly quote the entire "/select,..." string,
        // causing Explorer to open Documents instead of the actual folder.
        let clean = path.trim().replace('/', "\\");
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", clean))
            .spawn();
    }
}

pub fn show_file_properties(path: &str) {
    #[cfg(windows)]
    unsafe {
        let op = to_wide_null("properties");
        let file = to_wide_null(path);
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW,
        );
    }
}

pub fn open_url(url: &str) {
    open_file(url);
}

#[cfg(windows)]
pub fn copy_to_clipboard(hwnd: windows_sys::Win32::Foundation::HWND, text: &str) {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    const CF_UNICODETEXT: u32 = 13;

    let wide = to_wide_null(text);
    let byte_len = wide.len() * 2;
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return;
        }
        EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if !hmem.is_null() {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                GlobalUnlock(hmem);
                SetClipboardData(CF_UNICODETEXT, hmem);
            }
        }
        CloseClipboard();
    }
}

#[cfg(windows)]
pub fn pick_folder(hwnd: windows_sys::Win32::Foundation::HWND, title: &str) -> Option<String> {
    use windows_sys::Win32::UI::Shell::{
        SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS,
        BROWSEINFOW,
    };
    extern "system" {
        fn CoTaskMemFree(pv: *const std::ffi::c_void);
    }

    let title_w = to_wide_null(title);
    let mut display_buf = [0u16; 260];
    let mut bi: BROWSEINFOW = unsafe { std::mem::zeroed() };
    bi.hwndOwner = hwnd;
    bi.pszDisplayName = display_buf.as_mut_ptr();
    bi.lpszTitle = title_w.as_ptr();
    bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;

    unsafe {
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let mut path_buf = [0u16; 1024];
        let ok = SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr());
        CoTaskMemFree(pidl as *const _);
        if ok == 0 {
            return None;
        }
        let len = path_buf.iter().position(|&c| c == 0).unwrap_or(path_buf.len());
        Some(String::from_utf16_lossy(&path_buf[..len]))
    }
}

pub fn set_auto_start(enabled: bool) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
            KEY_SET_VALUE, REG_SZ,
        };
        let subkey = to_wide_null("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run");
        let val_name = to_wide_null("ShanDianSearch");
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut hkey) == 0 {
            if enabled {
                if let Ok(exe) = std::env::current_exe() {
                    let cmd = format!("\"{}\" /autostart", exe.to_string_lossy());
                    let wide = to_wide_null(&cmd);
                    let byte_len = (wide.len() * 2) as u32;
                    RegSetValueExW(
                        hkey,
                        val_name.as_ptr(),
                        0,
                        REG_SZ,
                        wide.as_ptr() as *const u8,
                        byte_len,
                    );
                }
            } else {
                RegDeleteValueW(hkey, val_name.as_ptr());
            }
            RegCloseKey(hkey);
        }
    }
}

pub fn get_file_size_mtime(path: &str) -> Option<(u64, i64)> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileAttributesExW, GetFileExInfoStandard, FILE_ATTRIBUTE_DIRECTORY,
            WIN32_FILE_ATTRIBUTE_DATA,
        };
        let wide = to_wide_null(path);
        let mut data: WIN32_FILE_ATTRIBUTE_DATA = std::mem::zeroed();
        if GetFileAttributesExW(
            wide.as_ptr(),
            GetFileExInfoStandard,
            &mut data as *mut _ as *mut _,
        ) == 0
        {
            return None;
        }
        let is_dir = (data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0;
        let size = if is_dir {
            0
        } else {
            ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64)
        };
        let ticks = ((data.ftLastWriteTime.dwHighDateTime as u64) << 32)
            | (data.ftLastWriteTime.dwLowDateTime as u64);
        const WINDOWS_TO_UNIX_EPOCH_100NS: u64 = 116_444_736_000_000_000;
        let mtime = if ticks <= WINDOWS_TO_UNIX_EPOCH_100NS {
            0
        } else {
            ((ticks - WINDOWS_TO_UNIX_EPOCH_100NS) / 10_000_000) as i64
        };
        Some((size, mtime))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

/// Batch-delete files/folders to the Windows Recycle Bin using a single `SHFileOperationW` call.
/// Much faster than per-file shell calls and supports multi-selection cleanly.
pub fn delete_to_recycle_bin(paths: &[String]) -> usize {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Shell::{
            SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
            FO_DELETE, SHFILEOPSTRUCTW,
        };
        if paths.is_empty() {
            return 0;
        }
        // Build double-null-terminated UTF-16 list of all existing paths
        let mut from: Vec<u16> = Vec::with_capacity(paths.len() * 64);
        let mut existing_count = 0usize;
        for p in paths {
            if std::path::Path::new(p).exists() {
                use std::os::windows::ffi::OsStrExt;
                from.extend(std::ffi::OsStr::new(p).encode_wide());
                from.push(0);
                existing_count += 1;
            }
        }
        if existing_count == 0 {
            return 0;
        }
        from.push(0); // final double null

        let mut op: SHFILEOPSTRUCTW = std::mem::zeroed();
        op.wFunc = FO_DELETE;
        op.pFrom = from.as_ptr();
        op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16;
        let _ = SHFileOperationW(&mut op);
        paths
            .iter()
            .filter(|p| !std::path::Path::new(p).exists())
            .count()
    }
    #[cfg(not(windows))]
    {
        let _ = paths;
        0
    }
}

/// Ultra-fast permanent deletion bypassing Recycle Bin and Explorer UI.
/// Uses direct Win32 `DeleteFileW` / `RemoveDirectoryW` and clears read-only attributes automatically.
pub fn fast_delete_permanent(paths: &[String]) -> (usize, usize) {
    #[cfg(windows)]
    {
        let mut ok = 0usize;
        let mut fail = 0usize;
        for p in paths {
            if fast_delete_path_win32(p) {
                ok += 1;
            } else {
                fail += 1;
            }
        }
        (ok, fail)
    }
    #[cfg(not(windows))]
    {
        let _ = paths;
        (0, 0)
    }
}

#[cfg(windows)]
fn clear_readonly_win32(wide: &[u16]) {
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY,
        INVALID_FILE_ATTRIBUTES,
    };
    unsafe {
        let attrs = GetFileAttributesW(wide.as_ptr());
        if attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_READONLY) != 0 {
            SetFileAttributesW(wide.as_ptr(), FILE_ATTRIBUTE_NORMAL);
        }
    }
}

#[cfg(windows)]
fn fast_delete_path_win32(path: &str) -> bool {
    use windows_sys::Win32::Storage::FileSystem::{
        DeleteFileW, GetFileAttributesW, RemoveDirectoryW, FILE_ATTRIBUTE_DIRECTORY,
        FILE_ATTRIBUTE_REPARSE_POINT, INVALID_FILE_ATTRIBUTES,
    };

    let wide = to_wide_null(path);
    let attrs = unsafe { GetFileAttributesW(wide.as_ptr()) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        // Already gone — treat as deleted
        return true;
    }

    let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;
    let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0;

    if !is_dir {
        if unsafe { DeleteFileW(wide.as_ptr()) } != 0 {
            return true;
        }
        clear_readonly_win32(&wide);
        return unsafe { DeleteFileW(wide.as_ptr()) } != 0;
    }

    if is_reparse {
        // Remove junction/symlink dir itself without recursing into target!
        return unsafe { RemoveDirectoryW(wide.as_ptr()) } != 0;
    }

    // Recursively remove contents using FindFirstFileExW (zero extra syscalls)
    let mut dir_stack = vec![path.to_string()];
    let mut post_order_dirs = Vec::new();
    let mut all_ok = true;

    while let Some(dir) = dir_stack.pop() {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::Storage::FileSystem::{
            FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
            FIND_FIRST_EX_LARGE_FETCH, WIN32_FIND_DATAW,
        };

        let clean = dir.trim_end_matches(['\\', '/']);
        let pat = to_wide_null(&format!("{}\\*", clean));
        let mut fd: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
        let hfind = unsafe {
            FindFirstFileExW(
                pat.as_ptr(),
                FindExInfoBasic,
                &mut fd as *mut _ as *mut _,
                FindExSearchNameMatch,
                std::ptr::null(),
                FIND_FIRST_EX_LARGE_FETCH,
            )
        };
        if hfind != INVALID_HANDLE_VALUE {
            loop {
                let len = fd
                    .cFileName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(fd.cFileName.len());
                let name = String::from_utf16_lossy(&fd.cFileName[..len]);
                if name != "." && name != ".." {
                    let child = format!("{}\\{}", clean, name);
                    let child_w = to_wide_null(&child);
                    let cattrs = fd.dwFileAttributes;
                    let c_is_dir = (cattrs & FILE_ATTRIBUTE_DIRECTORY) != 0;
                    let c_is_reparse = (cattrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
                    if c_is_dir && !c_is_reparse {
                        dir_stack.push(child);
                    } else if c_is_dir {
                        if unsafe { RemoveDirectoryW(child_w.as_ptr()) } == 0 {
                            all_ok = false;
                        }
                    } else {
                        if unsafe { DeleteFileW(child_w.as_ptr()) } == 0 {
                            clear_readonly_win32(&child_w);
                            if unsafe { DeleteFileW(child_w.as_ptr()) } == 0 {
                                all_ok = false;
                            }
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
        post_order_dirs.push(clean.to_string());
    }

    for d in post_order_dirs.into_iter().rev() {
        let dw = to_wide_null(&d);
        if unsafe { RemoveDirectoryW(dw.as_ptr()) } == 0 {
            clear_readonly_win32(&dw);
            if unsafe { RemoveDirectoryW(dw.as_ptr()) } == 0 {
                all_ok = false;
            }
        }
    }

    all_ok
}

pub fn list_drives() -> Vec<String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
        const DRIVE_REMOVABLE: u32 = 2;
        const DRIVE_FIXED: u32 = 3;
        let mut out = Vec::new();
        let mask = unsafe { GetLogicalDrives() };
        for i in 0..26u32 {
            if (mask & (1 << i)) != 0 {
                let letter = (b'A' + i as u8) as char;
                let root = format!("{}:\\", letter);
                let wide = to_wide_null(&root);
                let dtype = unsafe { GetDriveTypeW(wide.as_ptr()) };
                if dtype == DRIVE_FIXED || dtype == DRIVE_REMOVABLE {
                    out.push(root);
                }
            }
        }
        out
    }
    #[cfg(not(windows))]
    {
        vec!["/".to_string()]
    }
}
