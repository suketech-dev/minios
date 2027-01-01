use std::cell::RefCell;
use std::process::Command;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib, Box as GtkBox, Button, Entry, Label, Orientation, Revealer};
use vte4::prelude::*;

pub struct AiBar {
    pub revealer: Revealer,
    pub entry: Entry,
}

pub fn is_dangerous_cmd(cmd: &str) -> bool {
    let low = cmd.to_lowercase();
    const PATTERNS: [&str; 10] = [
        "rm -rf", "mkfs", "dd if=", "wipefs", "> /dev/",
        "shutdown", "reboot", "poweroff", ":(){", "chmod -r 777 /",
    ];
    PATTERNS.iter().any(|p| low.contains(p))
}

pub fn sanitize_ai_cmd(raw: &str) -> String {
    raw.lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("```"))
        .unwrap_or("")
        .trim_matches('`')
        .to_string()
}

pub fn build_ai_bar(get_term: Rc<dyn Fn() -> Option<vte4::Terminal>>) -> AiBar {
    let entry = Entry::new();
    entry.set_hexpand(true);
    entry.set_placeholder_text(Some("Ask Minos AI for a bash command (Enter)…"));

    let preview = Label::new(None);
    preview.set_halign(gtk4::Align::Start);
    preview.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    preview.set_hexpand(true);
    preview.add_css_class("term-ai-preview");

    let insert_btn = Button::with_label("Insert");
    insert_btn.add_css_class("term-ai-act");
    let run_btn = Button::with_label("Run");
    run_btn.add_css_class("term-ai-act");

    let preview_row = GtkBox::new(Orientation::Horizontal, 6);
    preview_row.append(&preview);
    preview_row.append(&insert_btn);
    preview_row.append(&run_btn);
    preview_row.set_visible(false);

    let root = GtkBox::new(Orientation::Vertical, 6);
    root.add_css_class("term-ai-bar");
    root.append(&entry);
    root.append(&preview_row);

    let revealer = Revealer::builder().child(&root).reveal_child(false).build();
    let current_cmd: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));

    let cmd_ask = Rc::clone(&current_cmd);
    let prev_ask = preview.clone();
    let row_ask = preview_row.clone();
    let run_ask = run_btn.clone();
    entry.connect_activate(move |e| {
        let prompt = e.text().trim().to_string();
        if prompt.is_empty() { return; }
        prev_ask.remove_css_class("term-ai-warn");
        prev_ask.set_text("Thinking…");
        row_ask.set_visible(true);
        run_ask.set_sensitive(false);

        let cmd_done = Rc::clone(&cmd_ask);
        let prev_done = prev_ask.clone();
        let run_done = run_ask.clone();
        glib::spawn_future_local(async move {
            let res = gio::spawn_blocking(move || {
                Command::new("minios-ai").args(["--cmd", &prompt]).output()
            }).await;
            let text = match res {
                Ok(Ok(out)) if out.status.success() => sanitize_ai_cmd(&String::from_utf8_lossy(&out.stdout)),
                Ok(Ok(out)) => format!("Error: {}", String::from_utf8_lossy(&out.stderr).trim()),
                _ => "Error: failed to run minios-ai".to_string(),
            };
            if text.is_empty() || text.starts_with("Error:") {
                prev_done.add_css_class("term-ai-warn");
                prev_done.set_text(if text.is_empty() { "No command returned" } else { &text });
                *cmd_done.borrow_mut() = String::new();
                run_done.set_sensitive(false);
            } else if is_dangerous_cmd(&text) {
                prev_done.add_css_class("term-ai-warn");
                prev_done.set_text(&format!("⚠ Review before running: {text}"));
                *cmd_done.borrow_mut() = text;
                run_done.set_sensitive(false);
            } else {
                prev_done.remove_css_class("term-ai-warn");
                prev_done.set_text(&text);
                *cmd_done.borrow_mut() = text;
                run_done.set_sensitive(true);
            }
        });
    });

    let cmd_ins = Rc::clone(&current_cmd);
    let get_ins = Rc::clone(&get_term);
    let rev_ins = revealer.clone();
    insert_btn.connect_clicked(move |_| {
        let cmd = cmd_ins.borrow().clone();
        if !cmd.is_empty() && let Some(t) = get_ins() {
            t.feed_child(cmd.as_bytes());
            rev_ins.set_reveal_child(false);
            t.grab_focus();
        }
    });

    let cmd_run = Rc::clone(&current_cmd);
    let get_run = Rc::clone(&get_term);
    let rev_run = revealer.clone();
    run_btn.connect_clicked(move |_| {
        let cmd = cmd_run.borrow().clone();
        if !cmd.is_empty() && let Some(t) = get_run() {
            t.feed_child(format!("{cmd}\n").as_bytes());
            rev_run.set_reveal_child(false);
            t.grab_focus();
        }
    });

    AiBar { revealer, entry }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_dangerous_commands() {
        assert!(is_dangerous_cmd("sudo rm -rf /tmp/foo"));
        assert!(is_dangerous_cmd("dd if=/dev/zero of=/dev/sda"));
        assert!(!is_dangerous_cmd("ls -la ~/myos"));
    }

    #[test]
    fn sanitizes_fenced_ai_output() {
        assert_eq!(sanitize_ai_cmd("```bash\ndf -h\n```"), "df -h");
        assert_eq!(sanitize_ai_cmd("`uname -r`"), "uname -r");
    }
}
