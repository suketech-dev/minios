use std::process::Command;

use gtk4::{gdk, glib};

fn parse_ppm_p6(data: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut i = 0usize;
    let mut tokens = Vec::with_capacity(4);
    while tokens.len() < 4 && i < data.len() {
        while i < data.len() && data[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < data.len() && data[i] == b'#' {
            while i < data.len() && data[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let start = i;
        while i < data.len() && !data[i].is_ascii_whitespace() {
            i += 1;
        }
        if start == i {
            break;
        }
        tokens.push(std::str::from_utf8(&data[start..i]).ok()?);
    }
    if tokens.len() < 4 || tokens[0] != "P6" || tokens[3] != "255" {
        return None;
    }
    let w: usize = tokens[1].parse().ok()?;
    let h: usize = tokens[2].parse().ok()?;
    if i >= data.len() || !data[i].is_ascii_whitespace() {
        return None;
    }
    i += 1;
    let need = w.checked_mul(h)?.checked_mul(3)?;
    if data.len().saturating_sub(i) < need {
        return None;
    }
    Some((w, h, data[i..i + need].to_vec()))
}

fn box_blur_rgb(src: &mut [u8], w: usize, h: usize, radius: usize, passes: usize) {
    if w == 0 || h == 0 || radius == 0 {
        return;
    }
    let mut tmp = vec![0u8; src.len()];
    let win = (radius * 2 + 1) as u32;
    let r_i = radius as isize;
    let w_max = (w - 1) as isize;
    let h_max = (h - 1) as isize;
    for _ in 0..passes {
        for y in 0..h {
            let row = y * w;
            let mut acc = [0u32; 3];
            for k in -r_i..=r_i {
                let x = k.clamp(0, w_max) as usize;
                let idx = (row + x) * 3;
                acc[0] += src[idx] as u32;
                acc[1] += src[idx + 1] as u32;
                acc[2] += src[idx + 2] as u32;
            }
            for x in 0..w {
                let dst = (row + x) * 3;
                tmp[dst] = (acc[0] / win) as u8;
                tmp[dst + 1] = (acc[1] / win) as u8;
                tmp[dst + 2] = (acc[2] / win) as u8;
                let rx = (x as isize - r_i).clamp(0, w_max) as usize;
                let ax = (x as isize + r_i + 1).clamp(0, w_max) as usize;
                let ri = (row + rx) * 3;
                let ai = (row + ax) * 3;
                for c in 0..3 {
                    acc[c] = acc[c] + src[ai + c] as u32 - src[ri + c] as u32;
                }
            }
        }
        for x in 0..w {
            let mut acc = [0u32; 3];
            for k in -r_i..=r_i {
                let y = k.clamp(0, h_max) as usize;
                let idx = (y * w + x) * 3;
                acc[0] += tmp[idx] as u32;
                acc[1] += tmp[idx + 1] as u32;
                acc[2] += tmp[idx + 2] as u32;
            }
            for y in 0..h {
                let dst = (y * w + x) * 3;
                src[dst] = (acc[0] / win) as u8;
                src[dst + 1] = (acc[1] / win) as u8;
                src[dst + 2] = (acc[2] / win) as u8;
                let ry = (y as isize - r_i).clamp(0, h_max) as usize;
                let ay = (y as isize + r_i + 1).clamp(0, h_max) as usize;
                let ri = (ry * w + x) * 3;
                let ai = (ay * w + x) * 3;
                for c in 0..3 {
                    acc[c] = acc[c] + tmp[ai + c] as u32 - tmp[ri + c] as u32;
                }
            }
        }
    }
}

pub(crate) fn capture_blurred_backdrop() -> Option<gdk::Texture> {
    let out = Command::new("grim")
        .args(["-s", "0.25", "-t", "ppm", "-"])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.len() < 16 {
        return None;
    }
    let (w, h, mut rgb) = parse_ppm_p6(&out.stdout)?;
    box_blur_rgb(&mut rgb, w, h, 7, 3);
    let bytes = glib::Bytes::from_owned(rgb);
    let pb = gtk4::gdk_pixbuf::Pixbuf::from_bytes(
        &bytes,
        gtk4::gdk_pixbuf::Colorspace::Rgb,
        false,
        8,
        w as i32,
        h as i32,
        (w * 3) as i32,
    );
    Some(gdk::Texture::for_pixbuf(&pb))
}

pub(crate) fn generate_blurred_wallpaper(input: &str, output: &str) -> Result<(), String> {
    let pb = gtk4::gdk_pixbuf::Pixbuf::from_file(input).map_err(|e| format!("{e}"))?;
    let (sw, sh) = (pb.width() as f64, pb.height() as f64);
    let sc = (360.0 / sw).max(225.0 / sh);
    let (nw, nh) = ((sw * sc).ceil() as i32, (sh * sc).ceil() as i32);
    let scaled = pb.scale_simple(nw, nh, gtk4::gdk_pixbuf::InterpType::Bilinear).ok_or("scale")?;
    let crop = scaled.new_subpixbuf(((nw - 360) / 2).max(0), ((nh - 225) / 2).max(0), 360.min(nw), 225.min(nh));
    let (w, h, nc, rs) = (crop.width() as usize, crop.height() as usize, crop.n_channels() as usize, crop.rowstride() as usize);
    let raw = crop.read_pixel_bytes();
    let mut rgb = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let (si, di) = (y * rs + x * nc, (y * w + x) * 3);
            if nc >= 3 {
                rgb[di..di + 3].copy_from_slice(&raw[si..si + 3]);
            } else {
                let g = raw[si];
                rgb[di] = g;
                rgb[di + 1] = g;
                rgb[di + 2] = g;
            }
        }
    }
    box_blur_rgb(&mut rgb, w, h, 9, 3);
    let bytes = glib::Bytes::from_owned(rgb);
    let out = gtk4::gdk_pixbuf::Pixbuf::from_bytes(&bytes, gtk4::gdk_pixbuf::Colorspace::Rgb, false, 8, w as i32, h as i32, (w * 3) as i32);
    let tmp = format!("{output}.tmp");
    out.savev(&tmp, "png", &[]).map_err(|e| format!("{e}"))?;
    std::fs::rename(&tmp, output).map_err(|e| format!("{e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{box_blur_rgb, parse_ppm_p6};

    #[test]
    fn parses_valid_ppm_and_rejects_truncated() {
        let mut ppm = b"P6\n# comment\n2 1\n255\n".to_vec();
        ppm.extend_from_slice(&[10, 20, 30, 40, 50, 60]);
        let (w, h, rgb) = parse_ppm_p6(&ppm).expect("valid ppm");
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgb, vec![10, 20, 30, 40, 50, 60]);
        assert!(parse_ppm_p6(&ppm[..ppm.len() - 1]).is_none());
    }

    #[test]
    fn box_blur_preserves_uniform_color() {
        let mut rgb = vec![120u8; 4 * 4 * 3];
        box_blur_rgb(&mut rgb, 4, 4, 2, 2);
        assert!(rgb.iter().all(|&v| v == 120));
    }
}
