use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Label, Orientation};

pub const SETTINGS_CSS: &str = r#"
window.settings-window {
  background-color: transparent;
  box-shadow: none;
  color: #e5e7eb;
}
.settings-shell {
  background-color: rgba(16, 18, 26, 0.98);
  border: 1px solid rgba(255, 255, 255, 0.13);
  border-radius: 14px;
}
.settings-header {
  background-color: rgba(20, 22, 32, 0.98);
  border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 14px 14px 0 0;
  padding: 6px 12px;
  min-height: 36px;
}
.settings-title {
  font-size: 13px;
  font-weight: 600;
  color: #f9fafb;
}
.settings-sidebar {
  background-color: rgba(20, 22, 32, 0.94);
  border-right: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 0 0 0 14px;
  padding: 10px 8px;
}
button.settings-nav-btn {
  background-color: transparent;
  background-image: none;
  border: none;
  box-shadow: none;
  border-radius: 8px;
  min-height: 34px;
  padding: 0 10px;
  color: rgba(229, 231, 235, 0.78);
  font-size: 13px;
  font-weight: 500;
}
button.settings-nav-btn:hover { background-color: rgba(255, 255, 255, 0.08); color: #ffffff; }
button.settings-nav-btn.active { background-color: rgba(99, 102, 241, 0.26); color: #ffffff; }
button.settings-close-btn {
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
button.settings-close-btn:hover { background-color: rgba(255, 255, 255, 0.12); color: #ffffff; }
.settings-content {
  padding: 16px 20px;
}
.settings-page-title {
  font-size: 18px;
  font-weight: 600;
  color: #f9fafb;
  margin-bottom: 10px;
}
.settings-section-title {
  font-size: 11.5px;
  font-weight: 600;
  color: rgba(229, 231, 235, 0.56);
  margin-top: 10px;
  margin-bottom: 4px;
}
.settings-card {
  background-color: rgba(255, 255, 255, 0.04);
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 10px;
  padding: 10px 14px;
}
.settings-row-title { font-size: 13px; font-weight: 500; color: #f3f4f6; }
.settings-row-sub { font-size: 11.5px; color: rgba(229, 231, 235, 0.58); }
.settings-value { font-size: 12.5px; color: #c7d2fe; font-feature-settings: "tnum" 1; }
button.settings-pill-btn {
  background-color: rgba(255, 255, 255, 0.08);
  background-image: none;
  border: none;
  border-radius: 999px;
  min-height: 26px;
  padding: 0 12px;
  color: #f3f4f6;
  font-size: 12px;
}
button.settings-pill-btn:hover { background-color: rgba(255, 255, 255, 0.16); }
button.settings-pill-btn.active { background-color: rgba(99, 102, 241, 0.36); color: #ffffff; }
.settings-output {
  font-family: "Google Sans Code", monospace;
  font-size: 11.5px;
  color: #d1d5db;
  background-color: rgba(0, 0, 0, 0.28);
  border-radius: 8px;
  padding: 8px 10px;
}

window.settings-window switch {
  background-image: none;
  background-color: rgba(255, 255, 255, 0.14);
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: 999px;
  box-shadow: none;
  min-width: 42px;
  min-height: 24px;
}
window.settings-window switch:checked {
  background-image: none;
  background-color: #5d9b7e;
  border-color: #5d9b7e;
}
window.settings-window switch > slider {
  background-image: none;
  background-color: #ffffff;
  border: none;
  border-radius: 999px;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.28);
}
window.settings-window scale trough {
  min-height: 6px;
  border-radius: 999px;
  background-color: rgba(255, 255, 255, 0.14);
  border: none;
}
window.settings-window scale highlight {
  min-height: 6px;
  border-radius: 999px;
  background-image: none;
  background-color: #6366f1;
}
window.settings-window scale slider {
  min-width: 16px;
  min-height: 16px;
  margin: -5px;
  border-radius: 999px;
  background-image: none;
  background-color: #ffffff;
  border: none;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.32);
}
window.settings-window passwordentry {
  background-image: none;
  background-color: rgba(255, 255, 255, 0.08);
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: 10px;
  color: #f5f5f7;
}
button.settings-nav-btn.active {
  background-image: none;
  background-color: rgba(99, 102, 241, 0.24);
  border: 1px solid rgba(99, 102, 241, 0.45);
  color: #e0e7ff;
}
button.settings-pill-btn.active {
  background-image: none;
  background-color: rgba(93, 155, 126, 0.26);
  border: 1px solid rgba(93, 155, 126, 0.55);
  color: #d1fae5;
}

.vault-unlocked { color: #f59e0b; font-weight: 600; }
"#;

pub fn make_page_title(text: &str) -> Label {
    let lbl = Label::new(Some(text));
    lbl.set_halign(Align::Start);
    lbl.add_css_class("settings-page-title");
    lbl
}

pub fn make_section_title(text: &str) -> Label {
    let lbl = Label::new(Some(text));
    lbl.set_halign(Align::Start);
    lbl.add_css_class("settings-section-title");
    lbl
}

pub fn make_card() -> GtkBox {
    let b = GtkBox::new(Orientation::Vertical, 10);
    b.add_css_class("settings-card");
    b
}

pub fn make_row(title: &str, subtitle: Option<&str>, control: &impl IsA<gtk4::Widget>) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 12);
    row.set_valign(Align::Center);
    let left = GtkBox::new(Orientation::Vertical, 2);
    left.set_hexpand(true);
    let t = Label::new(Some(title));
    t.set_halign(Align::Start);
    t.add_css_class("settings-row-title");
    left.append(&t);
    if let Some(sub) = subtitle {
        let s = Label::new(Some(sub));
        s.set_halign(Align::Start);
        s.add_css_class("settings-row-sub");
        left.append(&s);
    }
    row.append(&left);
    row.append(control);
    row
}

pub fn make_info_row(label: &str, value: &str) -> GtkBox {
    let v = Label::new(Some(value));
    v.set_halign(Align::End);
    v.set_selectable(true);
    v.add_css_class("settings-value");
    make_row(label, None, &v)
}
