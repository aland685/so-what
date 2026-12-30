//! File category classification matching FinderFS.dll extension tables.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    All,
    Image,
    Doc,
    Video,
    Audio,
    MobApp,
    Folder,
}

impl Category {
    pub const ALL_CATEGORIES: [Category; 7] = [
        Category::All,
        Category::Image,
        Category::Doc,
        Category::Video,
        Category::Audio,
        Category::MobApp,
        Category::Folder,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::All => "所有",
            Category::Image => "图片",
            Category::Doc => "文档",
            Category::Video => "视频",
            Category::Audio => "音频",
            Category::MobApp => "手机",
            Category::Folder => "目录",
        }
    }

    pub fn tooltip(self) -> &'static str {
        match self {
            Category::All => "所有文件",
            Category::Image => "图片",
            Category::Doc => "文档",
            Category::Video => "视频",
            Category::Audio => "音频",
            Category::MobApp => "手机应用",
            Category::Folder => "目录",
        }
    }

    pub fn matches(self, is_dir: bool, ext_lower: &str) -> bool {
        match self {
            Category::All => true,
            Category::Folder => is_dir,
            Category::Image => !is_dir && is_image_ext(ext_lower),
            Category::Doc => !is_dir && is_doc_ext(ext_lower),
            Category::Video => !is_dir && is_video_ext(ext_lower),
            Category::Audio => !is_dir && is_audio_ext(ext_lower),
            Category::MobApp => !is_dir && is_mobapp_ext(ext_lower),
        }
    }
}

pub fn extract_ext_lower(name: &str) -> String {
    match name.rfind('.') {
        Some(pos) if pos + 1 < name.len() => name[pos + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

pub fn is_image_ext(ext: &str) -> bool {
    matches!(
        ext,
        "jpg" | "jpe" | "gif" | "png" | "bmp" | "dib" | "tif" | "pcx" | "ico" | "pcd" | "psd"
            | "jpeg" | "jeif" | "tiff" | "icns" | "webp" | "svg" | "heic" | "heif" | "jfif"
            | "raw" | "cr2" | "nef" | "arw" | "avif"
    )
}

pub fn is_previewable_image(ext: &str) -> bool {
    matches!(
        ext,
        "jpg" | "jpe" | "jpeg" | "jfif" | "png" | "gif" | "bmp" | "ico" | "tif" | "tiff" | "webp"
    )
}

pub fn is_previewable_text(ext: &str) -> bool {
    matches!(
        ext,
        "txt" | "md" | "log" | "ini" | "cfg" | "conf" | "xml" | "json" | "yaml" | "yml" | "toml"
            | "csv" | "html" | "htm" | "css" | "js" | "ts" | "rs" | "py" | "c" | "cpp" | "h"
            | "hpp" | "java" | "cs" | "go" | "php" | "rb" | "sql" | "sh" | "bat" | "cmd" | "ps1"
            | "lrc" | "reg" | "inf"
    )
}

pub fn is_video_ext(ext: &str) -> bool {
    matches!(
        ext,
        "avi" | "asf" | "wmv" | "avs" | "flv" | "mkv" | "mov" | "3gp" | "mp4" | "mpg" | "ogm"
            | "vob" | "rm" | "ts" | "tp" | "ifo" | "nsv" | "mpeg" | "rmvb" | "swf" | "fla"
            | "flc" | "pcs" | "pic" | "m4v" | "webm"
    )
}

pub fn is_audio_ext(ext: &str) -> bool {
    matches!(
        ext,
        "au" | "ra" | "aac" | "ac3" | "aif" | "snd" | "cda" | "dts" | "mid" | "mod" | "mp3"
            | "mp2" | "mp1" | "mpa" | "ape" | "mpc" | "mp+" | "tta" | "ogg" | "wav" | "wma"
            | "m3u" | "flac" | "midi" | "ttpl" | "ttbl" | "aifc" | "aiff" | "m4a" | "opus"
    )
}

pub fn is_doc_ext(ext: &str) -> bool {
    matches!(
        ext,
        "doc" | "dot" | "rtf" | "docx" | "docm" | "dotx" | "xls" | "xlt" | "csv" | "xlsx"
            | "xlsm" | "xlsb" | "xlam" | "xltx" | "xltm" | "ppt" | "pps" | "pot" | "pptx"
            | "pptm" | "ppsx" | "ppsm" | "potx" | "potm" | "mdb" | "adp" | "grv" | "xml"
            | "eml" | "one" | "pub" | "vsd" | "vdx" | "vss" | "vsx" | "vst" | "odt" | "ods"
            | "odp" | "odg" | "odm" | "ots" | "otp" | "ott" | "123" | "wkl" | "wks" | "sda"
            | "sdd" | "pdg" | "caj" | "djv" | "djvu" | "htm" | "mht" | "html" | "pdf" | "txt"
            | "md" | "epub" | "mobi" | "azw3" | "chm" | "wps" | "et" | "dps" | "json" | "yaml"
            | "yml" | "ini" | "log" | "lrc" | "sql" | "py" | "rs" | "c" | "cpp" | "h" | "hpp"
            | "java" | "cs" | "js" | "ts" | "php" | "rb" | "go" | "css" | "asp" | "aspx" | "jsp"
    )
}

pub fn is_mobapp_ext(ext: &str) -> bool {
    matches!(ext, "apk" | "ipa" | "xap" | "hap" | "aab" | "pxl" | "deb")
}

pub fn category_badge(is_dir: bool, ext: &str) -> &'static str {
    if is_dir {
        "目录"
    } else if is_image_ext(ext) {
        "图片"
    } else if is_doc_ext(ext) {
        "文档"
    } else if is_video_ext(ext) {
        "视频"
    } else if is_audio_ext(ext) {
        "音频"
    } else if is_mobapp_ext(ext) {
        "应用"
    } else if matches!(ext, "zip" | "rar" | "7z" | "gz" | "tar" | "bz2" | "cab" | "arj" | "lzh" | "ace") {
        "压缩"
    } else if matches!(ext, "exe" | "msi" | "com" | "bat" | "cmd" | "scr" | "cpl") {
        "程序"
    } else {
        "文件"
    }
}
