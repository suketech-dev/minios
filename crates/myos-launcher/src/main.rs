use std::cell::{Cell, RefCell};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CenterBox, CssProvider, Image, Label,
    Orientation, Separator,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");

#[derive(Clone, Copy)]
enum DockAction {
    Workspace(u8),
    App {
        bin: &'static str,
        args: &'static [&'static str],
        app_id: &'static str,
        toggle: bool,
    },
}

struct DockItem {
    label: &'static str,
    tooltip: &'static str,
    icon_file: &'static str,
    icon: &'static str,
    match_key: &'static str,
    proc_name: Option<&'static str>,
    action: DockAction,
    separator_before: bool,
}

const DOCK_ITEMS: &[DockItem] = &[
    DockItem {
        label: "Home",
        tooltip: "MiniOS Home (⌘0)",
        icon_file: "home.svg",
        icon: "go-home-symbolic",
        match_key: "",
        proc_name: None,
        action: DockAction::Workspace(0),
        separator_before: false,
    },
    DockItem {
        label: "Terminal",
        tooltip: "Terminal (⌘1)",
        icon_file: "terminal.svg",
        icon: "utilities-terminal-symbolic",
        match_key: "foot",
        proc_name: Some("foot"),
        action: DockAction::App {
            bin: "foot",
            args: &[],
            app_id: "foot",
            toggle: false,
        },
        separator_before: false,
    },
    DockItem {
        label: "Firefox",
        tooltip: "Firefox (⌘2)",
        icon_file: "browser.svg",
        icon: "web-browser-symbolic",
        match_key: "firefox",
        proc_name: Some("firefox-esr"),
        action: DockAction::App {
            bin: "firefox-esr",
            args: &[],
            app_id: "firefox-esr",
            toggle: false,
        },
        separator_before: false,
    },
    DockItem {
        label: "Files",
        tooltip: "Files (⌘3)",
        icon_file: "files.svg",
        icon: "system-file-manager-symbolic",
        match_key: "pcmanfm",
        proc_name: Some("pcmanfm"),
        action: DockAction::App {
            bin: "pcmanfm",
            args: &[],
            app_id: "pcmanfm",
            toggle: false,
        },
        separator_before: false,
    },
    DockItem {
        label: "Monitor",
        tooltip: "System Monitor (top)",
        icon_file: "monitor.svg",
        icon: "utilities-system-monitor-symbolic",
        match_key: "minios-monitor",
        proc_name: None,
        action: DockAction::App {
            bin: "foot",
            args: &["-a", "minios-monitor", "-T", "System Monitor", "-e", "top"],
            app_id: "minios-monitor",
            toggle: false,
        },
        separator_before: false,
    },
];

fn load_icon(icon_file: &str, fallback: &str) -> Image {
    let custom = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join(".config/myos/icons").join(icon_file));
    let img = if let Some(path) = custom.filter(|p| p.exists()) {
        Image::from_file(&path)
    } else {
        Image::from_icon_name(fallback)
    };
    img.set_pixel_size(28);
    img
}

fn main() -> glib::ExitCode {
    let app = Application::builder()
        .application_id("dev.minios.launcher")
        .build();
    app.connect_activate(build_ui);
    app.run()
}

fn load_css() {
    let provider = CssProvider::new();
    let user_css = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join(".config/myos/style.css"));

    if let Some(ref path) = user_css {
        if path.exists() {
            provider.load_from_path(path);
        } else {
            #[allow(deprecated)]
            provider.load_from_data(FALLBACK_CSS);
        }
        // minios_css_watch: event-driven hot-reload via gio::FileMonitor
        let watch_path = path.clone();
        let watch_provider = provider.clone();
        let last_mtime = std::cell::Cell::new(
            std::fs::metadata(&watch_path).and_then(|m| m.modified()).ok(),
        );
        let gfile = gtk4::gio::File::for_path(&watch_path);
        if let Ok(monitor) = gfile.monitor_file(
            gtk4::gio::FileMonitorFlags::NONE,
            gtk4::gio::Cancellable::NONE,
        ) {
            monitor.connect_changed(move |_, _, _, _| {
                let cur = std::fs::metadata(&watch_path).and_then(|m| m.modified()).ok();
                if cur.is_some() && cur != last_mtime.get() {
                    last_mtime.set(cur);
                    watch_provider.load_from_path(&watch_path);
                }
            });
            thread_local! {
                static CSS_MONITOR: std::cell::RefCell<Option<gtk4::gio::FileMonitor>> =
                    const { std::cell::RefCell::new(None) };
            }
            CSS_MONITOR.with(|slot| *slot.borrow_mut() = Some(monitor));
        }
    } else {
        #[allow(deprecated)]
        provider.load_from_data(FALLBACK_CSS);
    }

    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn running_comms() -> Vec<String> {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok())
        .filter_map(|s| {
            let (head, tail) = s.rsplit_once(") ")?;
            if tail.starts_with('Z') {
                return None;
            }
            Some(head.split_once('(')?.1.to_string())
        })
        .collect()
}

