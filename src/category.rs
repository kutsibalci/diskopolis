// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! File categories: what a building is "made of".

use crate::i18n::Lang;

pub const COUNT: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Category {
    Video,
    Photo,
    Audio,
    Document,
    Archive,
    Code,
    App,
    DiskImage,
    Data,
    Other,
}

use Category::*;

pub const ALL: [Category; COUNT] =
    [Video, Photo, Audio, Document, Archive, Code, App, DiskImage, Data, Other];

impl Category {
    pub fn from_index(i: usize) -> Self {
        ALL.get(i).copied().unwrap_or(Other)
    }

    /// Classify by extension. `name` is only the file name, not the path.
    pub fn of(name: &str) -> Self {
        let Some((stem, ext)) = name.rsplit_once('.') else {
            return Other;
        };
        if stem.is_empty() || ext.len() > 12 {
            return Other;
        }
        match ext.to_ascii_lowercase().as_str() {
            "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "flv" | "m4v" | "mpg" | "mpeg"
            | "m2ts" | "mts" | "vob" | "3gp" | "ogv" | "braw" | "mxf" => Video,

            "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "heif" | "tif" | "tiff"
            | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "orf" | "rw2" | "raf" | "psd"
            | "psb" | "xcf" | "kra" | "svg" | "ai" | "avif" | "jxl" | "blend" | "fig" => Photo,

            "mp3" | "flac" | "wav" | "aac" | "ogg" | "opus" | "m4a" | "wma" | "aiff" | "aif"
            | "mid" | "midi" | "flp" | "als" | "band" => Audio,

            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
            | "txt" | "rtf" | "md" | "epub" | "mobi" | "azw3" | "djvu" | "csv" | "pages"
            | "numbers" | "key" | "udf" => Document,

            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "lz4" | "cab"
            | "arj" | "br" => Archive,

            "rs" | "py" | "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "java" | "kt" | "c"
            | "h" | "cpp" | "hpp" | "cc" | "cs" | "go" | "rb" | "php" | "swift" | "dart"
            | "html" | "css" | "scss" | "json" | "yaml" | "yml" | "toml" | "xml" | "sql" | "sh"
            | "ps1" | "bat" | "lua" | "vue" | "svelte" | "ipynb" | "map" | "o" | "obj" | "rlib"
            | "rmeta" | "pdb" | "pyc" | "class" | "lib" | "a" => Code,

            "exe" | "msi" | "dll" | "sys" | "so" | "dylib" | "apk" | "aab" | "ipa" | "jar"
            | "appimage" | "deb" | "rpm" | "pkg" | "msix" | "appx" | "msp" | "pak" | "vpk"
            | "ucas" | "utoc" | "uasset" | "assets" | "bundle" | "ress" | "wad" | "rpf"
            | "forge" | "bsa" | "ba2" | "bnk" | "wem" | "pck" | "mca" => App,

            "iso" | "img" | "dmg" | "vmdk" | "vdi" | "vhd" | "vhdx" | "qcow2" | "ova" | "wim"
            | "esd" | "bak" | "gho" | "tib" => DiskImage,

            "db" | "sqlite" | "sqlite3" | "mdb" | "accdb" | "mdf" | "ldf" | "ibd" | "parquet"
            | "gguf" | "safetensors" | "onnx" | "pt" | "pth" | "ckpt" | "bin" | "dat" | "data"
            | "log" | "etl" | "cache" | "idx" | "pack" | "pst" | "ost" | "npy" | "h5" => Data,

            _ => Other,
        }
    }

    /// Façade colour, sRGB. Picked to stay apart from each other on both the
    /// night and the day palette.
    pub fn color(self) -> [u8; 3] {
        match self {
            Video => [255, 107, 74],
            Photo => [255, 197, 61],
            Audio => [240, 98, 160],
            Document => [226, 232, 240],
            Archive => [186, 134, 82],
            Code => [61, 214, 140],
            App => [76, 154, 255],
            DiskImage => [164, 120, 255],
            Data => [48, 200, 214],
            Other => [128, 142, 160],
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Video => lang.pick("Video", "Video"),
            Photo => lang.pick("Fotoğraf ve görsel", "Photos & images"),
            Audio => lang.pick("Müzik ve ses", "Music & audio"),
            Document => lang.pick("Belge", "Documents"),
            Archive => lang.pick("Arşiv (zip, rar)", "Archives (zip, rar)"),
            Code => lang.pick("Kod ve derleme", "Code & builds"),
            App => lang.pick("Uygulama ve oyun", "Apps & games"),
            DiskImage => lang.pick("Disk kalıbı ve yedek", "Disk images & backups"),
            Data => lang.pick("Veri, önbellek, model", "Data, caches, models"),
            Other => lang.pick("Diğer", "Other"),
        }
    }

    /// The nickname a city earns when this category dominates it.
    pub fn city_title(self, lang: Lang) -> &'static str {
        match self {
            Video => lang.pick("Sinema Kenti", "Cinema City"),
            Photo => lang.pick("Anı Kenti", "Memory Town"),
            Audio => lang.pick("Müzik Başkenti", "Capital of Sound"),
            Document => lang.pick("Kâğıt Şehir", "Paper City"),
            Archive => lang.pick("Depolar Bölgesi", "Warehouse District"),
            Code => lang.pick("Yazılım Vadisi", "Compile Valley"),
            App => lang.pick("Oyun Metropolü", "Arcade Metropolis"),
            DiskImage => lang.pick("Yedekler Adası", "Backup Island"),
            Data => lang.pick("Veri Limanı", "Data Harbour"),
            Other => lang.pick("Gizemli Kasaba", "Mystery Town"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_by_extension() {
        assert_eq!(Category::of("tatil.MP4"), Video);
        assert_eq!(Category::of("main.rs"), Code);
        assert_eq!(Category::of("backup.tar.gz"), Archive);
        assert_eq!(Category::of("README"), Other);
        assert_eq!(Category::of(".gitignore"), Other);
        assert_eq!(Category::of("weird."), Other);
    }

    #[test]
    fn index_round_trips() {
        for (i, c) in ALL.into_iter().enumerate() {
            assert_eq!(c as usize, i);
            assert_eq!(Category::from_index(i), c);
        }
    }
}
