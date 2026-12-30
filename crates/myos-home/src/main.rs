mod home_view;

use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use myos_core::{memory, wifi, SystemRunner};
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerKey,
    Image, Label, Orientation,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");
const MAX_RESULTS: usize = 5;

#[derive(Clone)]
enum SearchAction {
    App(&'static str, &'static str, &'static [&'static str]),
    Control,
    WebSearch(String),
}

#[derive(Clone)]
struct SearchItem {
    label: String,
    icon_file: &'static str,
    fallback_icon: &'static str,
    action: SearchAction,
}

struct AppDef {
    name: &'static str,
    keywords: &'static [&'static str],
    icon_file: &'static str,
    fallback_icon: &'static str,
    action: fn() -> SearchAction,
}

const APPS: &[AppDef] = &[
    AppDef {
        name: "Terminal",
        keywords: &["terminal", "term", "foot", "shell", "bash", "cmd"],
        icon_file: "terminal.svg",
        fallback_icon: "utilities-terminal-symbolic",
        action: || SearchAction::App("1", "foot", &["foot"]),
    },
    AppDef {
        name: "Firefox",
        keywords: &["firefox", "browser", "web", "internet"],
        icon_file: "browser.svg",
        fallback_icon: "web-browser-symbolic",
        action: || SearchAction::App("2", "firefox-esr", &["firefox-esr"]),
    },
    AppDef {
        name: "Files",
        keywords: &["files", "file", "pcmanfm", "folder", "finder"],
        icon_file: "files.svg",
        fallback_icon: "system-file-manager-symbolic",
        action: || SearchAction::App("3", "pcmanfm", &["pcmanfm"]),
    },
    AppDef {
        name: "Monitor",
        keywords: &["monitor", "top", "htop", "cpu", "ram", "memory", "system"],
        icon_file: "monitor.svg",
        fallback_icon: "utilities-system-monitor-symbolic",
        action: || SearchAction::App("4", "minios-monitor", &["foot", "-a", "minios-monitor", "-T", "System Monitor", "-e", "top"]),
    },
    AppDef {
        name: "Control Center",
        keywords: &["control", "settings", "wifi", "bluetooth", "sound", "audio", "power"],
        icon_file: "minios.svg",
        fallback_icon: "preferences-system-symbolic",
        action: || SearchAction::Control,
    },
];

fn main() -> glib::ExitCode {
    let app = Application::builder()
        .application_id("dev.minios.home")
        .build();
    app.connect_activate(build_ui);
    app.run()
}


fn control_is_running() -> bool {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
                && std::fs::read_to_string(e.path().join("comm"))
                    .is_ok_and(|c| c.trim() == "myos-control")
        })
}

fn home_workspace_is_empty() -> bool {
    if control_is_running() {
        return false;
    }
    if std::env::var_os("SWAYSOCK").is_none() {
        return !std::process::Command::new("wlrctl")
            .args(["toplevel", "find", "state:unminimized"])
            .status()
            .is_ok_and(|s| s.success());
    }
    let Ok(out) = std::process::Command::new("swaymsg")
        .args(["-t", "get_workspaces"])
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    // Each workspace object contains "focused":true and "representation":null when empty
    for chunk in compact.split(r#"{"id":"#) {
        if chunk.contains(r#""focused":true"#) {
            return chunk.contains(r#""representation":null"#);
        }
    }
    false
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

fn load_icon(icon_file: &str, fallback: &str) -> Image {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let p = home.join(".config/myos/icons").join(icon_file);
        if p.exists() {
            let img = Image::from_file(p);
            img.set_pixel_size(32);
            return img;
        }
    }
    let img = Image::from_icon_name(fallback);
    img.set_pixel_size(32);
    img
}

fn spawn_detached(cmd: &str, args: &[&str]) {
    if let Ok(mut child) = Command::new(cmd)
        .args(args)
        .env("GSK_RENDERER", "cairo")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

fn match_rank(app: &AppDef, lower: &str) -> Option<u8> {
    let name = app.name.to_lowercase();
    if name.starts_with(lower) {
        return Some(0);
    }
    if name.split_whitespace().any(|w| w.starts_with(lower)) {
        return Some(1);
    }
    if name.contains(lower) {
        return Some(2);
    }
    if lower.chars().count() >= 2 && app.keywords.iter().any(|k| k.starts_with(lower) || k.contains(lower)) {
        return Some(3);
    }
    None
}

fn build_results(raw: &str) -> Vec<SearchItem> {
    let q = raw.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let lower = q.to_lowercase();
    let mut scored: Vec<(u8, &AppDef)> = APPS
        .iter()
        .filter_map(|app| match_rank(app, &lower).map(|r| (r, app)))
        .collect();
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(b.1.name)));

    let mut items: Vec<SearchItem> = scored
        .into_iter()
        .take(MAX_RESULTS - 1)
        .map(|(_, app)| SearchItem {
            label: app.name.to_string(),
            icon_file: app.icon_file,
            fallback_icon: app.fallback_icon,
            action: (app.action)(),
        })
        .collect();

    items.push(SearchItem {
        label: format!("Search the web for \"{q}\""),
        icon_file: "browser.svg",
        fallback_icon: "system-search-symbolic",
        action: SearchAction::WebSearch(q.to_string()),
    });

    items
}

