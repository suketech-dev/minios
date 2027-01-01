use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib, PolicyType, ScrolledWindow};
use vte4::prelude::*;

use crate::theme::apply_terminal_style;

pub struct TermTab {
    pub id: String,
    pub term: vte4::Terminal,
    pub scroller: ScrolledWindow,
    pub btn: gtk4::Button,
}

pub fn format_tab_title(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return fallback.to_string();
    }
    let mut out = String::new();
    for (i, ch) in trimmed.chars().enumerate() {
        if i >= 22 {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

pub fn create_tab(
    id: String,
    initial_title: &str,
    exec_argv: Option<&[String]>,
    on_exit: Rc<dyn Fn(&str)>,
) -> TermTab {
    let term = vte4::Terminal::new();
    term.set_hexpand(true);
    term.set_vexpand(true);
    apply_terminal_style(&term);

    let scroller = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .hexpand(true)
        .vexpand(true)
        .child(&term)
        .build();

    let btn = gtk4::Button::with_label(initial_title);
    btn.add_css_class("term-tab-btn");

    let btn_title = btn.clone();
    let fallback = initial_title.to_string();
    term.connect_window_title_changed(move |t| {
        let title = t.window_title().map(|s| s.to_string()).unwrap_or_default();
        btn_title.set_label(&format_tab_title(&title, &fallback));
    });

    let id_exit = id.clone();
    term.connect_child_exited(move |_, _| {
        on_exit(&id_exit);
    });

    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
    let owned: Vec<String> = match exec_argv {
        Some(cmd) if !cmd.is_empty() => cmd.to_vec(),
        _ => vec![shell],
    };
    let argv_refs: Vec<&str> = owned.iter().map(String::as_str).collect();
    let fallback_home = std::env::var("HOME").ok();
    let env_vars: [&str; 0] = [];

    let term_err = term.clone();
    let cmd_label = owned.first().cloned().unwrap_or_default();
    term.spawn_async(
        vte4::PtyFlags::DEFAULT,
        fallback_home.as_deref(),
        &argv_refs,
        &env_vars,
        glib::SpawnFlags::SEARCH_PATH,
        || {},
        -1,
        gio::Cancellable::NONE,
        move |res| {
            if let Err(err) = res {
                let msg = format!("\r\n[myos-term] Failed to launch '{cmd_label}': {err}\r\n");
                term_err.feed(msg.as_bytes());
            }
        },
    );

    TermTab { id, term, scroller, btn }
}

#[cfg(test)]
mod tests {
    use super::format_tab_title;

    #[test]
    fn formats_empty_and_long_titles() {
        assert_eq!(format_tab_title("   ", "Shell 1"), "Shell 1");
        assert_eq!(format_tab_title("popsuke@minios:~/myos", "Shell 1"), "popsuke@minios:~/myos");
        assert_eq!(format_tab_title("a".repeat(30).as_str(), "Shell 1").chars().count(), 23);
    }
}
