use std::cell::Cell;
use std::fs::{self, File};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use zip::{write::SimpleFileOptions, ZipWriter};

// Bot API sends files up to 50 MB
pub const TELEGRAM_LIMIT: u64 = 50 * 1024 * 1024;

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

// folders first, then files, by name
pub fn list_dir(path: &Path, show_hidden: bool) -> io::Result<Vec<Entry>> {
    let mut entries: Vec<Entry> = fs::read_dir(path)?.flatten()
        .filter(|e| show_hidden || !is_hidden(e))
        .map(|e| {
            // follows links, unlike DirEntry::metadata
            let meta = fs::metadata(e.path()).ok();
            let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
            Entry {
                name: e.file_name().to_string_lossy().to_string(),
                path: e.path(),
                is_dir,
                size: meta.as_ref().filter(|_| !is_dir).map_or(0, |m| m.len()),
                modified: meta.and_then(|m| m.modified().ok()),
            }
        })
        .collect();

    entries.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase()));
    Ok(entries)
}

fn is_hidden(entry: &fs::DirEntry) -> bool {
    let name = entry.file_name();
    let name = name.to_string_lossy();
    if name.starts_with('.') || name.starts_with('$') {
        return true;
    }

    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
        return entry.metadata().is_ok_and(|m| m.file_attributes() & HIDDEN_OR_SYSTEM != 0);
    }
    #[cfg(not(windows))]
    false
}

// what the person typed or the panel sent
pub fn normalize(path: &str) -> PathBuf {
    let path = path.trim().trim_matches('"');
    // "C:" means the current folder of the drive, not its root
    if path.len() == 2 && path.ends_with(':') {
        return PathBuf::from(format!("{}\\", path));
    }
    if let (Some(rest), Some(home)) = (path.strip_prefix('~'), dirs::home_dir()) {
        return home.join(rest.trim_start_matches(['/', '\\']));
    }
    PathBuf::from(path)
}

pub fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().to_string()
}

pub fn quick_places(russian: bool) -> Vec<(String, PathBuf)> {
    [
        ("🖥", "Desktop", "Рабочий стол", dirs::desktop_dir()),
        ("📄", "Documents", "Документы", dirs::document_dir()),
        ("⬇️", "Downloads", "Загрузки", dirs::download_dir()),
        ("🖼", "Pictures", "Изображения", dirs::picture_dir()),
        ("🎬", "Videos", "Видео", dirs::video_dir()),
        ("🎵", "Music", "Музыка", dirs::audio_dir()),
    ]
    .into_iter()
    .filter_map(|(icon, en, ru, path)| {
        let path = path.filter(|p| p.is_dir())?;
        Some((format!("{} {}", icon, if russian { ru } else { en }), path))
    })
    .collect()
}

pub fn icon(name: &str, is_dir: bool) -> &'static str {
    if is_dir {
        return "📁";
    }
    let ext = Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "svg" => "🖼",
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" => "🎬",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" => "🎵",
        "zip" | "rar" | "7z" | "tar" | "gz" => "📦",
        "exe" | "msi" | "bat" | "cmd" | "lnk" | "url" => "⚙️",
        "pdf" => "📕",
        "doc" | "docx" | "odt" | "rtf" => "📘",
        "xls" | "xlsx" | "csv" => "📗",
        "ppt" | "pptx" => "📙",
        "txt" | "md" | "log" | "ini" | "json" | "xml" | "yaml" | "yml" | "toml" => "📝",
        "py" | "js" | "ts" | "rs" | "cpp" | "c" | "cs" | "java" | "html" | "css" | "lua" | "ahk" => "💻",
        _ => "📄",
    }
}

// the name comes from the phone: no folders and nothing Windows does not accept
pub fn safe_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or("");
    let name: String = name.chars()
        .map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c })
        .collect();
    let name = name.trim().trim_end_matches('.');
    if name.is_empty() { "file".into() } else { name.into() }
}