fn run_action(action: &SearchAction) {
    match action {
        SearchAction::App(ws, app_id, cmd) => {
            if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
                let helper = home.join(".local/bin/minios-ws");
                if helper.exists() {
                    let mut args = vec![*ws, *app_id];
                    args.extend_from_slice(cmd);
                    spawn_detached(&helper.to_string_lossy(), &args);
                    return;
                }
            }
            if std::env::var_os("SWAYSOCK").is_some() { let _ = Command::new("swaymsg").args(["workspace", "number", ws]).status(); }
            spawn_detached(cmd[0], &cmd[1..]);
        }
        SearchAction::Control => spawn_detached("myos-control", &[]),
        SearchAction::WebSearch(q) => {
            let url = if q.starts_with("http://") || q.starts_with("https://") {
                q.clone()
            } else if !q.contains(' ') && q.contains('.') && !q.starts_with('.') && !q.ends_with('.') {
                format!("https://{q}")
            } else {
                format!("https://www.google.com/search?q={}", percent_encode(q))
            };
            if std::env::var_os("SWAYSOCK").is_some() { let _ = Command::new("swaymsg").args(["workspace", "number", "2"]).status(); }
            spawn_detached("firefox-esr", &[&url]);
        }
    }
}

fn update_selection(rows: &[Button], idx: usize) {
    for (i, btn) in rows.iter().enumerate() {
        if i == idx {
            btn.add_css_class("selected");
        } else {
            btn.remove_css_class("selected");
        }
    }
}

fn render_results(
    box_w: &GtkBox,
    items: &[SearchItem],
    selected: &Rc<Cell<usize>>,
    rows_ref: &Rc<RefCell<Vec<Button>>>,
    search_entry: &gtk4::SearchEntry,
) {
    while let Some(c) = box_w.first_child() {
        box_w.remove(&c);
    }
    rows_ref.borrow_mut().clear();

    if items.is_empty() {
        box_w.set_visible(false);
        selected.set(0);
        return;
    }

    selected.set(0);
    let mut new_rows = Vec::with_capacity(items.len());

    for (i, item) in items.iter().enumerate() {
        let btn = Button::new();
        btn.add_css_class("home-result-row");
        btn.set_can_focus(false);

        let row = GtkBox::new(Orientation::Horizontal, 12);
        row.set_valign(Align::Center);

        let icon = load_icon(item.icon_file, item.fallback_icon);
        let lbl = Label::new(Some(&item.label));
        lbl.add_css_class("home-result-label");
        lbl.set_xalign(0.0);
        lbl.set_hexpand(true);
        lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        row.append(&icon);
        row.append(&lbl);
        btn.set_child(Some(&row));

        let act = item.action.clone();
        let entry_c = search_entry.clone();
        let box_c = box_w.clone();
        btn.connect_clicked(move |_| {
            run_action(&act);
            entry_c.set_text("");
            box_c.set_visible(false);
        });

        if i == 0 {
            btn.add_css_class("selected");
        }
        box_w.append(&btn);
        new_rows.push(btn);
    }

    *rows_ref.borrow_mut() = new_rows;
    box_w.set_visible(true);
}

