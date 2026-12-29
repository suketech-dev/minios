mod home_view;

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, CssProvider};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");

fn main() -> glib::ExitCode {
    let app = Application::builder()
        .application_id("dev.minios.home")
        .build();
    app.connect_activate(build_ui);
    app.run()
}

fn load_css() {
    let provider = CssProvider::new();
    let user_css = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join(".config/myos/style.css"));

    if let Some(path) = user_css.filter(|p| p.exists()) {
        provider.load_from_path(&path);
    } else {
        #[allow(deprecated)]
        provider.load_from_data(FALLBACK_CSS);
    }

    if let Some(display) = gtk4::gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn spawn_detached(cmd: &str, args: &[&str]) {
    let _ = Command::new(cmd)
        .args(args)
        .env("GSK_RENDERER", "cairo")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn handle_search(raw: &str) {
    let q = raw.trim();
    if q.is_empty() {
        return;
    }
    let lower = q.to_lowercase();
    match lower.as_str() {
        "terminal" | "term" | "foot" => spawn_detached("foot", &[]),
        "firefox" | "browser" | "web" => spawn_detached("firefox-esr", &[]),
        "files" | "file" | "pcmanfm" => spawn_detached("pcmanfm", &[]),
        "monitor" | "top" | "htop" => spawn_detached("foot", &["-a", "minios-monitor", "-e", "top"]),
        "control" | "settings" | "wifi" | "sound" => spawn_detached("myos-control", &[]),
        _ if q.starts_with("http://") || q.starts_with("https://") => {
            spawn_detached("firefox-esr", &[q]);
        }
        _ => {
            let encoded = q.replace(' ', "+");
            let url = format!("https://duckduckgo.com/?q={encoded}");
            spawn_detached("firefox-esr", &[&url]);
        }
    }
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
    window.set_exclusive_zone(0);

    let view = home_view::build();
    let search_clear = view.search.clone();
    view.search.connect_activate(move |entry| {
        let text = entry.text();
        handle_search(&text);
        search_clear.set_text("");
    });

    window.set_child(Some(&view.root));

    refresh_clock(&view.clock, &view.date);
    refresh_stats(&view.mem_value, &view.disk_value);
    refresh_wifi(&view.wifi_name, &view.wifi_pct);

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
    glib::timeout_add_local(Duration::from_secs(10), move || {
        refresh_wifi(&wn, &wp);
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
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    let mut total_kb = None;
    let mut avail_kb = None;
    for line in text.lines() {
        if line.starts_with("MemTotal:") {
            total_kb = line.split_whitespace().nth(1).and_then(|s| s.parse::<f64>().ok());
        } else if line.starts_with("MemAvailable:") {
            avail_kb = line.split_whitespace().nth(1).and_then(|s| s.parse::<f64>().ok());
        }
    }
    let total = total_kb?;
    let used = (total - avail_kb?).max(0.0);
    Some((used / 1_048_576.0, total / 1_048_576.0))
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

fn refresh_wifi(name: &gtk4::Label, pct: &gtk4::Label) {
    let out = Command::new("nmcli")
        .args(["-t", "-f", "ACTIVE,SSID,SIGNAL", "dev", "wifi"])
        .output();
    if let Ok(out) = out {
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            let mut cols = line.split(':');
            if cols.next() == Some("yes") {
                let ssid = cols.next().unwrap_or("Wi-Fi");
                let sig = cols.next().unwrap_or("--");
                name.set_text(ssid);
                pct.set_text(&format!("{sig}%"));
                return;
            }
        }
    }
    name.set_text("Wi-Fi");
    pct.set_text("Off");
}
