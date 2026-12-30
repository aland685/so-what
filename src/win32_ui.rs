//! Pure Win32 GDI + Common Controls UI for 闪电搜索 (FinderPro) Rust clone.
//! Zero GPU / OpenGL / DirectX dependency — works on Windows 7/10/11, RDP, VMs, and legacy GPUs.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::Read;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use crossbeam_channel::{unbounded, Receiver, Sender};
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AlphaBlend, BeginPaint, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect,
    InvalidateRect, SelectObject, SetBkMode, SetTextColor, StretchDIBits,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    CLEARTYPE_QUALITY, DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE,
    DT_VCENTER, DT_WORDBREAK, HBITMAP, HDC, HFONT, HGDIOBJ, PAINTSTRUCT, SRCCOPY,
    TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    ImageList_Create, ImageList_ReplaceIcon, InitCommonControlsEx, INITCOMMONCONTROLSEX,
    ICC_LISTVIEW_CLASSES, ILC_COLOR32, ILC_MASK, LVCOLUMNW, LVCF_FMT, LVCF_TEXT, LVCF_WIDTH,
    LVCFMT_LEFT, LVCFMT_RIGHT, LVIF_IMAGE, LVIF_TEXT, LVM_GETNEXTITEM, LVM_GETSELECTEDCOUNT,
    LVM_INSERTCOLUMNW, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETIMAGELIST, LVM_SETITEMCOUNT,
    LVNI_SELECTED, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_EX_GRIDLINES, LVS_OWNERDATA,
    LVS_REPORT, LVS_SHOWSELALWAYS, LVSIL_SMALL, LVN_COLUMNCLICK, LVN_GETDISPINFOW,
    LVN_ITEMCHANGED, NMHDR, NMLISTVIEW, NMLVDISPINFOW, NM_DBLCLK, NM_RCLICK, BST_CHECKED,
    BST_UNCHECKED,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, ReleaseCapture, SetFocus, UnregisterHotKey, MOD_ALT, VK_SPACE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW, GetSystemMetrics,
    GetWindowTextLengthW, GetWindowTextW, KillTimer, LoadCursorW, MessageBoxW,
    PostMessageW, PostQuitMessage, RegisterClassW, SendMessageW,
    SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, TrackPopupMenu,
    TranslateMessage, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_PUSHBUTTON,
    CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, EN_CHANGE, ES_AUTOHSCROLL,
    HTCAPTION, IDC_ARROW, LB_ADDSTRING, LB_DELETESTRING, LB_GETCURSEL, LB_RESETCONTENT,
    LBS_NOTIFY, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG,
    SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
    SWP_NOZORDER, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_COMMAND,
    WM_DESTROY, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_MOUSEMOVE, WM_NOTIFY, WM_PAINT, WM_SIZE, WM_TIMER, WNDCLASSW, WS_BORDER, WS_CAPTION,
    WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_MINIMIZEBOX, WS_POPUP,
    WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use crate::categories::{category_badge, extract_ext_lower, is_previewable_image, is_previewable_text, Category};
use crate::indexer::{start_scan_thread, IndexEvent};
use crate::model::{AppConfig, FileEntry, SortColumn, SortOrder, APP_VERSION};
use crate::pinyin_match::token_matches;
use crate::platform::{self, to_wide_null};

const COLOR_ACCENT: COLORREF = rgb(0x2C, 0xAC, 0xD6);
const COLOR_WHITE: COLORREF = rgb(0xFF, 0xFF, 0xFF);
const COLOR_DIR_BG: COLORREF = rgb(0xFF, 0xEE, 0xBA);
const COLOR_BORDER_GRAY: COLORREF = rgb(0xDD, 0xDD, 0xDD);
const COLOR_TEXT_DARK: COLORREF = rgb(0x33, 0x33, 0x33);
const COLOR_TEXT_MUTED: COLORREF = rgb(0x66, 0x66, 0x66);
const COLOR_TEXT_HINT: COLORREF = rgb(0x99, 0x99, 0x99);
const COLOR_CAT_SEL: COLORREF = rgb(0xE8, 0xF7, 0xFC);
const COLOR_CAT_HOV: COLORREF = rgb(0xF4, 0xFB, 0xFE);

const HEADER_H: i32 = 64;
const SEARCH_BAR_H: i32 = 41;
const DIR_BAR_H: i32 = 28;
const STATUS_H: i32 = 24;
const SIDEBAR_W: i32 = 44;
const PREVIEW_W: i32 = 210;

const IDC_EDIT_SEARCH: usize = 1001;
const IDC_LISTVIEW: usize = 1002;
const TIMER_POLL: usize = 1;
const TIMER_SEARCH: usize = 2;
const HOTKEY_ID: i32 = 9001;
const WM_APP_PREVIEW_DONE: u32 = WM_APP + 10;

const IDM_OPEN: u32 = 2001;
const IDM_EXPLORE: u32 = 2002;
const IDM_COPY_NAME: u32 = 2003;
const IDM_COPY_PATH: u32 = 2004;
const IDM_COPY_DIR: u32 = 2005;
const IDM_SEARCH_DIR: u32 = 2006;
const IDM_EXCLUDE_DIR: u32 = 2007;
const IDM_PROPS: u32 = 2008;
const IDM_DELETE_RECYCLE: u32 = 2009;
const IDM_DELETE_PERMANENT: u32 = 2010;

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

/// Decoded premultiplied BGRA bitmap ready for GDI `AlphaBlend`.
struct GdiImage {
    hbmp: HBITMAP,
    w: i32,
    h: i32,
}

impl GdiImage {
    fn from_png_bytes(hdc: HDC, bytes: &[u8]) -> Option<Self> {
        let img = image::load_from_memory(bytes).ok()?.to_rgba8();
        let (w, h) = (img.width() as i32, img.height() as i32);
        let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -h; // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;

        let mut bits: *mut c_void = null_mut();
        let hbmp = unsafe { CreateDIBSection(hdc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
        if hbmp.is_null() || bits.is_null() {
            return None;
        }
        let dst = unsafe { std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize) };
        let src = img.as_raw();
        for i in (0..src.len()).step_by(4) {
            let r = src[i] as u16;
            let g = src[i + 1] as u16;
            let b = src[i + 2] as u16;
            let a = src[i + 3] as u16;
            // Premultiplied BGRA
            dst[i] = ((b * a) / 255) as u8;
            dst[i + 1] = ((g * a) / 255) as u8;
            dst[i + 2] = ((r * a) / 255) as u8;
            dst[i + 3] = a as u8;
        }
        Some(Self { hbmp, w, h })
    }

    fn draw_slice(&self, hdc: HDC, mem_dc: HDC, dx: i32, dy: i32, dw: i32, dh: i32, sx: i32, sy: i32, sw: i32, sh: i32) {
        unsafe {
            let old = SelectObject(mem_dc, self.hbmp as HGDIOBJ);
            let bf = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            AlphaBlend(hdc, dx, dy, dw, dh, mem_dc, sx, sy, sw, sh, bf);
            SelectObject(mem_dc, old);
        }
    }

    fn draw_full(&self, hdc: HDC, mem_dc: HDC, dx: i32, dy: i32, dw: i32, dh: i32) {
        self.draw_slice(hdc, mem_dc, dx, dy, dw, dh, 0, 0, self.w, self.h);
    }

    fn draw_grid(&self, hdc: HDC, mem_dc: HDC, dx: i32, dy: i32, dw: i32, dh: i32, hcount: i32, vcount: i32, col: i32, row: i32) {
        let cw = self.w / hcount;
        let ch = self.h / vcount;
        self.draw_slice(hdc, mem_dc, dx, dy, dw, dh, col * cw, row * ch, cw, ch);
    }
}

impl Drop for GdiImage {
    fn drop(&mut self) {
        if !self.hbmp.is_null() {
            unsafe {
                DeleteObject(self.hbmp as HGDIOBJ);
            }
        }
    }
}

struct SkinAssets {
    header_bg: GdiImage,
    header_icon: GdiImage,
    no_preview: GdiImage,
    btn_setting: GdiImage,
    btn_min: GdiImage,
    btn_max: GdiImage,
    btn_close_sys: GdiImage,
    btn_search_dir: GdiImage,
    btn_preview_on: GdiImage,
    btn_preview_off: GdiImage,
    btn_close_dir: GdiImage,
    btn_more_prop: GdiImage,
    cats: [GdiImage; 7],
    colors: [GdiImage; 8],
}

impl SkinAssets {
    fn load(hdc: HDC) -> Option<Self> {
        Some(Self {
            header_bg: GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/Header.png"))?,
            header_icon: GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/so_what_64.png"))?,
            no_preview: GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/NoPreview.png"))?,
            btn_setting: GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Common/setting.png"))?,
            btn_min: GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Common/sysminbutton.png"))?,
            btn_max: GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Common/sysmaxbutton.png"))?,
            btn_close_sys: GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Common/sysclosebutton.png"))?,
            btn_search_dir: GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/BtnSearch.png"))?,
            btn_preview_on: GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/BtnUnFolder.png"))?,
            btn_preview_off: GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/BtnFolder.png"))?,
            btn_close_dir: GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/BtnClose.png"))?,
            btn_more_prop: GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/BtnMoreProperty.png"))?,
            cats: [
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/AllType.png"))?,
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/ImageType.png"))?,
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/DocType.png"))?,
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/VideoType.png"))?,
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/AudioType.png"))?,
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/MobAppType.png"))?,
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/FolderType.png"))?,
            ],
            colors: [
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/color0.png"))?,
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/color1.png"))?,
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/color2.png"))?,
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/color3.png"))?,
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/color4.png"))?,
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/color5.png"))?,
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/color6.png"))?,
                GdiImage::from_png_bytes(hdc, include_bytes!("../assets/skin/Main/color7.png"))?,
            ],
        })
    }
}

enum PreviewData {
    None,
    Image { bgra: Vec<u8>, w: u32, h: u32, orig_w: u32, orig_h: u32 },
    Text(String),
}

struct PreviewMsg {
    path: String,
    data: PreviewData,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitZone {
    None,
    BtnSetting,
    BtnMin,
    BtnMax,
    BtnClose,
    BtnSelectDir,
    BtnTogglePreview,
    BtnClearDir,
    BtnMoreProp,
    VersionLink,
    Cat(usize),
    Tag(u8),
}

struct AppState {
    hwnd: HWND,
    hwnd_edit: HWND,
    hwnd_list: HWND,
    font_ui: HFONT,
    font_small: HFONT,
    font_bold: HFONT,
    font_title: HFONT,
    font_mono: HFONT,
    skin: Option<SkinAssets>,