fn is_sway() -> bool {
    std::env::var_os("SWAYSOCK").is_some()
}

fn wlr_open_app_ids() -> Vec<String> {
    let Ok(out) = Command::new("wlrctl").args(["toplevel", "list"]).output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.split_once(':').map(|(id, _)| id.trim().to_lowercase()))
        .filter(|id| !id.is_empty())
        .collect()
}

fn wlr_focused_app_id(open_ids: &[String]) -> String {
    let mut seen = Vec::new();
    for id in open_ids {
        if seen.iter().any(|s| s == id) {
            continue;
        }
        seen.push(id.clone());
        let ok = Command::new("wlrctl")
            .args(["toplevel", "find", &format!("app_id:{id}"), "state:focused"])
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            return id.clone();
        }
    }
    String::new()
}

fn sway_tree_compact() -> String {
    Command::new("swaymsg")
        .args(["-r", "-t", "get_tree"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().collect())
        .unwrap_or_default()
}

fn find_enclosing_object(bytes: &[u8], pos: usize) -> Option<&[u8]> {
    let mut depth = 0i32;
    let mut in_str = false;
    let mut start = None;
    for i in (0..pos).rev() {
        let b = bytes[i];
        if b == b'"' {
            let mut bs = 0;
            let mut j = i;
            while j > 0 && bytes[j - 1] == b'\\' {
                bs += 1;
                j -= 1;
            }
            if bs % 2 == 0 {
                in_str = !in_str;
            }
            continue;
        }
        if in_str {
            continue;
        }
        if b == b'}' {
            depth += 1;
        } else if b == b'{' {
            if depth == 0 {
                start = Some(i);
                break;
            }
            depth -= 1;
        }
    }
    let s = start?;
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for (i, &b) in bytes.iter().enumerate().skip(s) {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&bytes[s..=i]);
                }
            }
            _ => {}
        }
    }
    None
}

