mod metrics;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk4::cairo::LinearGradient;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CenterBox, DrawingArea, Image, Label,
    ListBox, ListBoxRow, Orientation, PolicyType, ProgressBar, ScrolledWindow, SearchEntry,
    SelectionMode, ToggleButton,
};

use metrics::{
    compute_cpu_usage, format_gib, format_kib, format_rate, read_cpu_sample, read_cpu_temp_c,
    read_load_and_uptime, read_meminfo, read_net_sample, read_root_disk, sort_processes,
    terminate_process, CpuSample, NetSample, ProcEntry, ProcessTracker, SortBy,
};

const HISTORY_LEN: usize = 60;
const REFRESH_MS: u64 = 2000;
const MAX_VISIBLE_PROCS: usize = 80;

fn is_light_theme() -> bool {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|h| std::fs::read_to_string(h.join(".config/myos/theme")).ok())
        .is_some_and(|s| s.trim() == "light")
}

struct MonitorState {
    prev_cpu: CpuSample,
    prev_net: NetSample,
    tracker: ProcessTracker,
    cpu_hist: VecDeque<f64>,
    mem_hist: VecDeque<f64>,
    procs: Vec<ProcEntry>,
    sort_by: SortBy,
    filter: String,
    selected_pid: Option<i32>,
    selected_name: String,
}

fn build_bento_metric_card(
    title: &str,
    icon_name: &str,
    accent_class: &str,
) -> (GtkBox, Label, Label, Label, ProgressBar) {
    let card = GtkBox::new(Orientation::Vertical, 8);
    card.add_css_class("monitor-card");
    card.add_css_class(accent_class);
    card.set_hexpand(true);

    let top = GtkBox::new(Orientation::Horizontal, 10);
    top.set_valign(Align::Center);

    let icon_wrap = CenterBox::new();
    icon_wrap.add_css_class("monitor-icon-circle");
    icon_wrap.add_css_class(accent_class);
    icon_wrap.set_size_request(32, 32);
    icon_wrap.set_halign(Align::Start);
    icon_wrap.set_valign(Align::Center);
    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);
    icon_wrap.set_center_widget(Some(&icon));

    let title_lbl = Label::new(Some(title));
    title_lbl.add_css_class("monitor-card-title");
    title_lbl.set_halign(Align::Start);
    title_lbl.set_hexpand(true);

    let badge = Label::new(Some(""));
    badge.add_css_class("monitor-badge");
    badge.add_css_class(accent_class);
    badge.set_halign(Align::End);

    top.append(&icon_wrap);
    top.append(&title_lbl);
    top.append(&badge);

    let value = Label::new(Some("—"));
    value.add_css_class("monitor-card-value");
    value.set_halign(Align::Start);

    let bar = ProgressBar::new();
    bar.add_css_class("monitor-bar");
    bar.add_css_class(accent_class);
    bar.set_fraction(0.0);

    let sub = Label::new(Some(""));
    sub.add_css_class("monitor-card-sub");
    sub.set_halign(Align::Start);

    card.append(&top);
    card.append(&value);
    card.append(&bar);
    card.append(&sub);
    (card, value, badge, sub, bar)
}

fn format_cmdline_bytes(raw: &[u8]) -> Option<String> {
    let text: String = raw
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s))
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().count() > 160 {
        let mut out: String = trimmed.chars().take(159).collect();
        out.push('…');
        Some(out)
    } else {
        Some(trimmed.to_string())
    }
}

fn read_proc_cmdline(pid: i32) -> Option<String> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    format_cmdline_bytes(&raw)
}