    config: AppConfig,
    entries: Arc<Vec<FileEntry>>,
    filtered: Vec<usize>,
    query: String,
    category: Category,
    search_dir: Option<String>,
    sort_col: SortColumn,
    sort_order: SortOrder,
    is_scanning: bool,
    status_text: String,

    hover: HitZone,
    is_maximized: bool,

    selected_entry_idx: Option<usize>,
    preview_path: Option<String>,
    preview_img: Option<(Vec<u8>, i32, i32, u32, u32)>,
    preview_text: Option<String>,
    preview_req_tx: Sender<String>,
    preview_res_rx: Receiver<PreviewMsg>,

    scan_tx: Sender<IndexEvent>,
    scan_rx: Receiver<IndexEvent>,
    scan_cancel: Arc<AtomicBool>,

    // Reusable buffer for LVN_GETDISPINFOW strings
    disp_buf: Vec<u16>,
    // Lazy metadata cache (size, modified_unix) for USN-indexed entries
    meta_cache: HashMap<usize, (u64, i64)>,
    // Per-extension Windows shell icon index cache into `himl`
    himl: isize,
    ext_icon_cache: HashMap<String, i32>,
    // Entry indices deleted during this session so they vanish immediately from results
    deleted_indices: HashSet<usize>,
    // Layout rects updated on WM_SIZE / WM_PAINT
    zones: Vec<(RECT, HitZone)>,
}

thread_local! {
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

fn make_font(name: &str, height: i32, bold: bool) -> HFONT {
    let wname = to_wide_null(name);
    let weight = if bold { 700 } else { 400 };
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1, // DEFAULT_CHARSET
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            wname.as_ptr(),
        )
    }
}

fn start_preview_worker(hwnd_val: isize) -> (Sender<String>, Receiver<PreviewMsg>) {
    let (req_tx, req_rx) = unbounded::<String>();
    let (res_tx, res_rx) = unbounded::<PreviewMsg>();
    thread::spawn(move || {
        while let Ok(mut path) = req_rx.recv() {
            while let Ok(newer) = req_rx.try_recv() {
                path = newer;
            }
            let data = load_preview_data(&path);
            if res_tx.send(PreviewMsg { path, data }).is_err() {
                break;
            }
            unsafe {
                PostMessageW(hwnd_val as HWND, WM_APP_PREVIEW_DONE, 0, 0);
            }
        }
    });
    (req_tx, res_rx)
}

fn load_preview_data(path: &str) -> PreviewData {
    let result = std::panic::catch_unwind(|| {
        let p = std::path::Path::new(path);
        if !p.exists() || !p.is_file() {
            return PreviewData::None;
        }
        let ext = extract_ext_lower(path);
        if is_previewable_image(&ext) {
            if let Ok(meta) = fs::metadata(p) {
                if meta.len() == 0 || meta.len() > 32 * 1024 * 1024 {
                    return PreviewData::None;
                }
            } else {
                return PreviewData::None;
            }
            if let Ok(img) = image::open(p) {
                let orig_w = img.width();
                let orig_h = img.height();
                let thumb = img.thumbnail(190, 170).to_rgba8();
                let (w, h) = (thumb.width(), thumb.height());
                let mut bgra = thumb.into_raw();
                for chunk in bgra.chunks_exact_mut(4) {
                    chunk.swap(0, 2); // RGBA -> BGRA
                }
                return PreviewData::Image { bgra, w, h, orig_w, orig_h };
            }
        }
        if is_previewable_text(&ext) {
            if let Ok(mut f) = File::open(p) {
                let mut buf = vec![0u8; 2048];
                if let Ok(n) = f.read(&mut buf) {
                    buf.truncate(n);
                    let text = String::from_utf8_lossy(&buf).chars().take(500).collect();
                    return PreviewData::Text(text);
                }
            }
        }
        PreviewData::None
    });
    result.unwrap_or(PreviewData::None)
}

impl AppState {
    fn resolve_icon_index(&mut self, ei: usize) -> i32 {
        let Some(e) = self.entries.get(ei) else {
            return 1;
        };
        if e.is_dir {
            return 0;
        }
        if e.ext.is_empty() || self.himl == 0 {
            return 1;
        }
        if let Some(&idx) = self.ext_icon_cache.get(&e.ext) {
            return idx;
        }
        let ext = e.ext.clone();
        unsafe {
            use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
            use windows_sys::Win32::UI::Shell::{
                SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES,
            };
            use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;
            let sample = format!("x.{}", ext);
            let wn = to_wide_null(&sample);
            let mut sfi: SHFILEINFOW = std::mem::zeroed();
            let ok = SHGetFileInfoW(
                wn.as_ptr(),
                FILE_ATTRIBUTE_NORMAL,
                &mut sfi,
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES,
            );
            let icon_idx = if ok != 0 && !sfi.hIcon.is_null() {
                let added = ImageList_ReplaceIcon(self.himl, -1, sfi.hIcon);
                DestroyIcon(sfi.hIcon);
                if added >= 0 { added } else { 1 }
            } else {
                1
            };
            self.ext_icon_cache.insert(ext, icon_idx);
            icon_idx
        }
    }

    fn resolve_meta(&mut self, ei: usize) -> (u64, i64) {
        let Some(e) = self.entries.get(ei) else {
            return (0, 0);
        };
        if e.is_dir {
            if e.modified_unix > 0 {
                return (0, e.modified_unix);
            }
        } else if e.size > 0 || e.modified_unix > 0 {
            return (e.size, e.modified_unix);
        }
        if let Some(&cached) = self.meta_cache.get(&ei) {
            return cached;
        }
        let full = e.full_path();
        let val = platform::get_file_size_mtime(&full).unwrap_or((0, 0));
        self.meta_cache.insert(ei, val);
        val
    }