fn sway_cmd_succeeded(stdout: &str) -> bool {
    let compact: String = stdout.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains(r#""success":true"#)
}

fn focused_app_from_tree(json: &str) -> String {
    let bytes = json.as_bytes();
    for (idx, _) in json.match_indices("\"focused\":true") {
        let Some(obj_bytes) = find_enclosing_object(bytes, idx) else {
            continue;
        };
        let Ok(obj) = std::str::from_utf8(obj_bytes) else {
            continue;
        };
        if let Some(val) = obj
            .split_once("\"app_id\":\"")
            .and_then(|(_, t)| t.split('"').next())
            .filter(|v| !v.is_empty())
        {
            return val.to_lowercase();
        }
        if let Some(val) = obj
            .split_once("\"class\":\"")
            .and_then(|(_, t)| t.split('"').next())
            .filter(|v| !v.is_empty())
        {
            return val.to_lowercase();
        }
    }
    String::new()
}

fn launch_action(action: DockAction) {
    match action {
        DockAction::Workspace(num) => {
            if is_sway() {
                let _ = Command::new("swaymsg")
                    .args(["workspace", "number", &num.to_string()])
                    .status();
            } else {
                let _ = Command::new("wlrctl").args(["toplevel", "minimize"]).status();
            }
        }
        DockAction::App {
            bin,
            args,
            app_id,
            toggle,
        } => {
            if toggle {
                let closed = Command::new("pkill")
                    .args(["-x", bin])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if closed {
                    return;
                }
            }
            let sway_ok = |crit: &str| {
                Command::new("swaymsg")
                    .arg(crit)
                    .output()
                    .is_ok_and(|o| o.status.success() && sway_cmd_succeeded(&String::from_utf8_lossy(&o.stdout)))
            };
            if !toggle {
                if is_sway() {
                    let focus_exact = format!("[app_id=\"^(?i){app_id}$\"] focus");
                    let focus_app = format!("[app_id=\"(?i){app_id}\"] focus");
                    let focus_cls = format!("[class=\"(?i){app_id}\"] focus");
                    let restore_exact = format!("[app_id=\"^(?i){app_id}$\"] scratchpad show, floating disable");
                    let restore_app = format!("[app_id=\"(?i){app_id}\"] scratchpad show, floating disable");
                    let restore_cls = format!("[class=\"(?i){app_id}\"] scratchpad show, floating disable");
                    if sway_ok(&focus_exact)
                        || sway_ok(&focus_app)
                        || sway_ok(&focus_cls)
                        || sway_ok(&restore_exact)
                        || sway_ok(&restore_app)
                        || sway_ok(&restore_cls)
                    {
                        return;
                    }
                } else {
                    let app_spec = format!("app_id:{app_id}");
                    let is_focused = Command::new("wlrctl")
                        .args(["toplevel", "find", &app_spec, "state:focused"])
                        .status()
                        .is_ok_and(|s| s.success());
                    if is_focused {
                        let _ = Command::new("wlrctl")
                            .args(["toplevel", "minimize", &app_spec])
                            .status();
                        return;
                    }
                    let focused = Command::new("wlrctl")
                        .args(["toplevel", "focus", &app_spec])
                        .status()
                        .is_ok_and(|s| s.success());
                    if focused {
                        return;
                    }
                }
            }
            let mut cmd = Command::new(bin);
            cmd.args(args);
            if bin.starts_with("myos-") {
                cmd.env("GSK_RENDERER", "cairo");
            }
            if let Ok(mut child) = cmd.spawn() {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
        }
    }
}

fn build_ui(app: &Application) {
    if !app.windows().is_empty() {
        for win in app.windows() {
            win.close();
        }
        return;
    }
    load_css();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("MiniOS Dock")
        .build();
    window.add_css_class("dock-window");

    window.init_layer_shell();
    window.set_layer(Layer::Top);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_margin(Edge::Bottom, 0);
    window.auto_exclusive_zone_enable();
    window.set_keyboard_mode(KeyboardMode::None);

    let taskbar = CenterBox::new();
    taskbar.add_css_class("dock-pill");
    taskbar.set_hexpand(true);

    let dock = GtkBox::new(Orientation::Horizontal, 4);
    dock.set_halign(Align::Center);
    dock.set_valign(Align::Center);
    taskbar.set_center_widget(Some(&dock));

    let show_desktop = Button::new();
    show_desktop.add_css_class("win-show-desktop");
    show_desktop.set_tooltip_text(Some("Show Desktop"));
    show_desktop.set_valign(Align::Fill);
    let home_action = DOCK_ITEMS[0].action;
    show_desktop.connect_clicked(move |_| launch_action(home_action));
    taskbar.set_end_widget(Some(&show_desktop));

    let mut items_ui = Vec::new();
    for item in DOCK_ITEMS {
        if item.separator_before {
            let sep = Separator::new(Orientation::Vertical);
            sep.add_css_class("dock-sep");
            dock.append(&sep);
        }

        let cell = GtkBox::new(Orientation::Vertical, 3);
        cell.set_halign(Align::Center);
        cell.set_valign(Align::Center);

        let row = GtkBox::new(Orientation::Horizontal, 6);
        row.set_halign(Align::Center);
        row.set_valign(Align::Center);

        let img = load_icon(item.icon_file, item.icon);
        row.append(&img);

        let text = Label::new(Some(item.label));
        text.add_css_class("dock-label");
        text.set_visible(false);
        row.append(&text);

        let indicator = GtkBox::new(Orientation::Horizontal, 0);
        indicator.set_halign(Align::Center);
        indicator.add_css_class("dock-indicator");

        cell.append(&row);
        cell.append(&indicator);

        let btn = Button::new();
        btn.set_child(Some(&cell));
        btn.set_tooltip_text(Some(item.tooltip));
        btn.add_css_class("dock-btn");

        let action = item.action;
        btn.connect_clicked(move |_| launch_action(action));

        items_ui.push((item.proc_name, item.match_key, indicator, text, btn.clone()));
        dock.append(&btn);
    }

    let items_rc = Rc::new(items_ui);
    let busy = Rc::new(Cell::new(false));
    let update = Rc::new(move || {
        if busy.replace(true) { return glib::ControlFlow::Continue; }
        let items_c = Rc::clone(&items_rc);
        let busy_c = Rc::clone(&busy);
        let sway_mode = is_sway();
        glib::spawn_future_local(async move {
            let snap = gio::spawn_blocking(move || {
                let (focus, tl, ids) = if sway_mode {
                    let tree = sway_tree_compact();
                    (focused_app_from_tree(&tree), tree.to_lowercase(), Vec::new())
                } else {
                    let ids = wlr_open_app_ids();
                    let f = wlr_focused_app_id(&ids);
                    (f, String::new(), ids)
                };
                (focus, tl, ids, running_comms())
            }).await;
            if let Ok((focus, tl, open_ids, up)) = snap {
                for (proc_name, key, indicator, text, btn) in items_c.iter() {
                    let active = if key.is_empty() { focus.is_empty() } else { !focus.is_empty() && focus.contains(key) };
                    let running = proc_name.is_some_and(|p| up.iter().any(|c| c.as_str() == p))
                        || (!key.is_empty() && (tl.contains(&format!("\"app_id\":\"{key}\"")) || open_ids.iter().any(|id| id.contains(key))));
                    text.set_visible(false);
                    if active { btn.add_css_class("active"); } else { btn.remove_css_class("active"); }
                    if running && !active { indicator.add_css_class("running"); } else { indicator.remove_css_class("running"); }
                }
            }
            busy_c.set(false);
        });
        glib::ControlFlow::Continue
    });

    let _ = update();
    let u_timer = Rc::clone(&update);
    glib::timeout_add_local(std::time::Duration::from_millis(if is_sway() { 5000 } else { 800 }), move || u_timer());

    let sub_cell: Rc<RefCell<Option<gio::Subprocess>>> = Rc::new(RefCell::new(None));
    let sub_kill = Rc::clone(&sub_cell);
    window.connect_destroy(move |_| {
        if let Some(sub) = sub_kill.borrow_mut().take() {
            sub.force_exit();
        }
    });

    if is_sway() {
    glib::spawn_future_local(async move {
        let args = ["swaymsg", "-r", "-m", "-t", "subscribe", r#"["window","workspace"]"#]
            .map(OsStr::new);
        let Ok(sub) = gio::Subprocess::newv(&args, gio::SubprocessFlags::STDOUT_PIPE) else {
            return;
        };
        *sub_cell.borrow_mut() = Some(sub.clone());
        let Some(out) = sub.stdout_pipe() else {
            return;
        };
        let input = gio::DataInputStream::new(&out);
        while let Ok(Some(_)) = input.read_line_utf8_future(glib::Priority::DEFAULT).await {
            let _ = update();
        }
    });
    }

    window.set_child(Some(&taskbar));
    window.present();
}

#[cfg(test)]
mod tests {
    use crate::sway_cmd_succeeded;
    use super::focused_app_from_tree;

    #[test]
    fn finds_app_id_even_when_far_from_focused() {
        let pad = "x".repeat(400);
        let tree = format!(
            r#"{{"nodes":[{{"app_id":"pcmanfm","focused":false}},{{"focused":true,"name":"{pad}","app_id":"minios-monitor"}}]}}"#
        );
        assert_eq!(focused_app_from_tree(&tree), "minios-monitor");
    }

    #[test]
    fn returns_empty_on_empty_workspace() {
        let tree = r#"{"nodes":[{"type":"workspace","name":"0","focused":true,"nodes":[]}]}"#;
        assert_eq!(focused_app_from_tree(tree), "");
    }

    #[test]
    fn parses_pretty_sway_success() {
        assert!(sway_cmd_succeeded("[\n  {\n    \"success\": true\n  }\n]"));
        assert!(sway_cmd_succeeded(r#"[{"success":true}]"#));
        assert!(!sway_cmd_succeeded(r#"[{"success": false}]"#));
        assert!(!sway_cmd_succeeded(""));
    }
}
