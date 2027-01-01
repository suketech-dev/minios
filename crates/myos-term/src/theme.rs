use gtk4::gdk;
use gtk4::pango;
use vte4::prelude::*;

pub const DEFAULT_FONT: &str = "Google Sans Code 11";
pub const MIN_SCALE: f64 = 0.6;
pub const MAX_SCALE: f64 = 2.5;
pub const SCALE_STEP: f64 = 0.1;

const PALETTE_HEX: [&str; 16] = [
    "#181b26", "#f87171", "#4ade80", "#fbbf24",
    "#60a5fa", "#c084fc", "#22d3ee", "#e5e7eb",
    "#4b5563", "#fca5a5", "#86efac", "#fde68a",
    "#93c5fd", "#d8b4fe", "#67e8f9", "#f9fafb",
];

pub const TERM_CSS: &str = r#"
window.term-window {
  background-color: transparent;
  box-shadow: none;
  color: #e5e7eb;
}
.term-shell {
  background-color: rgba(16, 18, 26, 0.94);
  border: 1px solid rgba(255, 255, 255, 0.13);
  border-radius: 14px;
}
.term-header {
  background-color: rgba(20, 22, 32, 0.96);
  border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 14px 14px 0 0;
  padding: 5px 10px;
  min-height: 34px;
}
.term-body {
  margin: 8px 12px 10px 12px;
  background-color: transparent;
}
vte-terminal, scrolledwindow {
  background-color: transparent;
}
button.term-tab-btn {
  background-color: transparent;
  background-image: none;
  border: none;
  box-shadow: none;
  border-radius: 999px;
  min-height: 24px;
  min-width: 72px;
  padding: 0 12px;
  color: rgba(229, 231, 235, 0.68);
  font-size: 12px;
  font-weight: 500;
}
button.term-tab-btn:hover { background-color: rgba(255, 255, 255, 0.09); color: #f9fafb; }
button.term-tab-btn.active { background-color: rgba(99, 102, 241, 0.24); color: #e0e7ff; box-shadow: inset 0 0 0 1px rgba(99, 102, 241, 0.45); }
button.term-icon-btn {
  background-color: transparent;
  background-image: none;
  border: none;
  box-shadow: none;
  border-radius: 999px;
  min-height: 24px;
  min-width: 24px;
  padding: 0 6px;
  color: rgba(229, 231, 235, 0.8);
}
button.term-icon-btn:hover { background-color: rgba(255, 255, 255, 0.12); color: #ffffff; }
.term-search-bar, .term-ai-bar {
  background-color: rgba(20, 22, 32, 0.98);
  border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  padding: 6px 10px;
}
.term-ai-preview {
  font-family: "Google Sans Code", monospace;
  font-size: 12px;
  color: #c7d2fe;
}
.term-ai-warn {
  color: #fbbf24;
  font-weight: 600;
}
button.term-ai-act {
  background-color: rgba(99, 102, 241, 0.24);
  background-image: none;
  border: none;
  border-radius: 999px;
  min-height: 24px;
  padding: 0 10px;
  color: #f9fafb;
  font-size: 12px;
}
button.term-ai-act:hover { background-color: rgba(99, 102, 241, 0.4); }
"#;

pub fn clamp_scale(scale: f64) -> f64 {
    scale.clamp(MIN_SCALE, MAX_SCALE)
}

fn rgba(spec: &str) -> gdk::RGBA {
    gdk::RGBA::parse(spec).unwrap_or_else(|_| gdk::RGBA::new(0.08, 0.09, 0.13, 0.94))
}

pub fn apply_terminal_style(term: &vte4::Terminal) {
    let fg = rgba("#e5e7eb");
    let bg = rgba("#10121a");
    let cursor = rgba("#6366f1");
    let cursor_fg = rgba("#ffffff");
    let highlight = rgba("rgba(99, 102, 241, 0.35)");
    let colors: Vec<gdk::RGBA> = PALETTE_HEX.iter().map(|h| rgba(h)).collect();
    let refs: Vec<&gdk::RGBA> = colors.iter().collect();

    term.set_colors(Some(&fg), Some(&bg), &refs);
    term.set_color_cursor(Some(&cursor));
    term.set_color_cursor_foreground(Some(&cursor_fg));
    term.set_color_highlight(Some(&highlight));
    term.set_font(Some(&pango::FontDescription::from_string(DEFAULT_FONT)));
    term.set_scrollback_lines(10_000);
    term.set_audible_bell(false);
    term.set_mouse_autohide(true);
    term.set_allow_hyperlink(true);
    term.set_cursor_blink_mode(vte4::CursorBlinkMode::On);
    term.search_set_wrap_around(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_font_scale_bounds() {
        assert!((clamp_scale(0.1) - MIN_SCALE).abs() < f64::EPSILON);
        assert!((clamp_scale(9.0) - MAX_SCALE).abs() < f64::EPSILON);
        assert!((clamp_scale(1.2) - 1.2).abs() < f64::EPSILON);
    }

    #[test]
    fn palette_has_16_valid_hex_entries() {
        assert_eq!(PALETTE_HEX.len(), 16);
        assert!(PALETTE_HEX.iter().all(|h| h.starts_with('#') && h.len() == 7));
    }
}