fn make_proc_row(p: &ProcEntry) -> ListBoxRow {
    let row = ListBoxRow::new();
    row.add_css_class("monitor-proc-row");
    row.set_widget_name(&p.pid.to_string());

    let hbox = GtkBox::new(Orientation::Horizontal, 8);
    hbox.set_margin_start(12);
    hbox.set_margin_end(12);
    hbox.set_margin_top(6);
    hbox.set_margin_bottom(6);

    let name_lbl = Label::new(Some(&p.name));
    name_lbl.add_css_class("monitor-proc-name");
    name_lbl.set_halign(Align::Start);
    name_lbl.set_hexpand(true);
    name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    let pid_lbl = Label::new(Some(&p.pid.to_string()));
    pid_lbl.add_css_class("monitor-proc-num");
    pid_lbl.set_width_chars(7);
    pid_lbl.set_xalign(1.0);
    pid_lbl.set_margin_end(12);

    let user_lbl = Label::new(Some(&p.user));
    user_lbl.add_css_class("monitor-proc-user");
    user_lbl.set_width_chars(10);
    user_lbl.set_xalign(0.0);
    user_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    let cpu_lbl = Label::new(Some(&format!("{:.1}%", p.cpu_pct)));
    cpu_lbl.add_css_class("monitor-proc-num");
    if p.cpu_pct >= 25.0 {
        cpu_lbl.add_css_class("monitor-hot");
    } else if p.cpu_pct >= 5.0 {
        cpu_lbl.add_css_class("monitor-warm");
    }
    cpu_lbl.set_width_chars(8);
    cpu_lbl.set_xalign(1.0);

    let mem_lbl = Label::new(Some(&format_kib(p.mem_kib)));
    mem_lbl.add_css_class("monitor-proc-num");
    mem_lbl.set_width_chars(10);
    mem_lbl.set_xalign(1.0);

    hbox.append(&name_lbl);
    hbox.append(&pid_lbl);
    hbox.append(&user_lbl);
    hbox.append(&cpu_lbl);
    hbox.append(&mem_lbl);
    if let Some(cmd) = read_proc_cmdline(p.pid) {
        row.set_tooltip_text(Some(&cmd));
    }
    row.set_child(Some(&hbox));
    row
}

fn show_end_process_dialog(parent: &ApplicationWindow, pid: i32, name: &str, status_lbl: &Label) {
    let dialog = gtk4::Window::builder()
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .title("End Process")
        .default_width(370)
        .build();
    dialog.add_css_class("monitor-dialog");

    let vbox = GtkBox::new(Orientation::Vertical, 12);
    vbox.set_margin_top(20);
    vbox.set_margin_bottom(18);
    vbox.set_margin_start(20);
    vbox.set_margin_end(20);

    let heading = Label::new(Some(&format!("Quit \"{name}\" (PID {pid})?")));
    heading.add_css_class("monitor-dialog-title");
    heading.set_halign(Align::Start);
    heading.set_wrap(true);

    let body = Label::new(Some(
        "Quit asks the process to close gracefully (SIGTERM). Force Quit terminates it immediately (SIGKILL).",
    ));
    body.add_css_class("monitor-card-sub");
    body.set_halign(Align::Start);
    body.set_wrap(true);

    let btn_row = GtkBox::new(Orientation::Horizontal, 8);
    btn_row.set_halign(Align::End);
    btn_row.set_margin_top(6);

    let cancel_btn = Button::with_label("Cancel");
    cancel_btn.add_css_class("monitor-btn");

    let quit_btn = Button::with_label("Quit");
    quit_btn.add_css_class("monitor-btn");

    let force_btn = Button::with_label("Force Quit");
    force_btn.add_css_class("monitor-btn-danger");

    let d_cancel = dialog.clone();
    cancel_btn.connect_clicked(move |_| d_cancel.close());

    let d_quit = dialog.clone();
    let st_quit = status_lbl.clone();
    quit_btn.connect_clicked(move |_| {
        match terminate_process(pid, false) {
            Ok(()) => st_quit.set_text(&format!("Sent SIGTERM to PID {pid}")),
            Err(e) => st_quit.set_text(&e),
        }
        d_quit.close();
    });

    let d_force = dialog.clone();
    let st_force = status_lbl.clone();
    force_btn.connect_clicked(move |_| {
        match terminate_process(pid, true) {
            Ok(()) => st_force.set_text(&format!("Sent SIGKILL to PID {pid}")),
            Err(e) => st_force.set_text(&e),
        }
        d_force.close();
    });

    btn_row.append(&cancel_btn);
    btn_row.append(&quit_btn);
    btn_row.append(&force_btn);

    vbox.append(&heading);
    vbox.append(&body);
    vbox.append(&btn_row);
    dialog.set_child(Some(&vbox));
    dialog.present();
}