    fn apply_filter_and_sort(&mut self) {
        let q = self.query.trim().to_lowercase();
        let tokens: Vec<&str> = q.split_whitespace().collect();
        let dir_filter = self
            .search_dir
            .as_ref()
            .map(|d| {
                let base = d.trim_end_matches(['\\', '/']).to_lowercase();
                let prefix = format!("{}\\", base);
                (base, prefix)
            });
        let excluded: Vec<(String, String)> = self
            .config
            .excluded_dirs
            .iter()
            .filter_map(|ex| {
                let base = ex.trim_end_matches(['\\', '/']).to_lowercase();
                if base.is_empty() {
                    None
                } else {
                    let prefix = format!("{}\\", base);
                    Some((base, prefix))
                }
            })
            .collect();
        let cat = self.category;

        let mut matched = if tokens.is_empty()
            && dir_filter.is_none()
            && cat == Category::All
            && excluded.is_empty()
            && self.deleted_indices.is_empty()
        {
            (0..self.entries.len()).collect()
        } else {
            let mut out = Vec::with_capacity(self.entries.len().min(60_000));
            for (idx, e) in self.entries.iter().enumerate() {
                if !self.deleted_indices.is_empty() && self.deleted_indices.contains(&idx) {
                    continue;
                }
                if !cat.matches(e.is_dir, &e.ext) {
                    continue;
                }
                if let Some((ref df, ref df_prefix)) = dir_filter {
                    if e.dir_lower != *df && !e.dir_lower.starts_with(df_prefix.as_str()) {
                        continue;
                    }
                }
                if !excluded.is_empty() {
                    let is_ex = excluded.iter().any(|(base, prefix)| {
                        e.dir_lower == *base
                            || e.dir_lower.starts_with(prefix.as_str())
                            || (e.is_dir
                                && e.dir_lower.len() + 1 + e.name_lower.len() == base.len()
                                && format!("{}\\{}", e.dir_lower, e.name_lower) == *base)
                    });
                    if is_ex {
                        continue;
                    }
                }
                if !tokens.is_empty() {
                    let ok = tokens.iter().all(|tok| {
                        token_matches(tok, &e.name, &e.name_lower, &e.dir_lower)
                    });
                    if !ok {
                        continue;
                    }
                }
                out.push(idx);
            }
            out
        };

        // Always sort search/filtered results by the active column (default: Name Asc).
        // For huge unfiltered full-disk views (> 300k), skip eager sort on initial load so startup stays instant.
        let is_filtered = !tokens.is_empty() || dir_filter.is_some() || cat != Category::All;
        if (is_filtered && matched.len() <= 1_000_000) || matched.len() <= 300_000 {
            let entries = &self.entries;
            let col = self.sort_col;
            let asc = self.sort_order == SortOrder::Asc;
            matched.sort_unstable_by(|&a, &b| {
                let (ea, eb) = (&entries[a], &entries[b]);
                let ord = match col {
                    SortColumn::Name => ea.name_lower.cmp(&eb.name_lower),
                    SortColumn::Path => ea.dir_lower.cmp(&eb.dir_lower),
                    SortColumn::Size => ea.size.cmp(&eb.size),
                    SortColumn::Modified => ea.modified_unix.cmp(&eb.modified_unix),
                };
                if asc { ord } else { ord.reverse() }
            });
        }

        self.filtered = matched;
        unsafe {
            SendMessageW(self.hwnd_list, LVM_SETITEMCOUNT, self.filtered.len(), 0);
            InvalidateRect(self.hwnd_list, null(), 1);
        }

        if !self.is_scanning {
            if self.filtered.is_empty() {
                self.status_text = "0 个结果。So what？再换个词试试呗。".to_string();
            } else if !tokens.is_empty() || dir_filter.is_some() || cat != Category::All {
                if self.filtered.len() > 10_000 {
                    self.status_text = format!(
                        "好家伙，一共 {} 个，你自己慢慢翻吧。",
                        self.filtered.len()
                    );
                } else {
                    self.status_text = format!(
                        "找到了 {} 个。全在这了，就这？",
                        self.filtered.len()
                    );
                }
            }
        }
        unsafe {
            let show_list = !self.filtered.is_empty() && !(self.is_scanning && self.entries.is_empty());
            ShowWindow(self.hwnd_list, if show_list { SW_SHOW } else { SW_HIDE });
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    fn restart_scan(&mut self) {
        self.scan_cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.scan_cancel = cancel.clone();
        self.is_scanning = true;
        self.status_text = "别催，正在翻你那乱七八糟的硬盘...".to_string();
        start_scan_thread(self.scan_tx.clone(), cancel, false);
        unsafe { InvalidateRect(self.hwnd, null(), 0); }
    }

    fn selected_rows(&self) -> Vec<usize> {
        let mut rows = Vec::new();
        let mut idx: isize = -1;
        unsafe {
            loop {
                idx = SendMessageW(self.hwnd_list, LVM_GETNEXTITEM, idx as usize, LVNI_SELECTED as isize);
                if idx < 0 {
                    break;
                }
                rows.push(idx as usize);
            }
        }
        rows
    }

    fn layout(&mut self) {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetClientRect(self.hwnd, &mut rc); }
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w <= 0 || h <= 0 {
            return;
        }

        let preview_w = if self.config.show_preview { PREVIEW_W } else { 0 };
        let left_w = (w - preview_w).max(200);
        let dir_h = if self.search_dir.is_some() { DIR_BAR_H } else { 0 };
        let top_list = HEADER_H + SEARCH_BAR_H + dir_h;
        let list_h = (h - top_list - STATUS_H).max(50);

        unsafe {
            SetWindowPos(
                self.hwnd_edit,
                null_mut(),
                12,
                HEADER_H + 11,
                (left_w - 78).max(80),
                20,
                SWP_NOZORDER,
            );
            SetWindowPos(
                self.hwnd_list,
                null_mut(),
                SIDEBAR_W + 1,
                top_list,
                (left_w - SIDEBAR_W - 2).max(100),
                list_h,
                SWP_NOZORDER,
            );
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    fn paint(&mut self, hdc: HDC) {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetClientRect(self.hwnd, &mut rc); }
        let w = rc.right;
        let h = rc.bottom;
        let preview_w = if self.config.show_preview { PREVIEW_W } else { 0 };
        let left_w = (w - preview_w).max(200);
        let dir_h = if self.search_dir.is_some() { DIR_BAR_H } else { 0 };

        self.zones.clear();

        let mem_dc = unsafe { CreateCompatibleDC(hdc) };
        let brush_white = unsafe { CreateSolidBrush(COLOR_WHITE) };
        let brush_accent = unsafe { CreateSolidBrush(COLOR_ACCENT) };
        let brush_dir = unsafe { CreateSolidBrush(COLOR_DIR_BG) };
        let brush_gray = unsafe { CreateSolidBrush(COLOR_BORDER_GRAY) };
        let brush_cat_sel = unsafe { CreateSolidBrush(COLOR_CAT_SEL) };
        let brush_cat_hov = unsafe { CreateSolidBrush(COLOR_CAT_HOV) };
        let brush_preview_bg = unsafe { CreateSolidBrush(rgb(0xFA, 0xFA, 0xFA)) };

        unsafe {
            FillRect(hdc, &rc, brush_white);
            SetBkMode(hdc, TRANSPARENT as i32);
        }

        // 1. Header bar
        if let Some(ref skin) = self.skin {
            skin.header_bg.draw_full(hdc, mem_dc, 0, 0, w, HEADER_H);
            skin.header_icon.draw_full(hdc, mem_dc, 10, 4, 56, 56);

            let mut title_r = RECT { left: 74, top: 10, right: 270, bottom: 38 };
            draw_text(hdc, self.font_title, "So What", &mut title_r, COLOR_WHITE, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            let mut sub_r = RECT { left: 75, top: 38, right: 270, bottom: 56 };
            draw_text(hdc, self.font_small, "搜啥呢 · 本地极速文件搜索", &mut sub_r, COLOR_DIR_BG, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

            // Top-right buttons: setting, min, max, close
            let btn_y = 6;
            let r_close = RECT { left: w - 28, top: btn_y, right: w - 6, bottom: btn_y + 17 };
            let r_max = RECT { left: w - 52, top: btn_y, right: w - 30, bottom: btn_y + 17 };
            let r_min = RECT { left: w - 76, top: btn_y, right: w - 54, bottom: btn_y + 17 };
            let r_set = RECT { left: w - 102, top: btn_y, right: w - 80, bottom: btn_y + 17 };

            let c_close = if self.hover == HitZone::BtnClose { 1 } else { 0 };
            let c_max = if self.hover == HitZone::BtnMax { 1 } else { 0 };
            let c_min = if self.hover == HitZone::BtnMin { 1 } else { 0 };
            let c_set = if self.hover == HitZone::BtnSetting { 1 } else { 0 };
            let max_row = if self.is_maximized { 1 } else { 0 };

            skin.btn_close_sys.draw_grid(hdc, mem_dc, r_close.left, r_close.top, 22, 17, 4, 1, c_close, 0);
            skin.btn_max.draw_grid(hdc, mem_dc, r_max.left, r_max.top, 22, 17, 3, 2, c_max, max_row);
            skin.btn_min.draw_grid(hdc, mem_dc, r_min.left, r_min.top, 22, 17, 3, 1, c_min, 0);
            skin.btn_setting.draw_grid(hdc, mem_dc, r_set.left, r_set.top, 22, 17, 3, 1, c_set, 0);

            self.zones.push((r_close, HitZone::BtnClose));
            self.zones.push((r_max, HitZone::BtnMax));
            self.zones.push((r_min, HitZone::BtnMin));
            self.zones.push((r_set, HitZone::BtnSetting));
        }

        // 2. Search bar frame
        let sb_top = HEADER_H;
        let search_box = RECT { left: 6, top: sb_top + 6, right: left_w - 30, bottom: sb_top + SEARCH_BAR_H - 6 };
        unsafe { FrameRect(hdc, &search_box, brush_accent); }
        let line_rect = RECT { left: 0, top: sb_top + SEARCH_BAR_H - 1, right: left_w, bottom: sb_top + SEARCH_BAR_H };
        unsafe { FillRect(hdc, &line_rect, brush_accent); }

        if let Some(ref skin) = self.skin {
            let r_dir_btn = RECT { left: search_box.right - 26, top: search_box.top + 4, right: search_box.right - 6, bottom: search_box.top + 24 };
            let c_dir = if self.hover == HitZone::BtnSelectDir { 1 } else { 0 };
            skin.btn_search_dir.draw_grid(hdc, mem_dc, r_dir_btn.left, r_dir_btn.top, 20, 20, 3, 1, c_dir, 0);
            self.zones.push((r_dir_btn, HitZone::BtnSelectDir));

            let r_prev_btn = RECT { left: left_w - 26, top: sb_top + 7, right: left_w - 6, bottom: sb_top + 33 };
            let c_prev = if self.hover == HitZone::BtnTogglePreview { 1 } else { 0 };
            let prev_img = if self.config.show_preview { &skin.btn_preview_on } else { &skin.btn_preview_off };
            prev_img.draw_grid(hdc, mem_dc, r_prev_btn.left, r_prev_btn.top, 20, 26, 3, 1, c_prev, 0);
            self.zones.push((r_prev_btn, HitZone::BtnTogglePreview));
        }

        // 3. Optional Directory bar
        if let Some(ref dir) = self.search_dir {
            let db_top = sb_top + SEARCH_BAR_H;
            let db_rect = RECT { left: 0, top: db_top, right: left_w, bottom: db_top + DIR_BAR_H };
            unsafe { FillRect(hdc, &db_rect, brush_dir); }
            let db_line = RECT { left: 0, top: db_rect.bottom - 1, right: left_w, bottom: db_rect.bottom };
            unsafe { FillRect(hdc, &db_line, brush_accent); }

            let txt = format!("当前搜索目录：{}", dir);
            let mut tr = RECT { left: 10, top: db_top, right: left_w - 30, bottom: db_rect.bottom };
            draw_text(hdc, self.font_small, &txt, &mut tr, COLOR_TEXT_MUTED, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

            if let Some(ref skin) = self.skin {
                let r_clr = RECT { left: left_w - 24, top: db_top + 7, right: left_w - 10, bottom: db_top + 21 };
                let c_clr = if self.hover == HitZone::BtnClearDir { 1 } else { 0 };
                skin.btn_close_dir.draw_grid(hdc, mem_dc, r_clr.left, r_clr.top, 14, 14, 3, 1, c_clr, 0);
                self.zones.push((r_clr, HitZone::BtnClearDir));
            }
        }

        // 4. Left category sidebar
        let body_top = sb_top + SEARCH_BAR_H + dir_h;
        let split_l = RECT { left: SIDEBAR_W, top: body_top, right: SIDEBAR_W + 1, bottom: h - STATUS_H };
        unsafe { FillRect(hdc, &split_l, brush_accent); }

        for (i, cat) in Category::ALL_CATEGORIES.iter().enumerate() {
            let cy = body_top + 6 + (i as i32) * 52;
            let cr = RECT { left: 1, top: cy, right: SIDEBAR_W, bottom: cy + 50 };
            let is_sel = self.category == *cat;
            let is_hov = self.hover == HitZone::Cat(i);
            if is_sel {
                unsafe { FillRect(hdc, &cr, brush_cat_sel); }
            } else if is_hov {
                unsafe { FillRect(hdc, &cr, brush_cat_hov); }
            }
            if let Some(ref skin) = self.skin {
                let col = if is_sel { 2 } else if is_hov { 1 } else { 0 };
                let row = if is_sel { 1 } else { 0 };
                skin.cats[i].draw_grid(hdc, mem_dc, 7, cy + 2, 30, 30, 3, 2, col, row);
            }
            let mut lr = RECT { left: 1, top: cy + 32, right: SIDEBAR_W, bottom: cy + 49 };
            draw_text(hdc, self.font_small, cat.label(), &mut lr, COLOR_ACCENT, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            self.zones.push((cr, HitZone::Cat(i)));
        }

        // 4b. Empty / Scanning state rendered in the list area when ListView is hidden
        if self.is_scanning && self.entries.is_empty() {
            let cy = body_top + (h - body_top - STATUS_H) / 2;
            let mut r1 = RECT { left: SIDEBAR_W + 10, top: cy - 30, right: left_w - 10, bottom: cy };
            draw_text(hdc, self.font_title, "别催，正在翻你那乱七八糟的硬盘...", &mut r1, COLOR_TEXT_DARK, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            let mut r2 = RECT { left: SIDEBAR_W + 10, top: cy + 8, right: left_w - 10, bottom: cy + 32 };
            draw_text(hdc, self.font_small, "稍等，正在装作很努力地搜索...", &mut r2, COLOR_TEXT_HINT, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        } else if self.filtered.is_empty() {
            let cy = body_top + (h - body_top - STATUS_H) / 2;
            let mut r0 = RECT { left: SIDEBAR_W + 10, top: cy - 56, right: left_w - 10, bottom: cy - 22 };
            draw_text(hdc, self.font_title, "¯\\_(ツ)_/¯", &mut r0, COLOR_ACCENT, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            let mut r1 = RECT { left: SIDEBAR_W + 10, top: cy - 16, right: left_w - 10, bottom: cy + 12 };
            draw_text(hdc, self.font_bold, "啥也没找着，那咋了？", &mut r1, COLOR_TEXT_DARK, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            let mut r2 = RECT { left: SIDEBAR_W + 10, top: cy + 18, right: left_w - 10, bottom: cy + 42 };
            draw_text(hdc, self.font_small, "要么是你记错了名字，要么就是它自己长腿跑了。", &mut r2, COLOR_TEXT_HINT, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }

        // 5. Right Preview Panel
        if self.config.show_preview {
            let px = w - PREVIEW_W;
            let split_p = RECT { left: px, top: HEADER_H, right: px + 1, bottom: h - STATUS_H };
            unsafe { FillRect(hdc, &split_p, brush_accent); }

            let box_r = RECT { left: px + 7, top: HEADER_H + 8, right: w - 7, bottom: HEADER_H + 184 };
            unsafe {
                FillRect(hdc, &box_r, brush_preview_bg);
                FrameRect(hdc, &box_r, brush_gray);
            }

            if let Some((ref bgra, iw, ih, _, _)) = self.preview_img {
                let avail_w = box_r.right - box_r.left - 6;
                let avail_h = box_r.bottom - box_r.top - 6;
                let scale = ((avail_w as f32) / (iw as f32).max(1.0))
                    .min((avail_h as f32) / (ih as f32).max(1.0))
                    .min(1.0);
                let dw = ((iw as f32) * scale) as i32;
                let dh = ((ih as f32) * scale) as i32;
                let dx = box_r.left + (box_r.right - box_r.left - dw) / 2;
                let dy = box_r.top + (box_r.bottom - box_r.top - dh) / 2;
                let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
                bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                bi.bmiHeader.biWidth = iw;
                bi.bmiHeader.biHeight = -ih;
                bi.bmiHeader.biPlanes = 1;
                bi.bmiHeader.biBitCount = 32;
                bi.bmiHeader.biCompression = BI_RGB;
                unsafe {
                    StretchDIBits(
                        hdc,
                        dx,
                        dy,
                        dw,
                        dh,
                        0,
                        0,
                        iw,
                        ih,
                        bgra.as_ptr() as *const c_void,
                        &bi,
                        DIB_RGB_COLORS,
                        SRCCOPY,
                    );
                }
            } else if let Some(ref text) = self.preview_text {
                let mut tr = RECT { left: box_r.left + 6, top: box_r.top + 6, right: box_r.right - 6, bottom: box_r.bottom - 6 };
                draw_text(hdc, self.font_mono, text, &mut tr, COLOR_TEXT_DARK, DT_LEFT | DT_WORDBREAK);
            } else if let Some(ref skin) = self.skin {
                skin.no_preview.draw_full(hdc, mem_dc, box_r.left + 50, box_r.top + 40, 96, 96);
            }

            // Properties
            let mut py = box_r.bottom + 12;
            if let Some(ei) = self.selected_entry_idx {
                if let Some(e) = self.entries.get(ei) {
                    let mut nr = RECT { left: px + 10, top: py, right: w - 8, bottom: py + 20 };
                    draw_text(hdc, self.font_bold, &e.name, &mut nr, COLOR_TEXT_DARK, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
                    py += 22;

                    let badge = format!("类型：{}", category_badge(e.is_dir, &e.ext));
                    let mut br = RECT { left: px + 10, top: py, right: w - 8, bottom: py + 18 };
                    draw_text(hdc, self.font_small, &badge, &mut br, COLOR_TEXT_MUTED, DT_LEFT | DT_SINGLELINE);
                    py += 19;

                    if !e.is_dir {
                        let sz = if e.size > 0 {
                            e.size
                        } else {
                            self.meta_cache.get(&ei).map(|m| m.0).unwrap_or(0)
                        };
                        if sz > 0 {
                            let s = format!("大小：{}", crate::model::format_size(sz));
                            let mut sr = RECT { left: px + 10, top: py, right: w - 8, bottom: py + 18 };
                            draw_text(hdc, self.font_small, &s, &mut sr, COLOR_TEXT_MUTED, DT_LEFT | DT_SINGLELINE);
                            py += 19;
                        }
                    }
                    if let Some((_, _, _, ow, oh)) = self.preview_img {
                        let s = format!("尺寸：{} × {}", ow, oh);
                        let mut dr = RECT { left: px + 10, top: py, right: w - 8, bottom: py + 18 };
                        draw_text(hdc, self.font_small, &s, &mut dr, COLOR_TEXT_MUTED, DT_LEFT | DT_SINGLELINE);
                        py += 19;
                    }
                    let mt = if e.modified_unix > 0 {
                        e.modified_unix
                    } else {
                        self.meta_cache.get(&ei).map(|m| m.1).unwrap_or(0)
                    };
                    if mt > 0 {
                        let s = format!("修改：{}", crate::model::format_unix_time(mt));
                        let mut tr = RECT { left: px + 10, top: py, right: w - 8, bottom: py + 18 };
                        draw_text(hdc, self.font_small, &s, &mut tr, COLOR_TEXT_MUTED, DT_LEFT | DT_SINGLELINE);
                        py += 22;
                    }
                    if let Some(ref skin) = self.skin {
                        let mr = RECT { left: px + 10, top: py + 4, right: px + 112, bottom: py + 28 };
                        let col = if self.hover == HitZone::BtnMoreProp { 1 } else { 0 };
                        skin.btn_more_prop.draw_grid(hdc, mem_dc, mr.left, mr.top, 102, 24, 3, 1, col, 0);
                        self.zones.push((mr, HitZone::BtnMoreProp));
                    }

                    // Tag color bar at bottom
                    let ty = h - STATUS_H - 54;
                    let mut tl = RECT { left: px + 10, top: ty, right: w - 8, bottom: ty + 18 };
                    draw_text(hdc, self.font_small, "标记文件", &mut tl, COLOR_TEXT_HINT, DT_LEFT | DT_SINGLELINE);
                    let cur_tag = self.config.get_tag(&e.full_path());
                    if let Some(ref skin) = self.skin {
                        for idx in 0..8u8 {
                            let tr = RECT { left: px + 10 + (idx as i32) * 23, top: ty + 22, right: px + 30 + (idx as i32) * 23, bottom: ty + 42 };
                            let col = if self.hover == HitZone::Tag(idx) { 1 } else { 0 };
                            let row = if cur_tag == idx { 1 } else { 0 };
                            skin.colors[idx as usize].draw_grid(hdc, mem_dc, tr.left, tr.top, 20, 20, 3, 2, col, row);
                            self.zones.push((tr, HitZone::Tag(idx)));
                        }
                    }
                }
            } else {
                let mut r = RECT { left: px + 10, top: py, right: w - 8, bottom: py + 20 };
                draw_text(hdc, self.font_small, "未选择文件", &mut r, COLOR_TEXT_HINT, DT_LEFT | DT_SINGLELINE);
            }
        }

        // 6. Status bar
        let sb_rect = RECT { left: 0, top: h - STATUS_H, right: w, bottom: h };
        unsafe { FillRect(hdc, &sb_rect, brush_accent); }
        let sel_count = unsafe { SendMessageW(self.hwnd_list, LVM_GETSELECTEDCOUNT, 0, 0) };
        let status_left = if sel_count > 1 {
            format!("当前共选择 {} 个文件(夹)", sel_count)
        } else {
            self.status_text.clone()
        };
        let mut sl_rect = RECT { left: 10, top: sb_rect.top, right: w - 180, bottom: sb_rect.bottom };
        draw_text(hdc, self.font_small, &status_left, &mut sl_rect, COLOR_WHITE, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

        let ver = format!("So What v{}", APP_VERSION);
        let mut vr_rect = RECT { left: w - 180, top: sb_rect.top, right: w - 10, bottom: sb_rect.bottom };
        let ver_col = if self.hover == HitZone::VersionLink { COLOR_DIR_BG } else { COLOR_WHITE };
        draw_text(hdc, self.font_small, &ver, &mut vr_rect, ver_col, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        self.zones.push((vr_rect, HitZone::VersionLink));

        // 7. Outer 1px #2CACD6 border
        unsafe { FrameRect(hdc, &rc, brush_accent); }

        unsafe {
            DeleteObject(brush_white as HGDIOBJ);
            DeleteObject(brush_accent as HGDIOBJ);
            DeleteObject(brush_dir as HGDIOBJ);
            DeleteObject(brush_gray as HGDIOBJ);
            DeleteObject(brush_cat_sel as HGDIOBJ);
            DeleteObject(brush_cat_hov as HGDIOBJ);
            DeleteObject(brush_preview_bg as HGDIOBJ);
            DeleteDC(mem_dc);
        }
    }

    fn hit_test(&self, x: i32, y: i32) -> HitZone {
        for (r, z) in &self.zones {
            if x >= r.left && x < r.right && y >= r.top && y < r.bottom {
                return *z;
            }
        }
        HitZone::None
    }

    fn show_context_menu_from_hwnd(hwnd: HWND) {
        let info = STATE.with(|s| {
            let Ok(b) = s.try_borrow() else { return None };
            let st = b.as_ref()?;
            let rows = st.selected_rows();
            let first_row = *rows.first()?;
            let ei = *st.filtered.get(first_row)?;
            let entry = st.entries.get(ei)?.clone();
            let items: Vec<(usize, String)> = rows
                .iter()
                .filter_map(|&r| st.filtered.get(r).copied())
                .filter_map(|idx| st.entries.get(idx).map(|e| (idx, e.full_path())))
                .collect();
            Some((entry, items))
        });
        let Some((entry, items)) = info else {
            return;
        };
        let paths: Vec<String> = items.iter().map(|(_, p)| p.clone()).collect();
        let full_path = entry.full_path();

        unsafe {
            let hmenu = CreatePopupMenu();
            let hsub = CreatePopupMenu();
            AppendMenuW(hmenu, MF_STRING, IDM_OPEN as usize, to_wide_null("打开").as_ptr());
            AppendMenuW(hmenu, MF_STRING, IDM_EXPLORE as usize, to_wide_null("打开文件路径").as_ptr());
            AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
            AppendMenuW(hsub, MF_STRING, IDM_COPY_NAME as usize, to_wide_null("拷贝文件名").as_ptr());
            AppendMenuW(hsub, MF_STRING, IDM_COPY_PATH as usize, to_wide_null("拷贝文件完整路径").as_ptr());
            AppendMenuW(hsub, MF_STRING, IDM_COPY_DIR as usize, to_wide_null("拷贝文件目录").as_ptr());
            AppendMenuW(hmenu, MF_POPUP, hsub as usize, to_wide_null("拷贝文件信息").as_ptr());
            AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
            AppendMenuW(hmenu, MF_STRING, IDM_SEARCH_DIR as usize, to_wide_null("搜索当前目录").as_ptr());
            AppendMenuW(hmenu, MF_STRING, IDM_EXCLUDE_DIR as usize, to_wide_null("排除搜索当前目录").as_ptr());
            AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
            let del_recycle_lbl = if paths.len() > 1 {
                format!("删除所选 {} 项 (回收站)", paths.len())
            } else {
                "删除 (回收站)".to_string()
            };
            let del_perm_lbl = if paths.len() > 1 {
                format!("彻底删除所选 {} 项 (极速)", paths.len())
            } else {
                "彻底删除 (极速)".to_string()
            };
            AppendMenuW(hmenu, MF_STRING, IDM_DELETE_RECYCLE as usize, to_wide_null(&del_recycle_lbl).as_ptr());
            AppendMenuW(hmenu, MF_STRING, IDM_DELETE_PERMANENT as usize, to_wide_null(&del_perm_lbl).as_ptr());
            AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
            AppendMenuW(hmenu, MF_STRING, IDM_PROPS as usize, to_wide_null("系统菜单项 (属性)").as_ptr());

            let mut pt: POINT = std::mem::zeroed();
            GetCursorPos(&mut pt);
            let cmd = TrackPopupMenu(hmenu, TPM_RIGHTBUTTON | TPM_RETURNCMD, pt.x, pt.y, 0, hwnd, null()) as u32;
            DestroyMenu(hmenu);

            let target_dir = if entry.is_dir { full_path.clone() } else { entry.dir.clone() };
            match cmd {
                IDM_OPEN => {
                    if paths.len() > 10 {
                        let msg = to_wide_null(&format!("一次选择打开 {} 个项目可能需要较长时间，确定继续吗？", paths.len()));
                        let title = to_wide_null("提示");
                        if MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), 0x24) != 6 {
                            return;
                        }
                    }
                    for p in paths {
                        if std::path::Path::new(&p).exists() {
                            platform::open_file(&p);
                        } else {
                            let msg = to_wide_null(&format!("该文件已被删除或移动：\n{}", p));
                            let title = to_wide_null("提示");
                            MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), 0x30);
                        }
                    }
                }
                IDM_EXPLORE => {
                    if std::path::Path::new(&full_path).exists() {
                        platform::explore_and_select(&full_path);
                    } else if std::path::Path::new(&entry.dir).exists() {
                        platform::open_file(&entry.dir);
                    } else {
                        let msg = to_wide_null(&format!("该文件及目录均已不存在：\n{}", full_path));
                        let title = to_wide_null("提示");
                        MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), 0x30);
                    }
                }
                IDM_COPY_NAME => platform::copy_to_clipboard(hwnd, &entry.name),
                IDM_COPY_PATH => platform::copy_to_clipboard(hwnd, &full_path),
                IDM_COPY_DIR => platform::copy_to_clipboard(hwnd, &entry.dir),
                IDM_SEARCH_DIR => {
                    STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.search_dir = Some(target_dir);
                                st.layout();
                                st.apply_filter_and_sort();
                            }
                        }
                    });
                }
                IDM_EXCLUDE_DIR => {
                    STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                if !st.config.excluded_dirs.iter().any(|x| x.eq_ignore_ascii_case(&target_dir)) {
                                    st.config.excluded_dirs.push(target_dir);
                                    st.config.save();
                                    st.apply_filter_and_sort();
                                }
                            }
                        }
                    });
                }
                IDM_DELETE_RECYCLE => {
                    let t0 = std::time::Instant::now();
                    let removed = platform::delete_to_recycle_bin(&paths);
                    let elapsed = t0.elapsed().as_secs_f32();
                    STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                for (idx, p) in &items {
                                    if !std::path::Path::new(p).exists() {
                                        st.deleted_indices.insert(*idx);
                                        st.meta_cache.remove(idx);
                                    }
                                }
                                st.selected_entry_idx = None;
                                st.preview_img = None;
                                st.preview_text = None;
                                st.apply_filter_and_sort();
                                st.status_text = format!(
                                    "已移入回收站 {} 项 · {:.2}s",
                                    removed, elapsed
                                );
                                InvalidateRect(hwnd, null(), 0);
                            }
                        }
                    });
                }
                IDM_DELETE_PERMANENT => {
                    let prompt = if paths.len() == 1 {
                        format!("确定彻底删除（不经回收站，无法恢复）？\n\n{}", paths[0])
                    } else {
                        format!(
                            "确定彻底删除所选 {} 项（不经回收站，无法恢复）？",
                            paths.len()
                        )
                    };
                    let msg = to_wide_null(&prompt);
                    let title = to_wide_null("彻底删除确认");
                    if MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), 0x34 /* MB_YESNO | MB_ICONWARNING */) != 6 {
                        return;
                    }
                    let t0 = std::time::Instant::now();
                    let (ok, fail) = platform::fast_delete_permanent(&paths);
                    let elapsed = t0.elapsed().as_secs_f32();
                    STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                for (idx, p) in &items {
                                    if !std::path::Path::new(p).exists() {
                                        st.deleted_indices.insert(*idx);
                                        st.meta_cache.remove(idx);
                                    }
                                }
                                st.selected_entry_idx = None;
                                st.preview_img = None;
                                st.preview_text = None;
                                st.apply_filter_and_sort();
                                st.status_text = if fail > 0 {
                                    format!("彻底删除完成：成功 {} 项，失败 {} 项 · {:.2}s", ok, fail, elapsed)
                                } else {
                                    format!("已极速彻底删除 {} 项 · {:.2}s", ok, elapsed)
                                };
                                InvalidateRect(hwnd, null(), 0);
                            }
                        }
                    });
                }
                IDM_PROPS => {
                    if std::path::Path::new(&full_path).exists() {
                        platform::show_file_properties(&full_path);
                    } else {
                        let msg = to_wide_null(&format!("该文件已被删除或移动：\n{}", full_path));
                        let title = to_wide_null("提示");
                        MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), 0x30);
                    }
                }
                _ => {}
            }
        }
    }

    fn update_selection_preview(&mut self) {
        let rows = self.selected_rows();
        let new_ei = rows.first().and_then(|&r| self.filtered.get(r)).copied();
        if new_ei != self.selected_entry_idx {
            self.selected_entry_idx = new_ei;
            if let Some(ei) = new_ei {
                let _ = self.resolve_meta(ei);
            }
            self.preview_img = None;
            self.preview_text = None;
            let new_path = new_ei.and_then(|i| self.entries.get(i)).map(|e| e.full_path());
            if new_path != self.preview_path {
                self.preview_path = new_path.clone();
                if let Some(p) = new_path {
                    let _ = self.preview_req_tx.send(p);
                }
            }
            unsafe { InvalidateRect(self.hwnd, null(), 0); }
        }
    }
}

