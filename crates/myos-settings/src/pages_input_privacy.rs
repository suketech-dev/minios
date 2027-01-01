use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use myos_core::{proc, vault};

use gtk4::glib::Propagation;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Orientation, PasswordEntry, Scale, Switch};

use crate::style::{make_card, make_info_row, make_page_title, make_row, make_section_title};

fn home_join(rel: &str) -> PathBuf { proc::home_dir().join(rel) }

pub fn get_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].trim().to_string())
}

pub fn set_xml_tag(xml: &str, tag: &str, val: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    let mut out = String::with_capacity(xml.len() + val.len());
    out.push_str(&xml[..start]);
    out.push_str(val);
    out.push_str(&xml[end..]);
    Some(out)
}

pub fn get_kv_bool(raw: &str, key: &str, default: bool) -> bool {
    let prefix = format!("{key}=");
    raw.lines()
        .find_map(|l| l.trim().strip_prefix(&prefix))
        .map(|v| v.trim() == "1" || v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(default)
}

pub fn set_kv_bool(raw: &str, key: &str, enabled: bool) -> String {
    let prefix = format!("{key}=");
    let line_val = format!("{key}={}", if enabled { "1" } else { "0" });
    let mut found = false;
    let mut lines: Vec<String> = raw
        .lines()
        .map(|l| {
            if l.trim().starts_with(&prefix) {
                found = true;
                line_val.clone()
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        lines.push(line_val);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

pub fn mask_api_key(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return "Not configured".into();
    }
    if t.len() >= 8 {
        let tail = &t[t.len() - 4..];
        format!("Configured (••••{tail})")
    } else {
        "Configured".into()
    }
}

fn update_labwc_tag(tag: &str, val: &str) {
    let p = home_join(".config/labwc/rc.xml");
    if let Ok(xml) = fs::read_to_string(&p)
        && let Some(updated) = set_xml_tag(&xml, tag, val)
        && fs::write(&p, updated).is_ok()
    {
        proc::spawn_detached("labwc", &["--reconfigure"], None);
    }
}

fn update_privacy_key(key: &str, enabled: bool) {
    { let p = home_join(".config/myos/privacy.conf");
        let cur = fs::read_to_string(&p).unwrap_or_default();
        let next = set_kv_bool(&cur, key, enabled);
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(p, next);
    }
}

pub fn build_input_page() -> GtkBox {
    let page = GtkBox::new(Orientation::Vertical, 0);
    page.append(&make_page_title("Input & Touchpad"));

    let xml = fs::read_to_string(home_join(".config/labwc/rc.xml")).ok()
        .unwrap_or_default();

    page.append(&make_section_title("Touchpad (labwc)"));
    let tp_card = make_card();
    for (tag, title, sub, def) in [
        ("naturalScroll", "Natural Scrolling", "Move content in finger direction", true),
        ("tap", "Tap to Click", "Single tap acts as left click", true),
        ("disableWhileTyping", "Disable While Typing", "Prevent palm touches while typing", true),
    ] {
        let sw = Switch::new();
        let init = get_xml_tag(&xml, tag).map(|v| v == "yes").unwrap_or(def);
        sw.set_active(init);
        sw.set_valign(Align::Center);
        sw.connect_state_set(move |_, active| {
            update_labwc_tag(tag, if active { "yes" } else { "no" });
            Propagation::Proceed
        });
        tp_card.append(&make_row(title, Some(sub), &sw));
    }

    let speed = get_xml_tag(&xml, "pointerSpeed")
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(0.15)
        .clamp(-0.5, 0.8);
    let sp_wrap = GtkBox::new(Orientation::Horizontal, 10);
    sp_wrap.set_valign(Align::Center);
    let sp_lbl = Label::new(Some(&format!("{speed:+.2}")));
    sp_lbl.add_css_class("settings-value");
    sp_lbl.set_width_chars(5);
    let sp_scale = Scale::with_range(Orientation::Horizontal, -0.5, 0.8, 0.05);
    sp_scale.set_draw_value(false);
    sp_scale.set_width_request(170);
    sp_scale.set_value(speed);
    let sp_lbl_c = sp_lbl.clone();
    sp_scale.connect_value_changed(move |s| {
        let v = (s.value() * 20.0).round() / 20.0;
        sp_lbl_c.set_text(&format!("{v:+.2}"));
        update_labwc_tag("pointerSpeed", &format!("{v:.2}"));
    });
    sp_wrap.append(&sp_scale);
    sp_wrap.append(&sp_lbl);
    tp_card.append(&make_row("Pointer Speed", Some("Applied immediately via labwc"), &sp_wrap));
    page.append(&tp_card);

    page.append(&make_section_title("Keyboard"));
    let kb_card = make_card();
    kb_card.append(&make_info_row("Input Layouts", "English (US) / Thai (Super+Space)"));
    page.append(&kb_card);
    page
}

pub fn build_privacy_page() -> GtkBox {
    let page = GtkBox::new(Orientation::Vertical, 0);
    page.append(&make_page_title("Privacy & AI"));

    let conf = fs::read_to_string(home_join(".config/myos/privacy.conf")).ok()
        .unwrap_or_default();

    page.append(&make_section_title("Security & Vault"));
    let sec_card = make_card();
    for (key, title, sub) in [
        ("vault_autolock", "Vault Auto-Lock", "Lock ~/Vault automatically on screen lock"),
        ("clipboard_autoclear", "Clipboard Auto-Clear", "Clear clipboard history after idle"),
    ] {
        let sw = Switch::new();
        sw.set_active(get_kv_bool(&conf, key, true));
        sw.set_valign(Align::Center);
        sw.connect_state_set(move |_, active| {
            update_privacy_key(key, active);
            Propagation::Proceed
        });
        sec_card.append(&make_row(title, Some(sub), &sw));
    }

    let vault_st = vault::status();
    let v_btns = GtkBox::new(Orientation::Horizontal, 6);
    let open_btn = Button::with_label("Unlock");
    open_btn.add_css_class("settings-pill-btn");
    open_btn.connect_clicked(|_| vault::open_in_terminal());
    let lock_btn = Button::with_label("Lock");
    lock_btn.add_css_class("settings-pill-btn");
    v_btns.append(&open_btn);
    v_btns.append(&lock_btn);
    let v_row = make_row("Encrypted Vault", Some(&vault_st), &v_btns);
    let v_sub = v_row
        .first_child()
        .and_then(|w| w.downcast::<GtkBox>().ok())
        .and_then(|b| b.last_child())
        .and_then(|w| w.downcast::<Label>().ok());
    let apply_vault_ui = |st: &str, sub: &Option<Label>, open: &Button, lock: &Button| {
        if let Some(lbl) = sub {
            lbl.set_text(st);
        }
        open.set_sensitive(st != "UNLOCKED");
        lock.set_sensitive(st == "UNLOCKED");
    };
    apply_vault_ui(&vault_st, &v_sub, &open_btn, &lock_btn);
    {
        let (sub_c, open_c, lock_c) = (v_sub.clone(), open_btn.clone(), lock_btn.clone());
        lock_btn.connect_clicked(move |_| {
            vault::lock();
            let st = vault::status();
            if let Some(lbl) = &sub_c {
                lbl.set_text(&st);
            }
            open_c.set_sensitive(st != "UNLOCKED");
            lock_c.set_sensitive(st == "UNLOCKED");
        });
    }
    {
        let (sub_c, open_c, lock_c) = (v_sub, open_btn, lock_btn);
        gtk4::glib::timeout_add_seconds_local(2, move || {
            if open_c.root().is_none() {
                return gtk4::glib::ControlFlow::Break;
            }
            let st = vault::status();
            if let Some(lbl) = &sub_c {
                lbl.set_text(&st);
            }
            open_c.set_sensitive(st != "UNLOCKED");
            lock_c.set_sensitive(st == "UNLOCKED");
            gtk4::glib::ControlFlow::Continue
        });
    }
    sec_card.append(&v_row);
    page.append(&sec_card);

    page.append(&make_section_title("Minos AI (Gemini)"));
    let ai_card = make_card();
    let masked = fs::read_to_string(home_join(".config/myos/ai.key")).ok()
        .map(|s| mask_api_key(&s))
        .unwrap_or_else(|| "Not configured".into());
    let status_lbl = Label::new(Some(&masked));
    status_lbl.add_css_class("settings-value");
    ai_card.append(&make_row("API Key Status", Some("Stored locally with mode 0600"), &status_lbl));

    let key_box = GtkBox::new(Orientation::Horizontal, 6);
    let entry = PasswordEntry::new();
    entry.set_placeholder_text(Some("New Gemini API key..."));
    entry.set_width_request(180);
    let save_btn = Button::with_label("Save");
    save_btn.add_css_class("settings-pill-btn");
    let entry_c = entry.clone();
    let status_c = status_lbl.clone();
    save_btn.connect_clicked(move |_| {
        let raw = entry_c.text().trim().to_string();
        if raw.is_empty() {
            return;
        }
        { let p = home_join(".config/myos/ai.key");
            if let Some(parent) = p.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if fs::write(&p, format!("{raw}\n")).is_ok() {
                let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o600));
                status_c.set_text(&mask_api_key(&raw));
                entry_c.set_text("");
            }
        }
    });
    key_box.append(&entry);
    key_box.append(&save_btn);
    ai_card.append(&make_row("Update API Key", Some("Never echoed or logged"), &key_box));
    ai_card.append(&make_info_row("Context Policy", "RAM-only history • Explicit @clip/@sys"));
    page.append(&ai_card);
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_labwc_xml_tag_safely() {
        let xml = "<device><tap>yes</tap><pointerSpeed>0.15</pointerSpeed></device>";
        assert_eq!(get_xml_tag(xml, "tap").as_deref(), Some("yes"));
        let next = set_xml_tag(xml, "tap", "no").unwrap_or_default();
        assert_eq!(get_xml_tag(&next, "tap").as_deref(), Some("no"));
        assert_eq!(get_xml_tag(&next, "pointerSpeed").as_deref(), Some("0.15"));
    }

    #[test]
    fn updates_privacy_kv_and_masks_key() {
        let conf = "vault_autolock=1\nclipboard_autoclear=1\n";
        assert!(get_kv_bool(conf, "vault_autolock", false));
        let next = set_kv_bool(conf, "vault_autolock", false);
        assert!(!get_kv_bool(&next, "vault_autolock", true));
        assert_eq!(mask_api_key("AIzaSyTestKey1234"), "Configured (••••1234)");
        assert_eq!(mask_api_key(""), "Not configured");
    }
}
