use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use gtk4::gdk;
use gtk4::gdk_pixbuf::Pixbuf;
use gtk4::glib;
use gtk4::prelude::Cast;

const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_CACHE_ENTRIES: usize = 128;

pub struct RawImage {
    pub width: i32,
    pub height: i32,
    pub rowstride: usize,
    pub has_alpha: bool,
    pub bytes: glib::Bytes,
}

pub fn decode_scaled_image(path: &Path, max_w: i32, max_h: i32) -> Option<RawImage> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_IMAGE_BYTES { return None; }
    let pb = Pixbuf::from_file_at_scale(path, max_w, max_h, true).ok()?;
    let (width, height) = (pb.width(), pb.height());
    let rowstride = usize::try_from(pb.rowstride()).ok()?;
    if width <= 0 || height <= 0 || rowstride == 0 { return None; }
    Some(RawImage { width, height, rowstride, has_alpha: pb.has_alpha(), bytes: pb.read_pixel_bytes() })
}

pub fn raw_to_texture(raw: &RawImage) -> gdk::Texture {
    let fmt = if raw.has_alpha { gdk::MemoryFormat::R8g8b8a8 } else { gdk::MemoryFormat::R8g8b8 };
    gdk::MemoryTexture::new(raw.width, raw.height, fmt, &raw.bytes, raw.rowstride).upcast()
}

#[derive(Default)]
pub struct ThumbCache {
    map: HashMap<(PathBuf, u64), gdk::Texture>,
}

impl ThumbCache {
    pub fn get(&self, path: &Path, mtime: u64) -> Option<gdk::Texture> {
        self.map.get(&(path.to_path_buf(), mtime)).cloned()
    }
    pub fn insert(&mut self, path: PathBuf, mtime: u64, tex: gdk::Texture) {
        if self.map.len() >= MAX_CACHE_ENTRIES { self.map.clear(); }
        self.map.insert((path, mtime), tex);
    }
}