fn draw_text(hdc: HDC, font: HFONT, text: &str, rect: &mut RECT, color: COLORREF, flags: u32) {
    let w = to_wide_null(text);
    unsafe {
        let old_f = SelectObject(hdc, font as HGDIOBJ);
        SetTextColor(hdc, color);
        DrawTextW(hdc, w.as_ptr(), (w.len() - 1) as i32, rect, flags);
        SelectObject(hdc, old_f);
    }
}

unsafe extern "system" fn main_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_GETMINMAXINFO => {
            let mmi = lparam as *mut windows_sys::Win32::UI::WindowsAndMessaging::MINMAXINFO;
            if !mmi.is_null() {
                (*mmi).ptMinTrackSize.x = 630;
                (*mmi).ptMinTrackSize.y = 527;
            }
            0
        }
        WM_SIZE => {
            STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    st.layout();
                }
            });
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.paint(hdc);
                    }
                }
            });
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    let h = st.hit_test(x, y);
                    if h != st.hover {
                        st.hover = h;
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
            });
            0
        }
        WM_LBUTTONDBLCLK => {
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            if y < HEADER_H {
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.is_maximized = !st.is_maximized;
                        ShowWindow(hwnd, if st.is_maximized { SW_MAXIMIZE } else { SW_RESTORE });
                    }
                });
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let mut action = HitZone::None;
            STATE.with(|s| {
                if let Some(st) = s.borrow().as_ref() {
                    action = st.hit_test(x, y);
                }
            });

            match action {
                HitZone::BtnClose => {
                    PostMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                HitZone::BtnMin => {
                    ShowWindow(hwnd, SW_MINIMIZE);
                }
                HitZone::BtnMax => {
                    STATE.with(|s| {
                        if let Some(st) = s.borrow_mut().as_mut() {
                            st.is_maximized = !st.is_maximized;
                            ShowWindow(hwnd, if st.is_maximized { SW_MAXIMIZE } else { SW_RESTORE });
                        }
                    });
                }
                HitZone::BtnSetting => show_settings_dialog(hwnd),
                HitZone::VersionLink => show_about_dialog(hwnd),
                HitZone::BtnSelectDir => {
                    if let Some(folder) = platform::pick_folder(hwnd, "选择需要搜索的文件(夹)") {
                        STATE.with(|s| {
                            if let Some(st) = s.borrow_mut().as_mut() {
                                st.search_dir = Some(folder);
                                st.layout();
                                st.apply_filter_and_sort();
                            }
                        });
                    }
                }
                HitZone::BtnClearDir => {
                    STATE.with(|s| {
                        if let Some(st) = s.borrow_mut().as_mut() {
                            st.search_dir = None;
                            st.layout();
                            st.apply_filter_and_sort();
                        }
                    });
                }
                HitZone::BtnTogglePreview => {
                    STATE.with(|s| {
                        if let Some(st) = s.borrow_mut().as_mut() {
                            st.config.show_preview = !st.config.show_preview;
                            st.config.save();
                            st.layout();
                        }
                    });
                }
                HitZone::Cat(i) => {
                    STATE.with(|s| {
                        if let Some(st) = s.borrow_mut().as_mut() {
                            st.category = Category::ALL_CATEGORIES[i];
                            st.apply_filter_and_sort();
                        }
                    });
                }
                HitZone::BtnMoreProp => {
                    let path = STATE.with(|s| {
                        let Ok(b) = s.try_borrow() else { return None };
                        b.as_ref()
                            .and_then(|st| st.selected_entry_idx.and_then(|i| st.entries.get(i)).map(|e| e.full_path()))
                    });
                    if let Some(p) = path {
                        if std::path::Path::new(&p).exists() {
                            platform::show_file_properties(&p);
                        } else {
                            let msg = to_wide_null(&format!("该文件已被删除或移动：\n{}", p));
                            let title = to_wide_null("提示");
                            MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), 0x30);
                        }
                    }
                }
                HitZone::Tag(idx) => {
                    STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                if let Some(ei) = st.selected_entry_idx {
                                    if let Some(e) = st.entries.get(ei) {
                                        let p = e.full_path();
                                        st.config.set_tag(&p, idx);
                                        st.config.save();
                                        InvalidateRect(hwnd, null(), 0);
                                    }
                                }
                            }
                        }
                    });
                }
                HitZone::None if y < HEADER_H => {
                    // Drag borderless header bar
                    ReleaseCapture();
                    SendMessageW(hwnd, 0x00A1 /* WM_NCLBUTTONDOWN */, HTCAPTION as usize, 0);
                }
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as usize;
            let code = ((wparam >> 16) & 0xFFFF) as u32;
            if id == IDC_EDIT_SEARCH && code == EN_CHANGE {
                SetTimer(hwnd, TIMER_SEARCH, 80, None);
            }
            0
        }
        WM_TIMER => {
            if wparam == TIMER_SEARCH {
                KillTimer(hwnd, TIMER_SEARCH);
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        let len = GetWindowTextLengthW(st.hwnd_edit) as usize;
                        let mut buf = vec![0u16; len + 1];
                        GetWindowTextW(st.hwnd_edit, buf.as_mut_ptr(), (len + 1) as i32);
                        st.query = String::from_utf16_lossy(&buf[..len]);
                        st.apply_filter_and_sort();
                    }
                });
            } else if wparam == TIMER_POLL {
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        let mut changed = false;
                        while let Ok(ev) = st.scan_rx.try_recv() {
                            match ev {
                                IndexEvent::Status(txt) => {
                                    st.status_text = txt;
                                    InvalidateRect(hwnd, null(), 0);
                                }
                                IndexEvent::LoadedFromCache(list) => {
                                    st.entries = list;
                                    st.meta_cache.clear();
                                    st.deleted_indices.clear();
                                    st.is_scanning = false;
                                    changed = true;
                                }
                                IndexEvent::ReplaceAll(list) => {
                                    st.entries = list;
                                    st.meta_cache.clear();
                                    st.deleted_indices.clear();
                                    changed = true;
                                }
                                IndexEvent::ScanFinished(_total) => {
                                    st.is_scanning = false;
                                    changed = true;
                                }
                            }
                        }
                        if changed {
                            st.apply_filter_and_sort();
                        }
                    }
                });
            }
            0
        }
        WM_APP_PREVIEW_DONE => {
            STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    while let Ok(msg) = st.preview_res_rx.try_recv() {
                        if st.preview_path.as_deref() == Some(msg.path.as_str()) {
                            st.preview_img = None;
                            st.preview_text = None;
                            match msg.data {
                                PreviewData::Image { bgra, w, h, orig_w, orig_h } => {
                                    st.preview_img = Some((bgra, w as i32, h as i32, orig_w, orig_h));
                                }
                                PreviewData::Text(t) => {
                                    st.preview_text = Some(t);
                                }
                                PreviewData::None => {}
                            }
                            InvalidateRect(hwnd, null(), 0);
                        }
                    }
                }
            });
            0
        }
        WM_NOTIFY => {
            let hdr = lparam as *const NMHDR;
            if !hdr.is_null() && (*hdr).idFrom == IDC_LISTVIEW {
                match (*hdr).code {
                    LVN_GETDISPINFOW => {
                        let di = lparam as *mut NMLVDISPINFOW;
                        let item = &mut (*di).item;
                        STATE.with(|s| {
                            if let Ok(mut b) = s.try_borrow_mut() {
                                if let Some(st) = b.as_mut() {
                                    let row = item.iItem as usize;
                                    if let Some(&ei) = st.filtered.get(row) {
                                        if item.iSubItem == 0 && (item.mask & LVIF_IMAGE) != 0 {
                                            item.iImage = st.resolve_icon_index(ei);
                                        }
                                        if (item.mask & LVIF_TEXT) != 0 {
                                            let txt = match item.iSubItem {
                                                0 => st.entries.get(ei).map(|e| {
                                                    let tag = st.config.get_tag(&e.full_path());
                                                    if tag > 0 {
                                                        format!("● {}", e.name)
                                                    } else {
                                                        e.name.clone()
                                                    }
                                                }).unwrap_or_default(),
                                                1 => st.entries.get(ei).map(|e| e.dir.clone()).unwrap_or_default(),
                                                2 => {
                                                    let is_dir = st.entries.get(ei).map(|e| e.is_dir).unwrap_or(true);
                                                    if is_dir {
                                                        String::new()
                                                    } else {
                                                        let (sz, _) = st.resolve_meta(ei);
                                                        if sz > 0 {
                                                            crate::model::format_size(sz)
                                                        } else {
                                                            String::new()
                                                        }
                                                    }
                                                }
                                                3 => {
                                                    let (_, mt) = st.resolve_meta(ei);
                                                    crate::model::format_unix_time(mt)
                                                }
                                                _ => String::new(),
                                            };
                                            st.disp_buf = to_wide_null(&txt);
                                            let max_ch = (item.cchTextMax as usize).min(st.disp_buf.len());
                                            if max_ch > 0 && !item.pszText.is_null() {
                                                std::ptr::copy_nonoverlapping(
                                                    st.disp_buf.as_ptr(),
                                                    item.pszText,
                                                    max_ch,
                                                );
                                                *item.pszText.add(max_ch - 1) = 0;
                                            }
                                        }
                                    }
                                }
                            }
                        });
                    }
                    LVN_COLUMNCLICK => {
                        let nm = lparam as *const NMLISTVIEW;
                        let col = match (*nm).iSubItem {
                            0 => SortColumn::Name,
                            1 => SortColumn::Path,
                            2 => SortColumn::Size,
                            _ => SortColumn::Modified,
                        };
                        STATE.with(|s| {
                            if let Ok(mut b) = s.try_borrow_mut() {
                                if let Some(st) = b.as_mut() {
                                    if st.sort_col == col {
                                        st.sort_order = st.sort_order.toggle();
                                    } else {
                                        st.sort_col = col;
                                        st.sort_order = SortOrder::Asc;
                                    }
                                    st.apply_filter_and_sort();
                                }
                            }
                        });
                    }
                    LVN_ITEMCHANGED => {
                        let nm = lparam as *const NMLISTVIEW;
                        if !nm.is_null() && ((*nm).uNewState & 0x0002 /* LVIS_SELECTED */) != 0 {
                            STATE.with(|s| {
                                if let Ok(mut b) = s.try_borrow_mut() {
                                    if let Some(st) = b.as_mut() {
                                        st.update_selection_preview();
                                    }
                                }
                            });
                        }
                    }
                    NM_DBLCLK => {
                        let path = STATE.with(|s| {
                            let Ok(b) = s.try_borrow() else { return None };
                            let st = b.as_ref()?;
                            let rows = st.selected_rows();
                            let r = *rows.first()?;
                            let ei = *st.filtered.get(r)?;
                            st.entries.get(ei).map(|e| e.full_path())
                        });
                        if let Some(p) = path {
                            if std::path::Path::new(&p).exists() {
                                platform::open_file(&p);
                            } else {
                                let msg = to_wide_null(&format!("该文件已被删除或移动：\n{}", p));
                                let title = to_wide_null("提示");
                                MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), 0x30);
                            }
                        }
                    }
                    NM_RCLICK => {
                        AppState::show_context_menu_from_hwnd(hwnd);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_HOTKEY => {
            if wparam as i32 == HOTKEY_ID {
                let vis = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd) };
                if vis != 0 {
                    ShowWindow(hwnd, SW_HIDE);
                } else {
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                    STATE.with(|s| {
                        if let Some(st) = s.borrow().as_ref() {
                            SetFocus(st.hwnd_edit);
                        }
                    });
                }
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            UnregisterHotKey(hwnd, HOTKEY_ID);
            STATE.with(|s| {
                if let Some(st) = s.borrow_mut().take() {
                    st.scan_cancel.store(true, Ordering::Relaxed);
                    st.config.save();
                    DeleteObject(st.font_ui as HGDIOBJ);
                    DeleteObject(st.font_small as HGDIOBJ);
                    DeleteObject(st.font_bold as HGDIOBJ);
                    DeleteObject(st.font_title as HGDIOBJ);
                    DeleteObject(st.font_mono as HGDIOBJ);
                }
            });
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// --- Settings Dialog ---
struct SettingsDlgData {
    hwnd_chk: HWND,
    hwnd_list: HWND,
    excluded: Vec<String>,
    auto_start: bool,
    saved: bool,
    rebuild_requested: bool,
}

thread_local! {
    static SET_DATA: RefCell<Option<SettingsDlgData>> = const { RefCell::new(None) };
}

unsafe extern "system" fn settings_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as u32;
            match id {
                101 => {
                    // Add dir
                    if let Some(d) = platform::pick_folder(hwnd, "请选择需要排除的目录") {
                        SET_DATA.with(|s| {
                            if let Some(dt) = s.borrow_mut().as_mut() {
                                if !dt.excluded.iter().any(|x| x.eq_ignore_ascii_case(&d)) {
                                    SendMessageW(dt.hwnd_list, LB_ADDSTRING, 0, to_wide_null(&d).as_ptr() as isize);
                                    dt.excluded.push(d);
                                }
                            }
                        });
                    }
                }
                102 => {
                    // Remove selected
                    SET_DATA.with(|s| {
                        if let Some(dt) = s.borrow_mut().as_mut() {
                            let idx = SendMessageW(dt.hwnd_list, LB_GETCURSEL, 0, 0);
                            if idx >= 0 && (idx as usize) < dt.excluded.len() {
                                SendMessageW(dt.hwnd_list, LB_DELETESTRING, idx as usize, 0);
                                dt.excluded.remove(idx as usize);
                            }
                        }
                    });
                }
                103 => {
                    // Clear all
                    SET_DATA.with(|s| {
                        if let Some(dt) = s.borrow_mut().as_mut() {
                            SendMessageW(dt.hwnd_list, LB_RESETCONTENT, 0, 0);
                            dt.excluded.clear();
                        }
                    });
                }
                104 => {
                    // Rebuild index
                    SET_DATA.with(|s| {
                        if let Some(dt) = s.borrow_mut().as_mut() {
                            dt.rebuild_requested = true;
                        }
                    });
                    DestroyWindow(hwnd);
                }
                1 => {
                    // OK
                    SET_DATA.with(|s| {
                        if let Some(dt) = s.borrow_mut().as_mut() {
                            dt.auto_start = SendMessageW(dt.hwnd_chk, BM_GETCHECK, 0, 0) as u32 == BST_CHECKED;
                            dt.saved = true;
                        }
                    });
                    DestroyWindow(hwnd);
                }
                2 => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, _lparam),
    }
}