fn build_ui(app: &Application) {
    myos_ui::load_css("");

    let window = ApplicationWindow::builder()
        .application(app)
        .title("System Monitor")
        .default_width(1020)
        .default_height(650)
        .build();
    window.add_css_class("monitor-window");

    let root = GtkBox::new(Orientation::Vertical, 14);
    root.add_css_class("monitor-root");
    root.set_margin_top(16);
    root.set_margin_bottom(16);
    root.set_margin_start(18);
    root.set_margin_end(18);

    // Header bar (Control Center V6 style)
    let header = GtkBox::new(Orientation::Horizontal, 12);
    header.set_valign(Align::Center);

    let app_badge = CenterBox::new();
    app_badge.add_css_class("monitor-hero-badge");
    app_badge.set_size_request(38, 38);
    app_badge.set_halign(Align::Start);
    app_badge.set_valign(Align::Center);
    let app_icon = Image::from_icon_name("monitor-symbolic");
    app_icon.set_pixel_size(18);
    app_badge.set_center_widget(Some(&app_icon));

    let title_col = GtkBox::new(Orientation::Vertical, 1);
    title_col.set_hexpand(true);

    let title_lbl = Label::new(Some("System Monitor"));
    title_lbl.add_css_class("monitor-title");
    title_lbl.set_halign(Align::Start);

    let subtitle_lbl = Label::new(Some("Loading system metrics…"));
    subtitle_lbl.add_css_class("monitor-subtitle");
    subtitle_lbl.set_halign(Align::Start);

    title_col.append(&title_lbl);
    title_col.append(&subtitle_lbl);

    // Pill Segmented Sort Control (matching Control Center Control | Settings)
    let seg_box = GtkBox::new(Orientation::Horizontal, 2);
    seg_box.add_css_class("monitor-segment");
    seg_box.set_valign(Align::Center);

    let sort_cpu = ToggleButton::with_label("CPU");
    sort_cpu.add_css_class("monitor-seg-btn");
    sort_cpu.set_active(true);

    let sort_mem = ToggleButton::with_label("Memory");
    sort_mem.add_css_class("monitor-seg-btn");
    sort_mem.set_group(Some(&sort_cpu));

    let sort_name = ToggleButton::with_label("Name");
    sort_name.add_css_class("monitor-seg-btn");
    sort_name.set_group(Some(&sort_cpu));

    seg_box.append(&sort_cpu);
    seg_box.append(&sort_mem);
    seg_box.append(&sort_name);

    let search = SearchEntry::new();
    search.add_css_class("monitor-search");
    search.set_placeholder_text(Some("Search processes…"));
    search.set_width_request(200);
    search.set_valign(Align::Center);

    let end_btn = Button::with_label("End Process");
    end_btn.add_css_class("monitor-btn-danger");
    end_btn.set_sensitive(false);
    end_btn.set_valign(Align::Center);

    header.append(&app_badge);
    header.append(&title_col);
    header.append(&seg_box);
    header.append(&search);
    header.append(&end_btn);

    // 4 Semantic Bento Metric Cards (Control Center V6 style)
    let cards_row = GtkBox::new(Orientation::Horizontal, 12);
    cards_row.set_homogeneous(true);

    let (cpu_card, cpu_val, cpu_badge, cpu_sub, cpu_bar) =
        build_bento_metric_card("CPU", "monitor-symbolic", "is-blue");
    let (mem_card, mem_val, mem_badge, mem_sub, mem_bar) =
        build_bento_metric_card("Memory", "emblem-system-symbolic", "is-green");
    let (disk_card, disk_val, disk_badge, disk_sub, disk_bar) =
        build_bento_metric_card("Disk (/)", "files-symbolic", "is-purple");
    let (net_card, net_val, net_badge, net_sub, net_bar) =
        build_bento_metric_card("Network", "wifi-symbolic", "is-orange");

    cards_row.append(&cpu_card);
    cards_row.append(&mem_card);
    cards_row.append(&disk_card);
    cards_row.append(&net_card);

    // Live Activity Glass Panel (60s smooth Cairo curves)
    let chart_card = GtkBox::new(Orientation::Vertical, 8);
    chart_card.add_css_class("monitor-panel");

    let chart_header = GtkBox::new(Orientation::Horizontal, 10);
    let chart_title = Label::new(Some("Live Activity · 60s"));
    chart_title.add_css_class("monitor-panel-title");
    chart_title.set_halign(Align::Start);
    chart_title.set_hexpand(true);

    let legend_cpu = Label::new(Some("● CPU 0.0%"));
    legend_cpu.add_css_class("monitor-legend-pill");
    legend_cpu.add_css_class("is-blue");
    let legend_mem = Label::new(Some("● Memory 0.0%"));
    legend_mem.add_css_class("monitor-legend-pill");
    legend_mem.add_css_class("is-green");

    chart_header.append(&chart_title);
    chart_header.append(&legend_cpu);
    chart_header.append(&legend_mem);

    let chart_area = DrawingArea::new();
    chart_area.set_content_height(104);
    chart_area.set_hexpand(true);

    chart_card.append(&chart_header);
    chart_card.append(&chart_area);

    // Process Table Glass Panel
    let proc_card = GtkBox::new(Orientation::Vertical, 6);
    proc_card.add_css_class("monitor-panel");
    proc_card.set_vexpand(true);

    let col_hdr = GtkBox::new(Orientation::Horizontal, 8);
    col_hdr.add_css_class("monitor-table-header");
    col_hdr.set_margin_start(12);
    col_hdr.set_margin_end(12);

    let hdr_name = Label::new(Some("Process"));
    hdr_name.set_halign(Align::Start);
    hdr_name.set_hexpand(true);

    let hdr_pid = Label::new(Some("PID"));
    hdr_pid.set_width_chars(7);
    hdr_pid.set_xalign(1.0);
    hdr_pid.set_margin_end(12);

    let hdr_user = Label::new(Some("User"));
    hdr_user.set_width_chars(10);
    hdr_user.set_xalign(0.0);

    let hdr_cpu = Label::new(Some("CPU %"));
    hdr_cpu.set_width_chars(8);
    hdr_cpu.set_xalign(1.0);

    let hdr_mem = Label::new(Some("Memory"));
    hdr_mem.set_width_chars(10);
    hdr_mem.set_xalign(1.0);

    col_hdr.append(&hdr_name);
    col_hdr.append(&hdr_pid);
    col_hdr.append(&hdr_user);
    col_hdr.append(&hdr_cpu);
    col_hdr.append(&hdr_mem);

    let listbox = ListBox::new();
    listbox.add_css_class("monitor-proc-list");
    listbox.set_selection_mode(SelectionMode::Single);

    let scroll = ScrolledWindow::new();
    scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&listbox));

    let footer_lbl = Label::new(Some("0 processes"));
    footer_lbl.add_css_class("monitor-card-sub");
    footer_lbl.set_halign(Align::Start);
    footer_lbl.set_margin_start(4);

    proc_card.append(&col_hdr);
    proc_card.append(&scroll);
    proc_card.append(&footer_lbl);

    root.append(&header);
    root.append(&cards_row);
    root.append(&chart_card);
    root.append(&proc_card);
    window.set_child(Some(&root));

    // Shared state (pre-seed mem_hist with current memory % so line starts cleanly)
    let init_cpu = read_cpu_sample();
    let init_mem_pct = read_meminfo().used_pct();
    let init_net = read_net_sample();
    let num_cores = init_cpu.cores.len().max(1);
    let mut cpu_hist = VecDeque::with_capacity(HISTORY_LEN);
    let mut mem_hist = VecDeque::with_capacity(HISTORY_LEN);
    for _ in 0..HISTORY_LEN {
        cpu_hist.push_back(0.0);
        mem_hist.push_back(init_mem_pct);
    }

    let state = Rc::new(RefCell::new(MonitorState {
        tracker: ProcessTracker::new(init_cpu.total.total, num_cores),
        prev_cpu: init_cpu,
        prev_net: init_net,
        cpu_hist,
        mem_hist,
        procs: Vec::new(),
        sort_by: SortBy::Cpu,
        filter: String::new(),
        selected_pid: None,
        selected_name: String::new(),
    }));

    // Smooth Cubic Bézier + Vertical LinearGradient Cairo Renderer
    let state_draw = state.clone();
    chart_area.set_draw_func(move |_, cr, w, h| {
        let wf = w as f64;
        let hf = h as f64;
        let pad_r = 34.0;
        let plot_w = (wf - pad_r).max(10.0);
        let pad_y = 6.0;
        let plot_h = (hf - pad_y * 2.0).max(10.0);
        let light = is_light_theme();

        // Subtle dashed-feel horizontal gridlines + % labels
        let (gr, gg, gb, ga) = if light {
            (0.0, 0.0, 0.0, 0.07)
        } else {
            (1.0, 1.0, 1.0, 0.07)
        };
        cr.set_line_width(1.0);
        cr.set_font_size(10.0);
        for (step, lbl) in [(0.0, "0%"), (0.5, "50%"), (1.0, "100%")] {
            let y = pad_y + plot_h * (1.0 - step);
            cr.set_source_rgba(gr, gg, gb, ga);
            cr.move_to(0.0, y);
            cr.line_to(plot_w, y);
            let _ = cr.stroke();

            cr.set_source_rgba(gr, gg, gb, if light { 0.40 } else { 0.36 });
            cr.move_to(plot_w + 6.0, y + 3.5);
            let _ = cr.show_text(lbl);
        }

        let st = state_draw.borrow();
        let draw_smooth_series = |data: &VecDeque<f64>, r: f64, g: f64, b: f64, fill_a: f64| {
            let n = data.len();
            if n < 2 {
                return;
            }
            let dx = plot_w / (n - 1) as f64;
            let pts: Vec<(f64, f64)> = data
                .iter()
                .enumerate()
                .map(|(i, &v)| {
                    let x = i as f64 * dx;
                    let y = pad_y + plot_h * (1.0 - v.clamp(0.0, 100.0) / 100.0);
                    (x, y)
                })
                .collect();

            // Build smooth cubic Bezier path
            let trace_curve = |cr: &gtk4::cairo::Context| {
                cr.move_to(pts[0].0, pts[0].1);
                for i in 1..pts.len() {
                    let (x0, y0) = pts[i - 1];
                    let (x1, y1) = pts[i];
                    let cx = (x0 + x1) * 0.5;
                    cr.curve_to(cx, y0, cx, y1, x1, y1);
                }
            };

            // Vertical gradient fill
            trace_curve(cr);
            cr.line_to(plot_w, pad_y + plot_h);
            cr.line_to(0.0, pad_y + plot_h);
            cr.close_path();
            let grad = LinearGradient::new(0.0, pad_y, 0.0, pad_y + plot_h);
            grad.add_color_stop_rgba(0.0, r, g, b, fill_a);
            grad.add_color_stop_rgba(1.0, r, g, b, 0.0);
            let _ = cr.set_source(&grad);
            let _ = cr.fill();

            // Crisp curve stroke
            trace_curve(cr);
            cr.set_source_rgba(r, g, b, 0.96);
            cr.set_line_width(2.0);
            let _ = cr.stroke();

            // Glowing live tip dot
            if let Some(&(lx, ly)) = pts.last() {
                cr.set_source_rgba(r, g, b, 0.28);
                cr.arc(lx, ly, 5.5, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
                cr.set_source_rgba(r, g, b, 1.0);
                cr.arc(lx, ly, 2.8, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            }
        };

        // Memory (green) behind CPU (blue)
        draw_smooth_series(&st.mem_hist, 0.365, 0.608, 0.494, if light { 0.22 } else { 0.26 });
        draw_smooth_series(&st.cpu_hist, 0.357, 0.553, 0.722, if light { 0.26 } else { 0.34 });
    });

    // Helper to repopulate visible process list
    let syncing_sel = Rc::new(Cell::new(false));
    let render_procs = {
        let state = state.clone();
        let listbox = listbox.clone();
        let footer_lbl = footer_lbl.clone();
        let end_btn = end_btn.clone();
        let syncing_sel = syncing_sel.clone();
        Rc::new(move || {
            syncing_sel.set(true);
            while let Some(child) = listbox.first_child() {
                listbox.remove(&child);
            }
            let st = state.borrow();
            let q = st.filter.to_lowercase();
            let mut filtered: Vec<ProcEntry> = st
                .procs
                .iter()
                .filter(|p| {
                    q.is_empty()
                        || p.name.to_lowercase().contains(&q)
                        || p.pid.to_string().contains(&q)
                        || p.user.to_lowercase().contains(&q)
                })
                .cloned()
                .collect();
            let total_count = st.procs.len();
            let shown_count = filtered.len();
            sort_processes(&mut filtered, st.sort_by);

            let mut matched_row: Option<ListBoxRow> = None;
            for p in filtered.iter().take(MAX_VISIBLE_PROCS) {
                let row = make_proc_row(p);
                if st.selected_pid == Some(p.pid) {
                    matched_row = Some(row.clone());
                }
                listbox.append(&row);
            }
            if let Some(row) = matched_row {
                listbox.select_row(Some(&row));
                end_btn.set_sensitive(true);
            } else {
                end_btn.set_sensitive(false);
            }
            footer_lbl.set_text(&if q.is_empty() {
                format!("{total_count} processes · showing top {}", shown_count.min(MAX_VISIBLE_PROCS))
            } else {
                format!("{shown_count} matching of {total_count} processes")
            });
            syncing_sel.set(false);
        })
    };

    // Selection handler
    {
        let state = state.clone();
        let end_btn = end_btn.clone();
        let syncing_sel = syncing_sel.clone();
        listbox.connect_row_selected(move |_, row| {
            if syncing_sel.get() {
                return;
            }
            let mut st = state.borrow_mut();
            if let Some(r) = row {
                if let Ok(pid) = r.widget_name().parse::<i32>() {
                    st.selected_pid = Some(pid);
                    st.selected_name = st
                        .procs
                        .iter()
                        .find(|p| p.pid == pid)
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| format!("PID {pid}"));
                    end_btn.set_sensitive(true);
                    return;
                }
            }
            st.selected_pid = None;
            st.selected_name.clear();
            end_btn.set_sensitive(false);
        });
    }

    // Sort buttons
    for (btn, mode) in [
        (&sort_cpu, SortBy::Cpu),
        (&sort_mem, SortBy::Mem),
        (&sort_name, SortBy::Name),
    ] {
        let state = state.clone();
        let render = render_procs.clone();
        btn.connect_toggled(move |b| {
            if b.is_active() {
                state.borrow_mut().sort_by = mode;
                render();
            }
        });
    }

    // Search filter
    {
        let state = state.clone();
        let render = render_procs.clone();
        search.connect_search_changed(move |entry| {
            state.borrow_mut().filter = entry.text().to_string();
            render();
        });
    }

    // End process button
    {
        let state = state.clone();
        let win = window.clone();
        let footer = footer_lbl.clone();
        end_btn.connect_clicked(move |_| {
            let (pid, name) = {
                let st = state.borrow();
                (st.selected_pid, st.selected_name.clone())
            };
            if let Some(pid) = pid {
                show_end_process_dialog(&win, pid, &name, &footer);
            }
        });
    }

    // Periodic refresh (1.5s)
    let tick = {
        let state = state.clone();
        let render = render_procs.clone();
        let chart = chart_area.clone();
        let subtitle_lbl = subtitle_lbl.clone();
        let cpu_val = cpu_val.clone();
        let cpu_badge = cpu_badge.clone();
        let cpu_sub = cpu_sub.clone();
        let cpu_bar = cpu_bar.clone();
        let mem_val = mem_val.clone();
        let mem_badge = mem_badge.clone();
        let mem_sub = mem_sub.clone();
        let mem_bar = mem_bar.clone();
        let disk_val = disk_val.clone();
        let disk_badge = disk_badge.clone();
        let disk_sub = disk_sub.clone();
        let disk_bar = disk_bar.clone();
        let net_val = net_val.clone();
        let net_badge = net_badge.clone();
        let net_sub = net_sub.clone();
        let net_bar = net_bar.clone();
        let legend_cpu = legend_cpu.clone();
        let legend_mem = legend_mem.clone();

        move || {
            let cur_cpu = read_cpu_sample();
            let mem = read_meminfo();
            let disk = read_root_disk();
            let cur_net = read_net_sample();
            let temp = read_cpu_temp_c();
            let (load, uptime) = read_load_and_uptime();

            let (cpu_pct, cores, rx_rate, tx_rate) = {
                let mut st = state.borrow_mut();
                let (cpu_pct, cores) = compute_cpu_usage(&st.prev_cpu, &cur_cpu);
                let dt_sec = REFRESH_MS as f64 / 1000.0;
                let rx_rate = cur_net.rx_bytes.saturating_sub(st.prev_net.rx_bytes) as f64 / dt_sec;
                let tx_rate = cur_net.tx_bytes.saturating_sub(st.prev_net.tx_bytes) as f64 / dt_sec;

                st.procs = st.tracker.sample(cur_cpu.total.total);
                st.prev_cpu = cur_cpu;
                st.prev_net = cur_net.clone();

                if st.cpu_hist.len() >= HISTORY_LEN {
                    st.cpu_hist.pop_front();
                }
                st.cpu_hist.push_back(cpu_pct);
                if st.mem_hist.len() >= HISTORY_LEN {
                    st.mem_hist.pop_front();
                }
                st.mem_hist.push_back(mem.used_pct());
                (cpu_pct, cores, rx_rate, tx_rate)
            };

            let core_count = cores.len().max(1);
            subtitle_lbl.set_text(&format!("{core_count} threads · Load {load} · Up {uptime}"));

            cpu_val.set_text(&format!("{cpu_pct:.1}%"));
            cpu_badge.set_text(&temp.map(|t| format!("{t:.0}°C")).unwrap_or_default());
            cpu_bar.set_fraction((cpu_pct / 100.0).clamp(0.0, 1.0));
            let core_str: Vec<String> = cores.iter().map(|c| format!("{c:.0}%")).collect();
            cpu_sub.set_text(&format!("Cores: {}", core_str.join(" · ")));

            let mem_pct = mem.used_pct();
            mem_val.set_text(&format!(
                "{:.2} / {:.1} GiB",
                mem.used_kib as f64 / (1024.0 * 1024.0),
                mem.total_kib as f64 / (1024.0 * 1024.0)
            ));
            mem_badge.set_text(&format!("{mem_pct:.0}%"));
            mem_bar.set_fraction((mem_pct / 100.0).clamp(0.0, 1.0));
            mem_sub.set_text(&format!(
                "Swap: {} / {}",
                format_kib(mem.swap_used_kib),
                format_kib(mem.swap_total_kib)
            ));

            let disk_pct = disk.used_pct();
            disk_val.set_text(&format!(
                "{} / {}",
                format_gib(disk.used_bytes),
                format_gib(disk.total_bytes)
            ));
            disk_badge.set_text(&format!("{disk_pct:.0}%"));
            disk_bar.set_fraction((disk_pct / 100.0).clamp(0.0, 1.0));
            disk_sub.set_text(&format!("{} available", format_gib(disk.avail_bytes)));

            net_val.set_text(&format!("↓ {}", format_rate(rx_rate)));
            net_badge.set_text(&cur_net.iface);
            let net_frac = ((rx_rate + tx_rate) / (5.0 * 1024.0 * 1024.0)).clamp(0.0, 1.0);
            net_bar.set_fraction(net_frac);
            net_sub.set_text(&format!("↑ {}", format_rate(tx_rate)));

            legend_cpu.set_text(&format!("● CPU {cpu_pct:.1}%"));
            legend_mem.set_text(&format!("● Memory {mem_pct:.1}%"));
            chart.queue_draw();
            render();
        }
    };

    tick();
    glib::timeout_add_local(Duration::from_millis(REFRESH_MS), move || {
        tick();
        glib::ControlFlow::Continue
    });

    window.present();
}

fn main() {
    glib::set_prgname(Some("minios-monitor"));
    let app = Application::builder().build();
    app.connect_activate(build_ui);
    app.run();
}

#[cfg(test)]
mod monitor_ui_tests {
    use super::format_cmdline_bytes;

    #[test]
    fn formats_proc_cmdline() {
        assert_eq!(format_cmdline_bytes(b""), None);
        assert_eq!(
            format_cmdline_bytes(b"/usr/bin/firefox\0--profile\0/tmp/a\0"),
            Some("/usr/bin/firefox --profile /tmp/a".to_string())
        );
    }
}