// creates "name (1).ext" when the name is taken, never overwrites
pub fn create_unique(folder: &Path, name: &str) -> io::Result<(File, PathBuf)> {
    let name = Path::new(name);
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let ext = name.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();

    let mut n = 0;
    loop {
        let file_name = if n == 0 { format!("{}{}", stem, ext) } else { format!("{} ({}){}", stem, n, ext) };
        let path = folder.join(file_name);
        match File::options().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((file, path)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    }
}

pub fn trash(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|e| e.to_string())
}

// packs a file or a folder. None - the archive is over the limit
pub fn zip(path: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    let exceeded = Rc::new(Cell::new(false));
    let out = Limited { data: io::Cursor::new(Vec::new()), limit, exceeded: exceeded.clone() };
    let mut zip = ZipWriter::new(out);
    let base = path.parent().unwrap_or(path);

    let mut stack = vec![path.to_path_buf()];
    while let Some(path) = stack.pop() {
        // links are not followed: they can lead back to the same folder
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if meta.is_dir() {
            if let Ok(entries) = fs::read_dir(&path) {
                stack.extend(entries.flatten().map(|e| e.path()));
            }
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        // busy and forbidden files are skipped
        let Ok(mut file) = File::open(&path) else { continue };

        let name = path.strip_prefix(base).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        let options = SimpleFileOptions::default().large_file(meta.len() > u32::MAX as u64);
        let result = zip.start_file(name, options)
            .map_err(io::Error::from)
            .and_then(|_| io::copy(&mut file, &mut zip));
        if exceeded.get() {
            return Ok(None);
        }
        result?;
    }

    match zip.finish() {
        _ if exceeded.get() => Ok(None),
        Ok(out) => Ok(Some(out.data.into_inner())),
        Err(e) => Err(e.into()),
    }
}

struct Limited {
    data: io::Cursor<Vec<u8>>,
    limit: u64,
    exceeded: Rc<Cell<bool>>,
}

impl Write for Limited {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.data.position() + buf.len() as u64 > self.limit {
            self.exceeded.set(true);
            return Err(io::Error::other("the archive is too big"));
        }
        self.data.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for Limited {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.data.seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uploaded_names_stay_in_the_folder() {
        assert_eq!(safe_name("..\\..\\evil.exe"), "evil.exe");
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("a:b?.txt"), "a_b_.txt");
        assert_eq!(safe_name(".."), "file");
        assert_eq!(safe_name(""), "file");
    }

    #[test]
    fn existing_files_are_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "old").unwrap();
        let (_, path) = create_unique(dir.path(), "a.txt").unwrap();
        assert_eq!(name_of(&path), "a (1).txt");
        assert_eq!(fs::read_to_string(dir.path().join("a.txt")).unwrap(), "old");
    }

    #[test]
    fn folders_go_first_and_hidden_are_hidden() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "12345").unwrap();
        fs::write(dir.path().join(".hidden"), "").unwrap();
        fs::create_dir(dir.path().join("Z")).unwrap();

        let names = |hidden| list_dir(dir.path(), hidden).unwrap().into_iter().map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(names(false), ["Z", "a.txt"]);
        assert_eq!(names(true), ["Z", ".hidden", "a.txt"]);
    }

    #[test]
    fn zip_keeps_the_tree_and_respects_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("папка");
        fs::create_dir_all(folder.join("sub")).unwrap();
        fs::write(folder.join("sub").join("a.txt"), "hello").unwrap();

        let data = zip(&folder, 10_000).unwrap().unwrap();
        let mut archive = ::zip::ZipArchive::new(io::Cursor::new(data)).unwrap();
        let text = io::read_to_string(archive.by_name("папка/sub/a.txt").unwrap()).unwrap();
        assert_eq!(text, "hello");

        let noise: Vec<u8> = (0..100_000).map(|_| rand::random()).collect();
        fs::write(folder.join("big.bin"), noise).unwrap();
        assert!(zip(&folder, 10_000).unwrap().is_none());
    }
}