unsafe fn show_settings_dialog(owner: HWND) {
    let hinst = GetModuleHandleW(null());
    let cls_name = to_wide_null("ShanDianSettingsWnd");
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(settings_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: null_mut(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: CreateSolidBrush(COLOR_WHITE),
        lpszMenuName: null(),
        lpszClassName: cls_name.as_ptr(),
    };
    RegisterClassW(&wc);

    let (auto_start, excluded, font_ui) = STATE.with(|s| {
        let b = s.borrow();
        let st = b.as_ref().unwrap();
        (st.config.auto_start, st.config.excluded_dirs.clone(), st.font_ui)
    });

    let sx = (GetSystemMetrics(SM_CXSCREEN) - 480) / 2;
    let sy = (GetSystemMetrics(SM_CYSCREEN) - 380) / 2;
    let hwnd = CreateWindowExW(
        0,
        cls_name.as_ptr(),
        to_wide_null("系统设置").as_ptr(),
        WS_CAPTION | WS_SYSMENU | WS_VISIBLE | WS_CLIPCHILDREN,
        sx,
        sy,
        480,
        380,
        owner,
        null_mut(),
        hinst,
        null(),
    );

    let btn_cls = to_wide_null("BUTTON");
    let static_cls = to_wide_null("STATIC");
    let lb_cls = to_wide_null("LISTBOX");

    let lbl1 = CreateWindowExW(0, static_cls.as_ptr(), to_wide_null("开机启动设置（开机自动启动可加快索引速度）").as_ptr(), WS_CHILD | WS_VISIBLE, 24, 18, 420, 20, hwnd, null_mut(), hinst, null());
    let chk = CreateWindowExW(0, btn_cls.as_ptr(), to_wide_null("开机时自动启动").as_ptr(), WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX as u32, 34, 42, 200, 22, hwnd, null_mut(), hinst, null());
    SendMessageW(chk, BM_SETCHECK, if auto_start { BST_CHECKED as usize } else { BST_UNCHECKED as usize }, 0);

    let lbl2 = CreateWindowExW(0, static_cls.as_ptr(), to_wide_null("全局唤醒热键：Alt + Space").as_ptr(), WS_CHILD | WS_VISIBLE, 24, 76, 300, 20, hwnd, null_mut(), hinst, null());

    let lbl3 = CreateWindowExW(0, static_cls.as_ptr(), to_wide_null("排除目录（排除目录中的文件不会出现在搜索结果中）：").as_ptr(), WS_CHILD | WS_VISIBLE, 24, 108, 420, 20, hwnd, null_mut(), hinst, null());
    let b_add = CreateWindowExW(0, btn_cls.as_ptr(), to_wide_null("添加目录").as_ptr(), WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 24, 132, 76, 24, hwnd, 101 as _, hinst, null());
    let b_rem = CreateWindowExW(0, btn_cls.as_ptr(), to_wide_null("移除目录").as_ptr(), WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 106, 132, 76, 24, hwnd, 102 as _, hinst, null());
    let b_clr = CreateWindowExW(0, btn_cls.as_ptr(), to_wide_null("清空目录").as_ptr(), WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 188, 132, 76, 24, hwnd, 103 as _, hinst, null());
    let b_reb = CreateWindowExW(0, btn_cls.as_ptr(), to_wide_null("重建索引").as_ptr(), WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 360, 132, 84, 24, hwnd, 104 as _, hinst, null());

    let lb = CreateWindowExW(0, lb_cls.as_ptr(), null(), WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL | LBS_NOTIFY as u32, 24, 164, 420, 120, hwnd, null_mut(), hinst, null());
    for d in &excluded {
        SendMessageW(lb, LB_ADDSTRING, 0, to_wide_null(d).as_ptr() as isize);
    }

    let b_ok = CreateWindowExW(0, btn_cls.as_ptr(), to_wide_null("确定").as_ptr(), WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 260, 298, 86, 28, hwnd, 1 as _, hinst, null());
    let b_cancel = CreateWindowExW(0, btn_cls.as_ptr(), to_wide_null("取消").as_ptr(), WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 358, 298, 86, 28, hwnd, 2 as _, hinst, null());

    for ctl in [lbl1, chk, lbl2, lbl3, b_add, b_rem, b_clr, b_reb, lb, b_ok, b_cancel] {
        SendMessageW(ctl, 0x0030 /* WM_SETFONT */, font_ui as usize, 1);
    }

    SET_DATA.with(|s| {
        *s.borrow_mut() = Some(SettingsDlgData {
            hwnd_chk: chk,
            hwnd_list: lb,
            excluded,
            auto_start,
            saved: false,
            rebuild_requested: false,
        });
    });

    // Modal loop
    let mut msg: MSG = std::mem::zeroed();
    while windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd) != 0 {
        if GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        } else {
            break;
        }
    }

    if let Some(dt) = SET_DATA.with(|s| s.borrow_mut().take()) {
        STATE.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut() {
                if dt.saved {
                    st.config.auto_start = dt.auto_start;
                    st.config.excluded_dirs = dt.excluded;
                    st.config.save();
                    platform::set_auto_start(st.config.auto_start);
                    st.apply_filter_and_sort();
                }
                if dt.rebuild_requested {
                    st.restart_scan();
                }
            }
        });
    }
}