fn build_ui(app: &Application) {
    load_css();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("MiniOS Home")
        .build();
    window.add_css_class("home-window");

    window.init_layer_shell();
    window.set_layer(Layer::Bottom);
    window.set_keyboard_mode(KeyboardMode::OnDemand);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_exclusive_zone(-1);

    let view = home_view::build();
    let items_state: Rc<RefCell<Vec<SearchItem>>> = Rc::new(RefCell::new(Vec::new()));
    let rows_state: Rc<RefCell<Vec<Button>>> = Rc::new(RefCell::new(Vec::new()));
    let selected: Rc<Cell<usize>> = Rc::new(Cell::new(0));

    let rb = view.results_box.clone();
    let is_c = Rc::clone(&items_state);
    let rs_c = Rc::clone(&rows_state);
    let sel_c = Rc::clone(&selected);
    let se_c = view.search.clone();
    let root_pos = view.root.clone();
    view.search.connect_search_changed(move |entry| {
        if let Some(bounds) = entry.compute_bounds(&root_pos) {
            let top = (bounds.y() + bounds.height() + 8.0).round() as i32;
            let left = bounds.x().round() as i32;
            rb.set_margin_top(top);
            rb.set_margin_start(left);
        }
        let found = build_results(&entry.text());
        render_results(&rb, &found, &sel_c, &rs_c, &se_c);
        *is_c.borrow_mut() = found;
    });

    let is_exclusive = Rc::new(Cell::new(false));
    let win_act = window.clone();
    let excl_act = Rc::clone(&is_exclusive);
    let rb_act = view.results_box.clone();
    let is_act = Rc::clone(&items_state);
    let sel_act = Rc::clone(&selected);
    view.search.connect_activate(move |entry| {
        win_act.set_keyboard_mode(KeyboardMode::OnDemand);
        excl_act.set(false);
        let items = is_act.borrow();
        if let Some(item) = items.get(sel_act.get()).or_else(|| items.first()) {
            run_action(&item.action);
        }
        drop(items);
        entry.set_text("");
        rb_act.set_visible(false);
    });

    let key_ctrl = EventControllerKey::new();
    let is_k = Rc::clone(&items_state);
    let rs_k = Rc::clone(&rows_state);
    let sel_k = Rc::clone(&selected);
    let rb_k = view.results_box.clone();
    let se_k = view.search.clone();
    key_ctrl.connect_key_pressed(move |_, key, _, _| {
        let len = is_k.borrow().len();
        if len == 0 {
            return glib::Propagation::Proceed;
        }
        match key {
            gdk::Key::Down => {
                let next = (sel_k.get() + 1) % len;
                sel_k.set(next);
                update_selection(&rs_k.borrow(), next);
                glib::Propagation::Stop
            }
            gdk::Key::Up => {
                let prev = if sel_k.get() == 0 { len - 1 } else { sel_k.get() - 1 };
                sel_k.set(prev);
                update_selection(&rs_k.borrow(), prev);
                glib::Propagation::Stop
            }
            gdk::Key::Escape => {
                se_k.set_text("");
                rb_k.set_visible(false);
                is_k.borrow_mut().clear();
                rs_k.borrow_mut().clear();
                sel_k.set(0);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    });
    view.search.add_controller(key_ctrl);

    window.set_child(Some(&view.root));

    refresh_clock(&view.clock, &view.date);
    refresh_stats(&view.mem_value, &view.disk_value);
    let wifi_busy = Rc::new(Cell::new(false));
    refresh_wifi_async(&view.wifi_name, &view.wifi_pct, &wifi_busy);

    let clock = view.clock.clone();
    let date = view.date.clone();
    glib::timeout_add_local(Duration::from_secs(5), move || {
        refresh_clock(&clock, &date);
        glib::ControlFlow::Continue
    });

    let mem = view.mem_value.clone();
    let disk = view.disk_value.clone();
    glib::timeout_add_local(Duration::from_secs(5), move || {
        refresh_stats(&mem, &disk);
        glib::ControlFlow::Continue
    });

    let wn = view.wifi_name.clone();
    let wp = view.wifi_pct.clone();
    let wb = Rc::clone(&wifi_busy);
    glib::timeout_add_local(Duration::from_secs(15), move || {
        refresh_wifi_async(&wn, &wp, &wb);
        glib::ControlFlow::Continue
    });

    if let Ok(q) = std::env::var("MINIOS_PREVIEW_SEARCH") {
        let se_p = view.search.clone();
        glib::idle_add_local_once(move || {
            se_p.set_text(&q);
        });
    }

    let win_f = window.clone();
    let search_f = view.search.clone();
    let excl_f = Rc::clone(&is_exclusive);
    let focus_busy = Rc::new(Cell::new(false));
    glib::timeout_add_local(std::time::Duration::from_millis(750), move || {
        if focus_busy.replace(true) { return glib::ControlFlow::Continue; }
        let (wc, sc, ec, fb) = (win_f.clone(), search_f.clone(), Rc::clone(&excl_f), Rc::clone(&focus_busy));
        glib::spawn_future_local(async move {
            if let Ok(want) = gio::spawn_blocking(home_workspace_is_empty).await {
                if want && !ec.get() {
                    wc.set_keyboard_mode(KeyboardMode::Exclusive);
                    sc.grab_focus();
                    ec.set(true);
                } else if !want && ec.get() {
                    wc.set_keyboard_mode(KeyboardMode::OnDemand);
                    ec.set(false);
                }
            }
            fb.set(false);
        });
        glib::ControlFlow::Continue
    });

    window.present();
}

fn refresh_clock(clock: &gtk4::Label, date: &gtk4::Label) {
    if let Ok(now) = glib::DateTime::now_local() {
        if let Ok(t) = now.format("%H:%M") {
            clock.set_text(&t);
        }
        if let Ok(d) = now.format("%A, %e %B") {
            date.set_text(d.trim());
        }
    }
}

fn read_mem_gb() -> Option<(f64, f64)> {
    let m = memory::read_default().ok()?;
    Some((m.used_mb as f64 / 1024.0, m.total_mb as f64 / 1024.0))
}

fn read_disk_gb() -> Option<(u64, u64)> {
    let out = Command::new("df")
        .args(["-BG", "--output=used,size", "/"])
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&out.stdout).lines().nth(1)?.to_string();
    let mut parts = line.split_whitespace();
    let used = parts.next()?.trim_end_matches('G').parse::<u64>().ok()?;
    let total = parts.next()?.trim_end_matches('G').parse::<u64>().ok()?;
    Some((used, total))
}

fn refresh_stats(mem: &gtk4::Label, disk: &gtk4::Label) {
    if let Some((used, total)) = read_mem_gb() {
        mem.set_text(&format!("{used:.1} / {total:.1} GB"));
    }
    if let Some((used, total)) = read_disk_gb() {
        disk.set_text(&format!("{used} / {total} GB"));
    }
}

fn query_wifi_home() -> (String, String) {
    let runner = SystemRunner;
    if !wifi::is_enabled(&runner).unwrap_or(false) {
        return ("Wi-Fi".to_string(), "Off".to_string());
    }
    if let Some(net) = wifi::list_networks(&runner)
        .ok()
        .and_then(|nets| nets.into_iter().find(|n| n.active))
    {
        return (net.ssid, format!("{}%", net.signal));
    }
    ("Wi-Fi".to_string(), "Off".to_string())
}

fn refresh_wifi_async(name: &gtk4::Label, pct: &gtk4::Label, busy: &Rc<Cell<bool>>) {
    if busy.replace(true) { return; }
    let (n, p, flag) = (name.clone(), pct.clone(), Rc::clone(busy));
    glib::spawn_future_local(async move {
        if let Ok((ssid, sig)) = gio::spawn_blocking(query_wifi_home).await {
            n.set_text(&ssid);
            p.set_text(&sig);
        }
        flag.set(false);
    });
}

#[cfg(test)]
mod tests {
    use super::{build_results, match_rank, percent_encode, APPS};

    #[test]
    fn percent_encodes_spaces_and_specials() {
        assert_eq!(percent_encode("hello world"), "hello+world");
        assert_eq!(percent_encode("a&b=c/d"), "a%26b%3Dc%2Fd");
        assert_eq!(percent_encode("MiniOS-2.0_beta~1"), "MiniOS-2.0_beta~1");
    }

    #[test]
    fn ranks_prefix_before_word_contains_and_keyword() {
        let term = &APPS[0]; // Terminal, keyword: shell
        let ctrl = &APPS[4]; // Control Center, keyword: wifi
        assert_eq!(match_rank(term, "term"), Some(0));
        assert_eq!(match_rank(ctrl, "cent"), Some(1));
        assert_eq!(match_rank(term, "min"), Some(2));
        assert_eq!(match_rank(ctrl, "wifi"), Some(3));
        assert_eq!(match_rank(term, "x"), None);
    }

    #[test]
    fn build_results_handles_empty_and_appends_web_search() {
        assert!(build_results("   ").is_empty());
        let res = build_results("monitor");
        assert_eq!(res[0].label, "Monitor");
        assert_eq!(res.last().unwrap().label, r#"Search the web for "monitor""#);
    }
}
