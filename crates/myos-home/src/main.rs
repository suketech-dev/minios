mod ai_ctx;
mod brain;
mod calc;
mod convert;
mod fuzzy;
mod cards;
mod home_view;
mod macros;

use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::{Command};
use std::rc::Rc;
use std::time::Duration;

use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, EventControllerKey,
    Image, Label, Orientation,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");
const MAX_RESULTS: usize = 6;
type ToggleSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

#[derive(Clone)]
enum SearchAction {
    App(&'static str, &'static str, &'static [&'static str]),
    Command(&'static [&'static str]),
    CopyText(String),
    Brain(brain::BrainAction),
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
        keywords: &["terminal", "term", "myos-term", "foot", "shell", "bash", "cmd", "เทอร์มินัล"],
        icon_file: "terminal.svg",
        fallback_icon: "utilities-terminal-symbolic",
        action: || SearchAction::App("1", "dev.minos.Term", &["myos-term"]),
    },
    AppDef {
        name: "Firefox",
        keywords: &["firefox", "browser", "web", "internet", "เว็บ", "เบราว์เซอร์"],
        icon_file: "browser.svg",
        fallback_icon: "web-browser-symbolic",
        action: || SearchAction::App("2", "firefox-esr", &["firefox-esr"]),
    },
    AppDef {
        name: "Files",
        keywords: &["files", "file", "pcmanfm", "folder", "finder", "ไฟล์", "โฟลเดอร์"],
        icon_file: "files.svg",
        fallback_icon: "system-file-manager-symbolic",
        action: || SearchAction::App("3", "pcmanfm", &["pcmanfm"]),
    },
    AppDef {
        name: "System Settings",
        keywords: &["settings", "system", "preferences", "config", "display", "sound", "wifi", "bluetooth", "touchpad", "ตั้งค่า"],
        icon_file: "",
        fallback_icon: "emblem-system-symbolic",
        action: || SearchAction::Command(&["myos-settings"]),
    },
    AppDef {
        name: "Open Vault",
        keywords: &["vault", "unlock", "encrypted", "secret", "privacy", "ตู้เซฟ"],
        icon_file: "",
        fallback_icon: "changes-prevent-symbolic",
        action: || SearchAction::Command(&["myos-term", "-e", "minios-vault", "open"]),
    },
    AppDef {
        name: "Lock Vault",
        keywords: &["vault", "lock", "close"],
        icon_file: "",
        fallback_icon: "lock-symbolic",
        action: || SearchAction::Command(&["minios-vault", "lock"]),
    },
    AppDef {
        name: "Lock Screen",
        keywords: &["lock", "gtklock", "sleep", "ล็อกจอ"],
        icon_file: "",
        fallback_icon: "lock-symbolic",
        action: || SearchAction::Command(&["minios-lock"]),
    },
];

fn main() -> glib::ExitCode {
    brain::start_clipboard_watcher();
    let app = Application::builder()
        .application_id("dev.minios.home")
        .build();
    let toggle_cb: ToggleSlot = Rc::new(RefCell::new(None));
    let toggle_act = Rc::clone(&toggle_cb);
    app.connect_activate(move |app| {
        if !app.windows().is_empty() {
            if let Some(cb) = toggle_act.borrow().as_ref() {
                cb();
            }
            return;
        }
        build_ui(app, &toggle_act);
    });
    app.run()
}



