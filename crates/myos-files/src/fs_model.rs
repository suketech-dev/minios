use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub modified_secs: u64,
    pub is_hidden: bool,
    pub icon_name: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Modified,
}

pub fn icon_for_entry(name: &str, is_dir: bool) -> &'static str {
    if is_dir {
        return match name {
            "Desktop" => "user-desktop",
            "Documents" => "folder-documents",
            "Downloads" => "folder-download",
            "Pictures" => "folder-pictures",
            "Music" => "folder-music",
            "Videos" => "folder-videos",
            _ => "folder",
        };
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" | "ico" => "image-x-generic",
        "mp4" | "mkv" | "webm" | "mov" | "avi" => "video-x-generic",
        "mp3" | "flac" | "wav" | "ogg" | "m4a" => "audio-x-generic",
        "pdf" => "application-pdf",
        "zip" | "tar" | "gz" | "xz" | "zst" | "7z" | "rar" | "bz2" => "package-x-generic",
        "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "cpp" | "h" | "go" | "sh" | "toml"
        | "json" | "yaml" | "yml" | "css" | "html" | "xml" | "sql" => "text-x-script",
        "md" | "txt" | "log" | "conf" | "ini" | "csv" => "text-x-generic",
        _ => "text-x-generic",
    }
}

pub fn read_dir_entries(
    dir: &Path,
    show_hidden: bool,
    sort_key: SortKey,
    filter_query: &str,
) -> Result<Vec<FileEntry>, String> {
    let rd = fs::read_dir(dir).map_err(|e| format!("Cannot open {}: {e}", dir.display()))?;
    let q = filter_query.trim().to_ascii_lowercase();
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let is_hidden = name.starts_with('.');
        if is_hidden && !show_hidden {
            continue;
        }
        if !q.is_empty() && !name.to_ascii_lowercase().contains(&q) {
            continue;
        }
        let path = entry.path();
        let meta = entry.metadata().ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let size = if is_dir {
            0
        } else {
            meta.as_ref().map(|m| m.len()).unwrap_or(0)
        };
        let modified_secs = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let icon_name = icon_for_entry(&name, is_dir);
        items.push(FileEntry {
            name,
            path,
            is_dir,
            size,
            modified_secs,
            is_hidden,
            icon_name,
        });
    }

    items.sort_by(|a, b| {
        b.is_dir.cmp(&a.is_dir).then_with(|| match sort_key {
            SortKey::Name => a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()),
            SortKey::Size => b
                .size
                .cmp(&a.size)
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase())),
            SortKey::Modified => b
                .modified_secs
                .cmp(&a.modified_secs)
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase())),
        })
    });
    Ok(items)
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_age(epoch_secs: u64) -> String {
    if epoch_secs == 0 {
        return "--".to_string();
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(epoch_secs);
    let diff = now.saturating_sub(epoch_secs);
    if diff < 60 {
        "Just now".to_string()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else if diff < 86400 * 30 {
        format!("{}d ago", diff / 86400)
    } else {
        format!("{}mo ago", diff / (86400 * 30))
    }
}

pub fn breadcrumb_segments(path: &Path, home: &Path) -> Vec<(String, PathBuf)> {
    let mut segs = Vec::new();
    if let Ok(rel) = path.strip_prefix(home) {
        segs.push(("Home".to_string(), home.to_path_buf()));
        let mut cur = home.to_path_buf();
        for comp in rel.components() {
            let label = comp.as_os_str().to_string_lossy().to_string();
            cur.push(comp.as_os_str());
            segs.push((label, cur.clone()));
        }
        return segs;
    }

    segs.push(("/".to_string(), PathBuf::from("/")));
    let mut cur = PathBuf::from("/");
    for comp in path.components() {
        let s = comp.as_os_str().to_string_lossy();
        if s == "/" || s.is_empty() {
            continue;
        }
        cur.push(comp.as_os_str());
        segs.push((s.to_string(), cur.clone()));
    }
    segs
}

pub fn disk_usage(path: &Path) -> Option<(u64, u64)> {
    let out = Command::new("df")
        .args(["-B1", "--output=used,size"])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().nth(1)?;
    let mut parts = line.split_whitespace();
    let used: u64 = parts.next()?.parse().ok()?;
    let total: u64 = parts.next()?.parse().ok()?;
    if total == 0 {
        return None;
    }
    Some((used, total))
}

pub fn safe_unique_copy_path(dest_dir: &Path, name: &str) -> PathBuf {
    let candidate = dest_dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name);
    let ext = Path::new(name).extension().and_then(|e| e.to_str());
    for i in 1..=999 {
        let suffix = if i == 1 {
            "copy".to_string()
        } else {
            format!("copy {i}")
        };
        let new_name = match ext {
            Some(e) => format!("{stem} ({suffix}).{e}"),
            None => format!("{stem} ({suffix})"),
        };
        let p = dest_dir.join(new_name);
        if !p.exists() {
            return p;
        }
    }
    dest_dir.join(format!("{name}.copy"))
}

pub fn copy_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    if src.is_dir() {
        fs::create_dir_all(dst).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
            let child_dst = dst.join(entry.file_name());
            copy_recursive(&entry.path(), &child_dst)?;
        }
        Ok(())
    } else {
        fs::copy(src, dst).map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes_cleanly() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(2048), "2 KB");
        assert_eq!(format_size(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_size(2 * 1024 * 1024 * 1024), "2.0 GB");
    }

    #[test]
    fn builds_home_relative_breadcrumbs() {
        let home = PathBuf::from("/home/popsuke");
        let target = PathBuf::from("/home/popsuke/Downloads/shots");
        let segs = breadcrumb_segments(&target, &home);
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[0].0, "Home");
        assert_eq!(segs[1].0, "Downloads");
        assert_eq!(segs[2].0, "shots");
    }

    #[test]
    fn builds_root_breadcrumbs() {
        let home = PathBuf::from("/home/popsuke");
        let target = PathBuf::from("/etc/systemd");
        let segs = breadcrumb_segments(&target, &home);
        assert_eq!(segs[0].0, "/");
        assert_eq!(segs[1].0, "etc");
        assert_eq!(segs[2].0, "systemd");
    }

    #[test]
    fn maps_file_and_folder_icons() {
        assert_eq!(icon_for_entry("Downloads", true), "folder-download");
        assert_eq!(icon_for_entry("main.rs", false), "text-x-script");
        assert_eq!(icon_for_entry("photo.png", false), "image-x-generic");
        assert_eq!(icon_for_entry("report.pdf", false), "application-pdf");
    }

    #[test]
    fn computes_unique_copy_name_without_collision() {
        let tmp = std::env::temp_dir().join("minios_files_test_copy");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).ok();
        let orig = tmp.join("note.txt");
        fs::write(&orig, "hi").ok();
        let next = safe_unique_copy_path(&tmp, "note.txt");
        assert_eq!(
            next.file_name().and_then(|s| s.to_str()),
            Some("note (copy).txt")
        );
        let _ = fs::remove_dir_all(&tmp);
    }
}