unsafe fn show_about_dialog(owner: HWND) {
    let msg = to_wide_null(&format!(
        "软件名：So What (搜啥呢) v1.0\n\n简介：一个平平无奇、甚至有点嚣张的本地文件搜索工具。\n\n快捷键：\n• Alt + Space：显示 / 隐藏主窗口\n• Shift + K：清除当前搜索目录\n• 双击结果：打开文件或目录\n• 右键多选：批量移入回收站 / 极速彻底删除\n\n当前版本：{}",
        APP_VERSION
    ));
    let title = to_wide_null("关于 So What");
    MessageBoxW(owner, msg.as_ptr(), title.as_ptr(), 0x40);
}

pub fn run() {
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES,
        };
        InitCommonControlsEx(&icc);

        let hinst = GetModuleHandleW(null());
        let app_icon = windows_sys::Win32::UI::WindowsAndMessaging::LoadIconW(hinst, 1 as *const u16);
        let cls_name = to_wide_null("SoWhatFinderWnd");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(main_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: app_icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let sx = (GetSystemMetrics(SM_CXSCREEN) - 900) / 2;
        let sy = (GetSystemMetrics(SM_CYSCREEN) - 527) / 2;
        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            to_wide_null("So What").as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_MINIMIZEBOX | 0x00040000 /* WS_THICKFRAME */,
            sx,
            sy,
            900,
            527,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        if !app_icon.is_null() {
            SendMessageW(hwnd, 0x0080 /* WM_SETICON */, 0 /* ICON_SMALL */, app_icon as isize);
            SendMessageW(hwnd, 0x0080 /* WM_SETICON */, 1 /* ICON_BIG */, app_icon as isize);
        }

        let font_ui = make_font("Microsoft YaHei", 13, false);
        let font_small = make_font("Microsoft YaHei", 12, false);
        let font_bold = make_font("Microsoft YaHei", 13, true);
        let font_title = make_font("Microsoft YaHei", 20, true);
        let font_mono = make_font("Consolas", 11, false);

        let hwnd_edit = CreateWindowExW(
            0,
            to_wide_null("EDIT").as_ptr(),
            to_wide_null("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            12,
            HEADER_H + 11,
            600,
            20,
            hwnd,
            IDC_EDIT_SEARCH as _,
            hinst,
            null(),
        );
        SendMessageW(hwnd_edit, 0x0030 /* WM_SETFONT */, font_ui as usize, 1);
        // Pick a playful placeholder from the So What set
        const PLACEHOLDERS: [&str; 4] = [
            "所以，你想搜点啥玩意？",
            "快点输，别磨叽...",
            "有本事你写个我找不到的文件名",
            "输吧，找不着可别怪我",
        ];
        let ph_idx = (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as usize)
            .unwrap_or(0))
            % PLACEHOLDERS.len();
        SendMessageW(hwnd_edit, 0x1501, 1, to_wide_null(PLACEHOLDERS[ph_idx]).as_ptr() as isize);

        let hwnd_list = CreateWindowExW(
            0,
            to_wide_null("SysListView32").as_ptr(),
            to_wide_null("").as_ptr(),
            WS_CHILD | WS_VISIBLE | LVS_REPORT | LVS_OWNERDATA | LVS_SHOWSELALWAYS,
            SIDEBAR_W + 1,
            HEADER_H + SEARCH_BAR_H,
            640,
            390,
            hwnd,
            IDC_LISTVIEW as _,
            hinst,
            null(),
        );
        SendMessageW(hwnd_list, 0x0030 /* WM_SETFONT */, font_small as usize, 1);
        SendMessageW(
            hwnd_list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_GRIDLINES) as isize,
        );

        // Attach native 16x16 Windows folder (index 0) and file (index 1) icons,
        // growing dynamically per file extension via `ext_icon_cache`.
        let himl = ImageList_Create(16, 16, ILC_COLOR32 | ILC_MASK, 64, 64);
        if himl != 0 {
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL,
            };
            use windows_sys::Win32::UI::Shell::{
                SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES,
            };
            use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;
            for (name, attrs) in [("folder", FILE_ATTRIBUTE_DIRECTORY), ("file", FILE_ATTRIBUTE_NORMAL)] {
                let mut sfi: SHFILEINFOW = std::mem::zeroed();
                let wn = to_wide_null(name);
                let ok = SHGetFileInfoW(
                    wn.as_ptr(),
                    attrs,
                    &mut sfi,
                    size_of::<SHFILEINFOW>() as u32,
                    SHGFI_ICON | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES,
                );
                if ok != 0 && !sfi.hIcon.is_null() {
                    ImageList_ReplaceIcon(himl, -1, sfi.hIcon);
                    DestroyIcon(sfi.hIcon);
                }
            }
            SendMessageW(hwnd_list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, himl);
        }

        let cols: [(&str, i32, i32); 4] = [
            ("文件名", 230, LVCFMT_LEFT),
            ("文件路径", 240, LVCFMT_LEFT),
            ("文件大小", 82, LVCFMT_RIGHT),
            ("修改时间", 122, LVCFMT_LEFT),
        ];
        for (i, (title, width, fmt)) in cols.iter().enumerate() {
            let mut tw = to_wide_null(title);
            let col = LVCOLUMNW {
                mask: LVCF_FMT | LVCF_WIDTH | LVCF_TEXT,
                fmt: *fmt,
                cx: *width,
                pszText: tw.as_mut_ptr(),
                cchTextMax: tw.len() as i32,
                iSubItem: i as i32,
                iImage: 0,
                iOrder: 0,
                cxMin: 0,
                cxDefault: 0,
                cxIdeal: 0,
            };
            SendMessageW(hwnd_list, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
        }

        let hdc = windows_sys::Win32::Graphics::Gdi::GetDC(hwnd);
        let skin = SkinAssets::load(hdc);
        windows_sys::Win32::Graphics::Gdi::ReleaseDC(hwnd, hdc);

        let config = AppConfig::load();
        let (scan_tx, scan_rx) = unbounded();
        let scan_cancel = Arc::new(AtomicBool::new(false));
        start_scan_thread(scan_tx.clone(), scan_cancel.clone(), true);

        let (preview_req_tx, preview_res_rx) = start_preview_worker(hwnd as isize);

        STATE.with(|s| {
            let mut st = AppState {
                hwnd,
                hwnd_edit,
                hwnd_list,
                font_ui,
                font_small,
                font_bold,
                font_title,
                font_mono,
                skin,
                config,
                entries: Arc::new(Vec::new()),
                filtered: Vec::new(),
                query: String::new(),
                category: Category::All,
                search_dir: None,
                sort_col: SortColumn::Name,
                sort_order: SortOrder::Asc,
                is_scanning: true,
                status_text: "别催，正在翻你那乱七八糟的硬盘...".to_string(),
                hover: HitZone::None,
                is_maximized: false,
                selected_entry_idx: None,
                preview_path: None,
                preview_img: None,
                preview_text: None,
                preview_req_tx,
                preview_res_rx,
                scan_tx,
                scan_rx,
                scan_cancel,
                disp_buf: Vec::new(),
                meta_cache: HashMap::new(),
                himl,
                ext_icon_cache: HashMap::new(),
                deleted_indices: HashSet::new(),
                zones: Vec::new(),
            };
            st.layout();
            *s.borrow_mut() = Some(st);
        });

        // Register global hotkey Alt + Space
        RegisterHotKey(hwnd, HOTKEY_ID, MOD_ALT, VK_SPACE as u32);
        SetTimer(hwnd, TIMER_POLL, 100, None);

        ShowWindow(hwnd, SW_SHOW);
        SetFocus(hwnd_edit);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