fn home_workspace_is_empty() -> bool {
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


fn load_icon(icon_file: &str, fallback: &str) -> Image {
    myos_ui::load_icon(icon_file, fallback, 20)
}

pub(crate) fn spawn_detached(cmd: &str, args: &[&str]) {
    myos_core::proc::spawn_detached_env(cmd, args, None, &[("GSK_RENDERER", "cairo")]);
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

fn match_rank(app: &AppDef, query: &str) -> Option<i32> {
    let name_score = fuzzy::score(query, app.name).map(|s| s + 40);
    let kw_score = if query.chars().count() >= 2 {
        app.keywords.iter().filter_map(|k| fuzzy::score(query, k)).max()
    } else {
        None
    };
    name_score.max(kw_score).map(|s| s + fuzzy::frecency_bonus(app.name))
}

fn looks_like_ai_question(q: &str) -> bool {
    let t = q.trim();
    if t.len() < 4 || t.starts_with("http://") || t.starts_with("https://") {
        return false;
    }
    if t.split_whitespace().any(|w| w.eq_ignore_ascii_case("@clip") || w.eq_ignore_ascii_case("@sys") || w.eq_ignore_ascii_case("@win")) {
        return true;
    }
    if t.ends_with('?') {
        return true;
    }
    let lower = t.to_lowercase();
    let mut words = lower.split_whitespace();
    let Some(first) = words.next() else { return false; };
    let has_more = words.next().is_some();
    const TH_STARTS: &[&str] = &["ทำไม", "ยังไง", "อะไร", "แปล", "สรุป", "อธิบาย", "เปรียบเทียบ", "ช่วย"];
    if TH_STARTS.iter().any(|p| lower.starts_with(p)) {
        return t.chars().count() >= 5;
    }
    has_more && matches!(first, "how" | "what" | "why" | "when" | "where" | "who" | "explain" | "compare" | "translate" | "summarize")
}

fn build_results(raw: &str) -> Vec<SearchItem> {
    let q = raw.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let lower = q.to_lowercase();
    let mut scored: Vec<(i32, &AppDef)> = APPS
        .iter()
        .filter_map(|app| match_rank(app, &lower).map(|r| (r, app)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(b.1.name)));

    let mut items: Vec<SearchItem> = Vec::new();
    let to_item = |m: brain::BrainMatch| SearchItem {
        label: m.label, icon_file: "", fallback_icon: m.fallback_icon, action: SearchAction::Brain(m.action),
    };
    if let Some(m) = brain::parse_command(q) {
        items.push(to_item(m));
    }
    if q.starts_with('!') {
        let fq = q.trim_start_matches('!').trim();
        let wq = if fq.is_empty() { q } else { fq };
        items.push(SearchItem { label: format!("Search the web for \"{wq}\""), icon_file: "browser.svg", fallback_icon: "system-search-symbolic", action: SearchAction::WebSearch(wq.to_string()) });
        return items;
    }
    if q.starts_with('?') {
        let fq = q.trim_start_matches('?').trim();
        let wq = if fq.is_empty() { q } else { fq };
        items.push(SearchItem { label: format!("Search the web for \"{wq}\""), icon_file: "browser.svg", fallback_icon: "system-search-symbolic", action: SearchAction::WebSearch(wq.to_string()) });
        return items;
    }
    if q.starts_with('>') {
        items.push(SearchItem { label: format!("Search the web for \"{q}\""), icon_file: "browser.svg", fallback_icon: "system-search-symbolic", action: SearchAction::WebSearch(q.to_string()) });
        return items;
    }
    if lower == "w" || lower.starts_with("w ") || lower == "win" || lower.starts_with("win ") {
        let wq = if lower.starts_with("win") { q.get(3..) } else { q.get(1..) }.unwrap_or("").trim();
        items.extend(brain::search_windows(wq, MAX_RESULTS).into_iter().map(to_item));
        return items;
    }
    if lower == "clip" || lower.starts_with("clip ") {
        let cq = q.get(4..).unwrap_or("").trim();
        if !cq.eq_ignore_ascii_case("clear") {
            items.extend(brain::search_clipboard(cq, MAX_RESULTS.saturating_sub(1)).into_iter().map(to_item));
            if items.is_empty() {
                items.push(SearchItem { label: "Clipboard history is empty".to_string(), icon_file: "", fallback_icon: "edit-find-symbolic", action: SearchAction::Brain(brain::BrainAction::ClearClip) });
            }
        }
        return items;
    }
    if q.starts_with("do ") || q.starts_with("DO ") {
        return items;
    }
    if let Some(gq) = q.strip_prefix("g ").or_else(|| q.strip_prefix("grep ")) {
        items.extend(brain::search_content(gq, MAX_RESULTS).into_iter().map(to_item));
        return items;
    }
    if let Some(fq) = q.strip_prefix("f ").or_else(|| q.strip_prefix("file ")) {
        items.extend(brain::search_files(fq, MAX_RESULTS.saturating_sub(1)).into_iter().map(to_item));
        items.push(SearchItem { label: format!("Search the web for \"{q}\""), icon_file: "browser.svg", fallback_icon: "system-search-symbolic", action: SearchAction::WebSearch(q.to_string()) });
        return items;
    }
    if let Some(ans) = calc::eval_expr(q) {
        items.push(SearchItem { label: format!("= {ans}  (Enter to copy)"), icon_file: "", fallback_icon: "object-select-symbolic", action: SearchAction::CopyText(ans) });
    } else if let Some(hit) = convert::eval_convert(q) {
        items.push(SearchItem { label: format!("= {}  (Enter to copy)", hit.display), icon_file: "", fallback_icon: "object-select-symbolic", action: SearchAction::CopyText(hit.copy_value) });
    }
    let rem = MAX_RESULTS.saturating_sub(1 + items.len());
    items.extend(scored.into_iter().take(rem).map(|(_, app)| SearchItem {
        label: app.name.to_string(), icon_file: app.icon_file, fallback_icon: app.fallback_icon, action: (app.action)(),
    }));
    if q.chars().count() >= 3 && items.len() + 1 < MAX_RESULTS {
        let left = MAX_RESULTS.saturating_sub(1 + items.len());
        items.extend(brain::search_files(q, left).into_iter().map(to_item));
    }

    if items.is_empty() && looks_like_ai_question(q) {
        items.push(SearchItem {
            label: format!("Ask AI: {q}"),
            icon_file: "",
            fallback_icon: "search-symbolic",
            action: SearchAction::Brain(brain::BrainAction::AskAi(q.to_string())),
        });
    }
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
        SearchAction::Command(cmd) => {
            if let Some((prog, rest)) = cmd.split_first() {
                spawn_detached(prog, rest);
            }
        }
        SearchAction::CopyText(val) => {
            spawn_detached("wl-copy", &["--", val]);
        }
        SearchAction::Brain(act) => brain::execute(act),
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
    dismiss_overlay: &Rc<dyn Fn()>,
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

        let row = GtkBox::new(Orientation::Horizontal, 10);
        row.set_valign(Align::Center);

        let icon = load_icon(item.icon_file, item.fallback_icon);
        let lbl = Label::new(Some(&item.label));
        lbl.add_css_class("home-result-label");
        lbl.set_xalign(0.0);
        lbl.set_hexpand(true);
        lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        lbl.set_width_chars(1);
        lbl.set_max_width_chars(32);

        row.append(&icon);
        row.append(&lbl);
        btn.set_child(Some(&row));

        let act = item.action.clone();
        let lbl_key = item.label.clone();
        let entry_c = search_entry.clone();
        let box_c = box_w.clone();
        let dis_c = Rc::clone(dismiss_overlay);
        btn.connect_clicked(move |_| {
            if matches!(act, SearchAction::Brain(brain::BrainAction::ShowStatus)) {
                cards::show_status_card(&box_c);
            } else if matches!(act, SearchAction::Brain(brain::BrainAction::ShowHelp)) {
                cards::show_help_card(&box_c);
            } else if let SearchAction::Brain(brain::BrainAction::AskAi(ref p)) = act {
                cards::show_ai_answer(&box_c, p.clone());
            } else if let SearchAction::Brain(brain::BrainAction::AiCommand(ref p)) = act {
                cards::show_ai_cmd_preview(&box_c, p.clone(), Rc::clone(&dis_c));
            } else if let SearchAction::Brain(brain::BrainAction::AiNativeAction(ref p)) = act {
                cards::show_ai_action_preview(&box_c, p.clone(), Rc::clone(&dis_c));
            } else if let SearchAction::Brain(brain::BrainAction::Power(k @ (brain::PowerKind::Reboot | brain::PowerKind::PowerOff))) = act {
                cards::show_power_confirm(&box_c, k);
            } else {
                fuzzy::record_use(&lbl_key);
                run_action(&act);
                dis_c();
                entry_c.set_text("");
                box_c.set_visible(false);
            }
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

fn build_ui(app: &Application, toggle_slot: &ToggleSlot) {
    myos_ui::load_css(FALLBACK_CSS);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Minos Home")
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

    let is_exclusive = Rc::new(Cell::new(false));
    let dismiss_cb: Rc<dyn Fn()> = Rc::new({
        let (w, e) = (window.clone(), Rc::clone(&is_exclusive));
        move || {
            if w.layer() == Layer::Overlay {
                w.set_layer(Layer::Bottom);
                w.remove_css_class("home-overlay-dim");
                w.set_keyboard_mode(KeyboardMode::OnDemand);
                e.set(false);
            }
        }
    });

    let rb = view.results_box.clone();
    let is_c = Rc::clone(&items_state);
    let rs_c = Rc::clone(&rows_state);
    let sel_c = Rc::clone(&selected);
    let se_c = view.search.clone();
    let root_pos = view.root.clone();
    let dis_search = Rc::clone(&dismiss_cb);
    view.search.connect_search_changed(move |entry| {
        if let Some(bounds) = entry.compute_bounds(&root_pos) {
            let top = (bounds.y() + bounds.height() + 8.0).round() as i32;
            let left = bounds.x().round() as i32;
            rb.set_margin_top(top);
            rb.set_margin_start(left);
        }
        let found = build_results(&entry.text());
        render_results(&rb, &found, &sel_c, &rs_c, &se_c, &dis_search);
        *is_c.borrow_mut() = found;
    });
    let win_act = window.clone();
    let excl_act = Rc::clone(&is_exclusive);
    let rb_act = view.results_box.clone();
    let is_act = Rc::clone(&items_state);
    let sel_act = Rc::clone(&selected);
    let dis_act = Rc::clone(&dismiss_cb);
    view.search.connect_activate(move |entry| {
        win_act.set_keyboard_mode(KeyboardMode::OnDemand);
        excl_act.set(false);
        let picked_pair = { let items = is_act.borrow(); items.get(sel_act.get()).or_else(|| items.first()).map(|i| (i.label.clone(), i.action.clone())) };
        let picked = picked_pair.as_ref().map(|(_, a)| a.clone());
        if matches!(picked, Some(SearchAction::Brain(brain::BrainAction::ShowStatus))) {
            cards::show_status_card(&rb_act);
        } else if matches!(picked, Some(SearchAction::Brain(brain::BrainAction::ShowHelp))) {
            cards::show_help_card(&rb_act);
        } else if let Some(SearchAction::Brain(brain::BrainAction::AskAi(p))) = picked {
            cards::show_ai_answer(&rb_act, p);
        } else if let Some(SearchAction::Brain(brain::BrainAction::AiCommand(p))) = picked {
            cards::show_ai_cmd_preview(&rb_act, p, Rc::clone(&dis_act));
        } else if let Some(SearchAction::Brain(brain::BrainAction::AiNativeAction(p))) = picked {
            cards::show_ai_action_preview(&rb_act, p, Rc::clone(&dis_act));
        } else if let Some(SearchAction::Brain(brain::BrainAction::Power(k @ (brain::PowerKind::Reboot | brain::PowerKind::PowerOff)))) = picked {
            cards::show_power_confirm(&rb_act, k);
        } else {
            if let Some((lbl_key, act)) = picked_pair { fuzzy::record_use(&lbl_key); run_action(&act); }
            if win_act.layer() == Layer::Overlay {
                win_act.set_layer(Layer::Bottom);
                win_act.remove_css_class("home-overlay-dim");
            }
            entry.set_text("");
            rb_act.set_visible(false);
        }
    });

    let key_ctrl = EventControllerKey::new();
    let is_k = Rc::clone(&items_state);
    let rs_k = Rc::clone(&rows_state);
    let sel_k = Rc::clone(&selected);
    let rb_k = view.results_box.clone();
    let se_k = view.search.clone();
    let win_k = window.clone();
    let excl_k = Rc::clone(&is_exclusive);
    key_ctrl.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape && (rb_k.is_visible() || win_k.layer() == Layer::Overlay) {
            se_k.set_text("");
            rb_k.set_visible(false);
            is_k.borrow_mut().clear();
            rs_k.borrow_mut().clear();
            sel_k.set(0);
            if win_k.layer() == Layer::Overlay {
                win_k.set_layer(Layer::Bottom);
                win_k.remove_css_class("home-overlay-dim");
                win_k.set_keyboard_mode(KeyboardMode::OnDemand);
                excl_k.set(false);
            }
            return glib::Propagation::Stop;
        }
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

    refresh_greeting(&view.greeting);
    view.greeting.set_visible(home_greeting_enabled());

    let greeting = view.greeting.clone();
    glib::timeout_add_local(Duration::from_secs(60), move || {
        refresh_greeting(&greeting);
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
    let greet_f = view.greeting.clone();
    let rb_f = view.results_box.clone();
    let excl_f = Rc::clone(&is_exclusive);
    let overlay_snap: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let toggle_overlay: Rc<dyn Fn()> = Rc::new({
        let (w, e, se, rb, snap) = (
            window.clone(), Rc::clone(&is_exclusive), view.search.clone(),
            view.results_box.clone(), Rc::clone(&overlay_snap),
        );
        move || {
            if w.layer() == Layer::Overlay {
                w.set_layer(Layer::Bottom);
                w.remove_css_class("home-overlay-dim");
                w.set_keyboard_mode(KeyboardMode::OnDemand);
                e.set(false);
                se.set_text("");
                rb.set_visible(false);
                *snap.borrow_mut() = None;
            } else {
                *snap.borrow_mut() = None;
                w.set_layer(Layer::Overlay);
                w.add_css_class("home-overlay-dim");
                w.set_keyboard_mode(KeyboardMode::Exclusive);
                e.set(true);
                se.set_text("");
                rb.set_visible(false);
                se.grab_focus();
            }
        }
    });
    *toggle_slot.borrow_mut() = Some(toggle_overlay);

    let focus_busy = Rc::new(Cell::new(false));
    glib::timeout_add_local(std::time::Duration::from_millis(750), move || {
        if focus_busy.replace(true) { return glib::ControlFlow::Continue; }
        if win_f.layer() == Layer::Overlay {
            let (wc, sc, rbc, ec, fb, snap) = (
                win_f.clone(), search_f.clone(), rb_f.clone(),
                Rc::clone(&excl_f), Rc::clone(&focus_busy), Rc::clone(&overlay_snap),
            );
            glib::spawn_future_local(async move {
                if let Ok(cur) = gio::spawn_blocking(visible_toplevels_snapshot).await
                    && wc.layer() == Layer::Overlay
                {
                    let mut guard = snap.borrow_mut();
                    match guard.as_deref() {
                        None => *guard = Some(cur),
                        Some(base) if has_new_toplevel(base, &cur) => {
                            *guard = None;
                            wc.set_layer(Layer::Bottom);
                            wc.remove_css_class("home-overlay-dim");
                            wc.set_keyboard_mode(KeyboardMode::OnDemand);
                            ec.set(false);
                            sc.set_text("");
                            rbc.set_visible(false);
                        }
                        _ => {}
                    }
                }
                fb.set(false);
            });
            return glib::ControlFlow::Continue;
        }
        let (wc, sc, gc, ec, fb) = (win_f.clone(), search_f.clone(), greet_f.clone(), Rc::clone(&excl_f), Rc::clone(&focus_busy));
        glib::spawn_future_local(async move {
            if let Ok((want, show_greet)) = gio::spawn_blocking(|| (home_workspace_is_empty(), home_greeting_enabled())).await {
                if gc.is_visible() != show_greet { gc.set_visible(show_greet); }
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

    brain::warm_file_cache_bg();
    window.present();
}

fn visible_toplevels_snapshot() -> String {
    myos_core::proc::cmd_out("wlrctl", &["toplevel", "list"])
}

fn has_new_toplevel(baseline: &str, current: &str) -> bool {
    fn count(s: &str) -> std::collections::HashMap<&str, usize> {
        let mut map = std::collections::HashMap::new();
        for line in s.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let app = line.split(':').next().unwrap_or(line).trim();
            if !app.is_empty() { *map.entry(app).or_insert(0) += 1; }
        }
        map
    }
    let base = count(baseline);
    count(current).into_iter().any(|(app, n)| n > base.get(app).copied().unwrap_or(0))
}

fn greeting_for_hour(hour: i32, user: &str) -> String {
    let prefix = match hour {
        5..=11 => "Good morning",
        12..=16 => "Good afternoon",
        17..=21 => "Good evening",
        _ => "Good night",
    };
    let clean = user.trim();
    if clean.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix}, {clean}")
    }
}

fn refresh_greeting(label: &gtk4::Label) {
    let user = std::env::var("USER").unwrap_or_default();
    let hour = glib::DateTime::now_local()
        .map(|now| now.hour())
        .unwrap_or(12);
    label.set_text(&greeting_for_hour(hour, &user));
}


fn parse_home_greeting_flag(text: &str) -> bool {
    for line in text.lines() {
        if let Some(v) = line.trim().strip_prefix("show_home_greeting=") {
            return v.trim() != "0";
        }
    }
    true
}

fn home_greeting_enabled() -> bool {
    let path = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default()
        .join(".config/myos/desktop.conf");
    std::fs::read_to_string(path).map(|t| parse_home_greeting_flag(&t)).unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::{build_results, greeting_for_hour, match_rank, parse_home_greeting_flag, percent_encode, APPS};

    #[test]
    fn percent_encodes_spaces_and_specials() {
        assert_eq!(percent_encode("hello world"), "hello+world");
        assert_eq!(percent_encode("a&b=c/d"), "a%26b%3Dc%2Fd");
        assert_eq!(percent_encode("Minos-2.0_beta~1"), "Minos-2.0_beta~1");
    }

    #[test]
    fn ranks_prefix_before_word_contains_and_keyword() {
        let term = &APPS[0]; // Terminal, keyword: shell
        let sample = super::AppDef {
            name: "File Manager",
            keywords: &["finder"],
            icon_file: "",
            fallback_icon: "",
            action: || super::SearchAction::App("3", "pcmanfm", &["pcmanfm"]),
        };
        let prefix = match_rank(term, "term").unwrap_or(-999);
        let word = match_rank(&sample, "man").unwrap_or(-999);
        let mid = match_rank(term, "min").unwrap_or(-999);
        assert!(prefix > word && word > mid);
        assert!(match_rank(&sample, "find").is_some());
        assert!(match_rank(term, "trml").is_some());
        assert_eq!(match_rank(term, "x"), None);
    }

    #[test]
    fn build_results_handles_empty_and_appends_web_search() {
        assert!(build_results("   ").is_empty());
        let res = build_results("files");
        assert_eq!(res[0].label, "Files");
        assert_eq!(res.last().unwrap().label, r#"Search the web for "files""#);
    }

    #[test]
    fn greeting_matches_time_of_day() {
        assert_eq!(greeting_for_hour(8, "popsuke"), "Good morning, popsuke");
        assert_eq!(greeting_for_hour(14, "popsuke"), "Good afternoon, popsuke");
        assert_eq!(greeting_for_hour(19, "popsuke"), "Good evening, popsuke");
        assert_eq!(greeting_for_hour(23, "popsuke"), "Good night, popsuke");
        assert_eq!(greeting_for_hour(2, ""), "Good night");
    }

    #[test]
    fn detects_zero_prefix_ai_questions() {
        assert!(super::looks_like_ai_question("how does zram work?"));
        assert!(super::looks_like_ai_question("แปล @clip"));
        assert!(super::looks_like_ai_question("ทำไมเครื่องร้อน"));
        assert!(!super::looks_like_ai_question("files"));
        assert!(!super::looks_like_ai_question("https://example.com"));
    }

    #[test]
    fn parses_home_greeting_flag() {
        assert!(parse_home_greeting_flag(""));
        assert!(parse_home_greeting_flag("show_home_greeting=1\n"));
        assert!(!parse_home_greeting_flag("taskbar_size=compact\nshow_home_greeting=0\n"));
    }

    #[test]
    fn spotlight_calc_and_settings_deeplinks() {
        let c = build_results("1440 / 2");
        assert!(c[0].label.starts_with("= 720"));
        let w = build_results("vault");
        assert_eq!(w[0].label, "Lock Vault");
    }

    #[test]
    fn detects_new_toplevel_without_title_false_positive() {
        assert!(super::has_new_toplevel("", "pcmanfm: popsuke"));
        assert!(!super::has_new_toplevel("firefox-esr: Tab 1", "firefox-esr: Tab 2"));
        assert!(super::has_new_toplevel("foot: ~", "foot: ~\nfoot: htop"));
        assert!(!super::has_new_toplevel("foot: ~", ""));
    }
}
