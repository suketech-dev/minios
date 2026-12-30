use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::fs_model::safe_unique_copy_path;

pub fn is_archive_file(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    low.ends_with(".zip")
        || low.ends_with(".tar")
        || low.ends_with(".tar.gz")
        || low.ends_with(".tgz")
        || low.ends_with(".tar.xz")
        || low.ends_with(".tar.bz2")
        || low.ends_with(".tar.zst")
}

fn strip_archive_stem(name: &str) -> String {
    let low = name.to_ascii_lowercase();
    for suf in [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst", ".tgz", ".tar", ".zip"] {
        if low.ends_with(suf) && name.len() > suf.len() {
            return name[..name.len() - suf.len()].to_string();
        }
    }
    format!("{name}_extracted")
}

pub fn extract_archive(archive: &Path, dest_parent: &Path) -> Result<PathBuf, String> {
    let name = archive
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Invalid archive name".to_string())?;
    let stem = strip_archive_stem(name);
    let dest_dir = safe_unique_copy_path(dest_parent, &stem);
    fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;

    let low = name.to_ascii_lowercase();
    let status = if low.ends_with(".zip") {
        let py = "import os,stat,sys,zipfile\ndst=os.path.realpath(sys.argv[2])\nwith zipfile.ZipFile(sys.argv[1]) as z:\n  for info in z.infolist():\n    if stat.S_ISLNK(info.external_attr >> 16): raise ValueError('unsafe link')\n    p=os.path.realpath(os.path.join(dst,info.filename))\n    if not (p==dst or p.startswith(dst+os.sep)): raise ValueError('unsafe path')\n  z.extractall(dst)";
        Command::new("python3")
            .args(["-c", py])
            .arg(archive)
            .arg(&dest_dir)
            .status()
            .map_err(|e| e.to_string())?
    } else {
        let py = "import os,sys,tarfile\ndst=os.path.realpath(sys.argv[2])\nwith tarfile.open(sys.argv[1],'r:*') as tf:\n  for m in tf.getmembers():\n    p=os.path.realpath(os.path.join(dst,m.name))\n    if m.name.startswith('/') or '..' in m.name.split('/') or not (p==dst or p.startswith(dst+os.sep)): raise ValueError('unsafe path')\n    if m.issym() or m.islnk(): raise ValueError('unsafe link')\n  tf.extractall(dst)";
        Command::new("python3")
            .args(["-c", py])
            .arg(archive)
            .arg(&dest_dir)
            .status()
            .map_err(|e| e.to_string())?
    };

    if status.success() {
        Ok(dest_dir)
    } else {
        let _ = fs::remove_dir_all(&dest_dir);
        Err(format!("Extract failed (exit {:?})", status.code()))
    }
}

pub fn compress_to_zip(src: &Path) -> Result<PathBuf, String> {
    let parent = src.parent().ok_or_else(|| "No parent directory".to_string())?;
    let name = src
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Invalid item name".to_string())?;
    let zip_path = safe_unique_copy_path(parent, &format!("{name}.zip"));

    let py = "import os,sys,zipfile\nsrc,out=sys.argv[1],sys.argv[2]\nbase=os.path.dirname(src)\nwith zipfile.ZipFile(out,'w',zipfile.ZIP_DEFLATED) as z:\n  if os.path.isdir(src):\n    for r,ds,fs in os.walk(src):\n      if not ds and not fs:\n        z.writestr(os.path.relpath(r,base).rstrip('/')+'/', '')\n      for f in fs:\n        p=os.path.join(r,f)\n        if os.path.islink(p): continue\n        z.write(p,os.path.relpath(p,base))\n  elif not os.path.islink(src):\n    z.write(src,os.path.basename(src))";
    let status = Command::new("python3")
        .args(["-c", py])
        .arg(src)
        .arg(&zip_path)
        .status()
        .map_err(|e| e.to_string())?;

    if status.success() {
        Ok(zip_path)
    } else {
        let _ = fs::remove_file(&zip_path);
        Err(format!("Compress failed (exit {:?})", status.code()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_archive_extensions() {
        assert!(is_archive_file("backup.tar.gz"));
        assert!(is_archive_file("docs.ZIP"));
        assert!(!is_archive_file("photo.png"));
    }

    #[test]
    fn compresses_and_extracts_zip_roundtrip() {
        let tmp = std::env::temp_dir().join("minios_files_test_zip");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).ok();
        let src = tmp.join("hello.txt");
        fs::write(&src, "zen archive test").ok();
        let zip = compress_to_zip(&src).expect("zip");
        assert!(zip.is_file());
        let out_dir = extract_archive(&zip, &tmp).expect("extract");
        let extracted = fs::read_to_string(out_dir.join("hello.txt")).expect("read");
        assert_eq!(extracted, "zen archive test");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rejects_tar_path_traversal() {
        let tmp = std::env::temp_dir().join("minios_files_test_badtar");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).ok();
        let bad = tmp.join("evil.tar");
        let py = "import io,sys,tarfile\nwith tarfile.open(sys.argv[1],'w') as t:\n  ti=tarfile.TarInfo('../escape.txt'); ti.size=1; t.addfile(ti,io.BytesIO(b'x'))";
        let _ = Command::new("python3").args(["-c", py]).arg(&bad).status();
        assert!(extract_archive(&bad, &tmp).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn compress_to_zip_skips_broken_symlink_and_keeps_empty_dir() {
        let base = std::env::temp_dir().join(format!("minios_zipedge_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let src = base.join("pkg");
        fs::create_dir_all(src.join("empty_sub")).unwrap();
        let _ = std::os::unix::fs::symlink("/nonexistent/target", src.join("broken_link"));
        let zip = compress_to_zip(&src).expect("zip should succeed");
        let ext = extract_archive(&zip, &base).expect("extract should succeed");
        let has_empty = ext.join("pkg/empty_sub").is_dir();
        let _ = fs::remove_dir_all(&base);
        assert!(has_empty);
    }
}
