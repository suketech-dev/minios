mod archive;
mod fs_model;
mod quicklook;
mod thumb_cache;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, Entry, EventControllerKey, Picture,
    FlowBox, GestureClick, Image, Label, ListBox, Orientation, Popover, ProgressBar,
    ScrolledWindow, SearchEntry, SelectionMode, Separator, Stack, StackTransitionType,
};

use fs_model::{
    breadcrumb_segments, copy_recursive, disk_usage, format_age, format_size, read_dir_entries,
    is_image_file, safe_unique_copy_path, tab_title_for_path, FileEntry, SortDir, SortKey,
};
use archive::{compress_to_zip, extract_archive, is_archive_file};
use quicklook::QuickLookPane;
use thumb_cache::{decode_scaled_image, raw_to_texture, ThumbCache};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Grid,
    List,
}

#[derive(Clone)]
enum ClipOp {
    Copy(PathBuf),
    Cut(PathBuf),
}

#[derive(Clone)]
enum InlineAction {
    NewFolder,
    Rename(PathBuf),
}

#[derive(Clone)]
struct TabState {
    current_dir: PathBuf,
    history: Vec<PathBuf>,
    history_idx: usize,
    selected_path: Option<PathBuf>,
    filter_query: String,
}
impl TabState {
    fn new(dir: PathBuf) -> Self {
        Self { current_dir: dir.clone(), history: vec![dir], history_idx: 0, selected_path: None, filter_query: String::new() }
    }
}
struct AppState {
    tabs: Vec<TabState>,
    active_tab: usize,
    current_dir: PathBuf,
    history: Vec<PathBuf>,
    history_idx: usize,
    entries: Vec<FileEntry>,
    selected_path: Option<PathBuf>,
    view_mode: ViewMode,
    show_hidden: bool,
    sort_key: SortKey,
    sort_dir: SortDir,
    quicklook_open: bool,
    filter_query: String,
    clipboard: Option<ClipOp>,
    inline_action: Option<InlineAction>,
}
impl AppState {
    fn save_active_tab(&mut self) {
        if let Some(t) = self.tabs.get_mut(self.active_tab) {
            t.current_dir = self.current_dir.clone();
            t.history = self.history.clone();
            t.history_idx = self.history_idx;
            t.selected_path = self.selected_path.clone();
            t.filter_query = self.filter_query.clone();
        }
    }
    fn load_active_tab(&mut self) {
        if let Some(t) = self.tabs.get(self.active_tab).cloned() {
            self.current_dir = t.current_dir;
            self.history = t.history;
            self.history_idx = t.history_idx;
            self.selected_path = t.selected_path;
            self.filter_query = t.filter_query;
        }
    }
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn spawn_detached(program: &str, args: &[&str], cwd: Option<&Path>) {
    let mut cmd = Command::new(program);
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    if let Ok(mut child) = cmd.spawn() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

fn open_path(path: &Path) {
    if let Some(s) = path.to_str() {
        spawn_detached("xdg-open", &[s], path.parent());
    }
}

fn copy_text_to_clipboard(widget: &impl IsA<gtk4::Widget>, text: &str) {
    widget.clipboard().set_text(text);
}

fn main() -> glib::ExitCode {
    let app = Application::builder()
        .application_id("dev.minios.files")
        .build();
    app.connect_activate(build_ui);
    app.run()
}

fn build_ui(app: &Application) {
    myos_ui::load_css(FALLBACK_CSS);

    let start_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(home_dir);

    let state = Rc::new(RefCell::new(AppState {
        tabs: vec![TabState::new(start_dir.clone())],
        active_tab: 0,
        current_dir: start_dir.clone(),
        history: vec![start_dir.clone()],
        history_idx: 0,
        entries: Vec::new(),
        selected_path: None,
        view_mode: ViewMode::Grid,
        show_hidden: false,
        sort_key: SortKey::Name,
        sort_dir: SortDir::Asc,
        quicklook_open: false,
        filter_query: String::new(),
        clipboard: None,
        inline_action: None,
    }));
    let thumb_cache = Rc::new(RefCell::new(ThumbCache::default()));
    let reload_gen = Rc::new(Cell::new(0u64));
    let syncing_search = Rc::new(Cell::new(false));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Files")
        .default_width(980)
        .default_height(640)
        .build();
    window.add_css_class("files-window");

    let outer = GtkBox::new(Orientation::Vertical, 0);
    outer.add_css_class("files-root");

    // === Header Bar (Zen Glass Strip) ===
    let header = GtkBox::new(Orientation::Horizontal, 8);
    header.add_css_class("files-header");
    header.set_valign(Align::Center);

    let nav_box = GtkBox::new(Orientation::Horizontal, 2);
    nav_box.add_css_class("files-nav-group");

    let back_btn = Button::from_icon_name("go-previous-symbolic");
    back_btn.add_css_class("files-icon-btn");
    back_btn.set_tooltip_text(Some("Back (Alt+Left)"));

    let fwd_btn = Button::from_icon_name("go-next-symbolic");
    fwd_btn.add_css_class("files-icon-btn");
    fwd_btn.set_tooltip_text(Some("Forward (Alt+Right)"));

    let up_btn = Button::from_icon_name("go-up-symbolic");
    up_btn.add_css_class("files-icon-btn");
    up_btn.set_tooltip_text(Some("Up (Backspace)"));

    nav_box.append(&back_btn);
    nav_box.append(&fwd_btn);
    nav_box.append(&up_btn);

    // Breadcrumb bar / Direct path entry stack
    let path_stack = Stack::new();
    path_stack.set_hexpand(true);
    path_stack.set_transition_type(StackTransitionType::Crossfade);
    path_stack.set_transition_duration(120);

    let crumb_box = GtkBox::new(Orientation::Horizontal, 2);
    crumb_box.add_css_class("files-crumbs");
    let crumb_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Automatic)
        .vscrollbar_policy(gtk4::PolicyType::Never)
        .hexpand(true)
        .child(&crumb_box)
        .build();
    crumb_scroll.add_css_class("files-crumb-scroll");

    let path_entry = Entry::new();
    path_entry.add_css_class("files-path-entry");
    path_entry.set_hexpand(true);

    path_stack.add_named(&crumb_scroll, Some("crumbs"));
    path_stack.add_named(&path_entry, Some("entry"));
    path_stack.set_visible_child_name("crumbs");

    // Instant Filter
    let search_entry = SearchEntry::new();
    search_entry.add_css_class("files-search");
    search_entry.set_width_chars(16);
    search_entry.set_max_width_chars(18);
    search_entry.set_property("placeholder-text", "Filter…");

    // View Segmented Toggle (Grid | List)
    let view_seg = GtkBox::new(Orientation::Horizontal, 2);
    view_seg.add_css_class("files-seg");
    let grid_btn = Button::from_icon_name("view-grid-symbolic");
    grid_btn.add_css_class("files-seg-btn");
    grid_btn.add_css_class("active");
    grid_btn.set_tooltip_text(Some("Grid View"));

    let list_btn = Button::from_icon_name("view-list-symbolic");
    list_btn.add_css_class("files-seg-btn");
    list_btn.set_tooltip_text(Some("List View"));
    view_seg.append(&grid_btn);
    view_seg.append(&list_btn);

    let hidden_btn = Button::from_icon_name("view-reveal-symbolic");
    hidden_btn.add_css_class("files-icon-btn");
    hidden_btn.set_tooltip_text(Some("Toggle Hidden Files (Ctrl+H)"));

    let new_folder_btn = Button::from_icon_name("folder-new-symbolic");
    new_folder_btn.add_css_class("files-icon-btn");
    new_folder_btn.set_tooltip_text(Some("New Folder (Ctrl+Shift+N)"));

    header.append(&nav_box);
    header.append(&path_stack);
    let sort_btn = Button::with_label("Name ↑");
    sort_btn.add_css_class("files-sort-btn");
    sort_btn.set_tooltip_text(Some("Sort files"));
    let sort_popover = Popover::new();
    sort_popover.add_css_class("bar-sys-popover");
    sort_popover.set_has_arrow(false);
    sort_popover.set_parent(&sort_btn);

    let ql_btn = Button::from_icon_name("document-properties-symbolic");
    ql_btn.add_css_class("files-icon-btn");
    ql_btn.set_tooltip_text(Some("Quick Look (Space)"));

    header.append(&search_entry);
    header.append(&sort_btn);
    header.append(&view_seg);
    header.append(&ql_btn);
    header.append(&hidden_btn);
    header.append(&new_folder_btn);

    let tab_bar = GtkBox::new(Orientation::Horizontal, 6);
    tab_bar.add_css_class("files-tabbar");
    tab_bar.set_visible(false);

    // === Main Body: Zen Sidebar + Content Pane ===
    let body = GtkBox::new(Orientation::Horizontal, 0);
    body.set_vexpand(true);

    let sidebar = GtkBox::new(Orientation::Vertical, 2);
    sidebar.add_css_class("files-sidebar");
    sidebar.set_size_request(204, -1);
    sidebar.set_hexpand(false);

    let fav_hdr = Label::new(Some("FAVORITES"));
    fav_hdr.add_css_class("files-side-hdr");
    fav_hdr.set_xalign(0.0);
    sidebar.append(&fav_hdr);

    let home = home_dir();
    let mut places: Vec<(&str, &str, PathBuf)> = vec![
        ("Home", "user-home-symbolic", home.clone()),
        ("Desktop", "user-desktop-symbolic", home.join("Desktop")),
        ("Downloads", "folder-download-symbolic", home.join("Downloads")),
        ("Documents", "folder-documents-symbolic", home.join("Documents")),
        ("Pictures", "folder-pictures-symbolic", home.join("Pictures")),
    ];
    let myos_dir = home.join("myos");
    if myos_dir.is_dir() {
        places.push(("MiniOS", "folder-templates-symbolic", myos_dir));
    }

    let side_buttons: Rc<RefCell<Vec<(Button, PathBuf)>>> = Rc::new(RefCell::new(Vec::new()));
    let add_side_btn = |container: &GtkBox, label: &str, icon: &str, path: PathBuf| -> Button {
        let btn = Button::new();
        btn.add_css_class("files-side-item");
        let row = GtkBox::new(Orientation::Horizontal, 9);
        let img = Image::from_icon_name(icon);
        img.set_pixel_size(15);
        let lbl = Label::new(Some(label));
        lbl.set_xalign(0.0);
        lbl.set_hexpand(true);
        row.append(&img);
        row.append(&lbl);
        btn.set_child(Some(&row));
        container.append(&btn);
        side_buttons.borrow_mut().push((btn.clone(), path));
        btn
    };

    for (label, icon, path) in places {
        if path.is_dir() {
            add_side_btn(&sidebar, label, icon, path);
        }
    }

    let sys_hdr = Label::new(Some("SYSTEM"));
    sys_hdr.add_css_class("files-side-hdr");
    sys_hdr.set_xalign(0.0);
    sys_hdr.set_margin_top(10);
    sidebar.append(&sys_hdr);

    let trash_dir = home.join(".local/share/Trash/files");
    if trash_dir.is_dir() {
        add_side_btn(&sidebar, "Trash", "user-trash-symbolic", trash_dir);
    }
    add_side_btn(&sidebar, "Disk (/)", "drive-harddisk-symbolic", PathBuf::from("/"));

    let side_spacer = GtkBox::new(Orientation::Vertical, 0);
    side_spacer.set_vexpand(true);
    sidebar.append(&side_spacer);

    // Compact Storage Card in Sidebar
    let storage_card = GtkBox::new(Orientation::Vertical, 5);
    storage_card.add_css_class("files-storage-card");
    let st_title = Label::new(Some("STORAGE"));
    st_title.add_css_class("files-side-hdr");
    st_title.set_xalign(0.0);
    let st_val = Label::new(Some("-- / --"));
    st_val.add_css_class("files-storage-val");
    st_val.set_xalign(0.0);
    let st_bar = ProgressBar::new();
    st_bar.add_css_class("files-storage-bar");
    storage_card.append(&st_title);
    storage_card.append(&st_val);
    storage_card.append(&st_bar);
    sidebar.append(&storage_card);

    let side_sep = Separator::new(Orientation::Vertical);
    side_sep.add_css_class("files-divider");

    // === Content Column ===
    let content_col = GtkBox::new(Orientation::Vertical, 0);
    content_col.set_hexpand(true);
    content_col.set_vexpand(true);
    content_col.add_css_class("files-content-col");

    // Inline Action Bar (New Folder / Rename)
    let inline_bar = GtkBox::new(Orientation::Horizontal, 8);
    inline_bar.add_css_class("files-inline-bar");
    inline_bar.set_visible(false);
    let inline_lbl = Label::new(Some("New Folder"));
    inline_lbl.add_css_class("files-inline-lbl");
    let inline_entry = Entry::new();
    inline_entry.add_css_class("files-path-entry");
    inline_entry.set_hexpand(true);
    let inline_ok = Button::with_label("Save");
    inline_ok.add_css_class("files-pill-primary");
    let inline_cancel = Button::with_label("Cancel");
    inline_cancel.add_css_class("files-pill-btn");
    inline_bar.append(&inline_lbl);
    inline_bar.append(&inline_entry);
    inline_bar.append(&inline_ok);
    inline_bar.append(&inline_cancel);

    // View Stack (Grid | List | Empty/Error)
    let view_stack = Stack::new();
    view_stack.set_hexpand(true);
    view_stack.set_vexpand(true);

    let flow_box = FlowBox::new();
    flow_box.add_css_class("files-grid");
    flow_box.set_valign(Align::Start);
    flow_box.set_halign(Align::Start);
    flow_box.set_max_children_per_line(8);
    flow_box.set_min_children_per_line(3);
    flow_box.set_row_spacing(10);
    flow_box.set_column_spacing(10);
    flow_box.set_homogeneous(true);
    flow_box.set_selection_mode(SelectionMode::Single);

    let grid_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .hexpand(true)
        .vexpand(true)
        .child(&flow_box)
        .build();

    let list_box = ListBox::new();
    list_box.add_css_class("files-list");
    list_box.set_selection_mode(SelectionMode::Single);
    let list_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .hexpand(true)
        .vexpand(true)
        .child(&list_box)
        .build();

    let empty_lbl = Label::new(Some("Folder is empty"));
    empty_lbl.add_css_class("files-empty-lbl");
    empty_lbl.set_halign(Align::Center);
    empty_lbl.set_valign(Align::Center);

    view_stack.add_named(&grid_scroll, Some("grid"));
    view_stack.add_named(&list_scroll, Some("list"));
    view_stack.add_named(&empty_lbl, Some("empty"));

    // Minimal Status Bar
    let status_bar = GtkBox::new(Orientation::Horizontal, 10);
    status_bar.add_css_class("files-statusbar");
    let status_left = Label::new(Some("Loading…"));
    status_left.add_css_class("files-status-text");
    status_left.set_xalign(0.0);
    status_left.set_hexpand(true);
    let status_right = Label::new(Some(""));
    status_right.add_css_class("files-status-muted");
    status_right.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    status_bar.append(&status_left);
    status_bar.append(&status_right);

    let op_bar = GtkBox::new(Orientation::Horizontal, 8);
    op_bar.add_css_class("files-op-bar");
    op_bar.set_visible(false);
    let op_lbl = Label::new(Some("Working…"));
    op_lbl.add_css_class("files-inline-lbl");
    let op_prog = ProgressBar::new();
    op_prog.add_css_class("files-storage-bar");
    op_prog.set_hexpand(true);
    op_prog.set_valign(Align::Center);
    op_bar.append(&op_lbl);
    op_bar.append(&op_prog);

    content_col.append(&inline_bar);
    content_col.append(&view_stack);
    content_col.append(&op_bar);
    content_col.append(&status_bar);

    let ql_pane = QuickLookPane::new();
    body.append(&sidebar);
    body.append(&side_sep);
    body.append(&content_col);
    body.append(&ql_pane.sep);
    body.append(&ql_pane.root);

    outer.append(&header);
    outer.append(&tab_bar);
    outer.append(&body);
    window.set_child(Some(&outer));

    // Shared Context Menu Popover
    let ctx_popover = Popover::new();
    ctx_popover.add_css_class("bar-sys-popover");
    ctx_popover.set_has_arrow(false);
    ctx_popover.set_parent(&content_col);

    let reload_fn: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let tabbar_fn: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));

    let refresh_ql: Rc<dyn Fn()> = {
        let st = Rc::clone(&state);
        let qp = ql_pane.clone();
        let qb = ql_btn.clone();
        Rc::new(move || {
            let (open, entry) = {
                let s = st.borrow();
                let e = s.selected_path.as_ref().and_then(|p| s.entries.iter().find(|x| &x.path == p).cloned());
                (s.quicklook_open, e)
            };
            if open { qb.add_css_class("active"); } else { qb.remove_css_class("active"); }
            qp.update(open, entry);
        })
    };

    // Navigate helper
    let navigate_to: Rc<dyn Fn(PathBuf, bool)> = {
        let st = Rc::clone(&state);
        let rf = Rc::clone(&reload_fn);
        let tf_nav = Rc::clone(&tabbar_fn);
        Rc::new(move |dir: PathBuf, push_history: bool| {
            if !dir.is_dir() {
                return;
            }
            {
                let mut s = st.borrow_mut();
                if push_history && s.current_dir != dir {
                    let next_idx = s.history_idx + 1;
                    s.history.truncate(next_idx);
                    s.history.push(dir.clone());
                    s.history_idx = s.history.len().saturating_sub(1);
                }
                s.current_dir = dir;
                s.selected_path = None;
                s.save_active_tab();
            }
            if let Some(t) = tf_nav.borrow().as_ref() { t(); }
            if let Some(f) = rf.borrow().as_ref() {
                f();
            }
        })
    };

    let open_new_tab: Rc<dyn Fn(PathBuf)> = {
        let st = Rc::clone(&state); let rf = Rc::clone(&reload_fn); let tf = Rc::clone(&tabbar_fn);
        let se = search_entry.clone(); let ss = Rc::clone(&syncing_search);
        Rc::new(move |dir: PathBuf| {
            if !dir.is_dir() { return; }
            { let mut s = st.borrow_mut(); s.save_active_tab(); s.tabs.push(TabState::new(dir)); s.active_tab = s.tabs.len() - 1; s.load_active_tab(); }
            ss.set(true); se.set_text(""); ss.set(false);
            if let Some(t) = tf.borrow().as_ref() { t(); }
            if let Some(f) = rf.borrow().as_ref() { f(); }
        })
    };
    let close_tab: Rc<dyn Fn(usize)> = {
        let st = Rc::clone(&state); let rf = Rc::clone(&reload_fn); let tf = Rc::clone(&tabbar_fn);
        let se = search_entry.clone(); let ss = Rc::clone(&syncing_search);
        Rc::new(move |idx: usize| {
            let q = {
                let mut s = st.borrow_mut();
                if s.tabs.len() <= 1 || idx >= s.tabs.len() { return; }
                s.save_active_tab(); s.tabs.remove(idx);
                if s.active_tab >= s.tabs.len() { s.active_tab = s.tabs.len() - 1; }
                else if idx < s.active_tab { s.active_tab -= 1; }
                s.load_active_tab(); s.filter_query.clone()
            };
            ss.set(true); se.set_text(&q); ss.set(false);
            if let Some(t) = tf.borrow().as_ref() { t(); }
            if let Some(f) = rf.borrow().as_ref() { f(); }
        })
    };
    let rebuild_tabbar: Rc<dyn Fn()> = {
        let st = Rc::clone(&state); let tb = tab_bar.clone(); let rf = Rc::clone(&reload_fn);
        let tf = Rc::clone(&tabbar_fn); let ont = Rc::clone(&open_new_tab); let ct = Rc::clone(&close_tab);
        let se = search_entry.clone(); let ss = Rc::clone(&syncing_search);
        Rc::new(move || {
            while let Some(c) = tb.first_child() { tb.remove(&c); }
            let (titles, active) = {
                let s = st.borrow(); let h = home_dir();
                (s.tabs.iter().map(|t| tab_title_for_path(&t.current_dir, &h)).collect::<Vec<_>>(), s.active_tab)
            };
            if titles.len() <= 1 { tb.set_visible(false); return; }
            tb.set_visible(true);
            for (i, title) in titles.iter().enumerate() {
                let pill = GtkBox::new(Orientation::Horizontal, 4);
                pill.add_css_class("files-tab-pill");
                if i == active { pill.add_css_class("active"); }
                let b = Button::with_label(title); b.add_css_class("files-tab-btn");
                let (st_c, rf_c, tf_c, se_c, ss_c) = (Rc::clone(&st), Rc::clone(&rf), Rc::clone(&tf), se.clone(), Rc::clone(&ss));
                b.connect_clicked(move |_| {
                    let q = { let mut s = st_c.borrow_mut(); if s.active_tab == i { return; } s.save_active_tab(); s.active_tab = i; s.load_active_tab(); s.filter_query.clone() };
                    ss_c.set(true); se_c.set_text(&q); ss_c.set(false);
                    if let Some(t) = tf_c.borrow().as_ref() { t(); }
                    if let Some(f) = rf_c.borrow().as_ref() { f(); }
                });
                let cb = Button::from_icon_name("window-close-symbolic"); cb.add_css_class("files-tab-close");
                let ct_c = Rc::clone(&ct); cb.connect_clicked(move |_| ct_c(i));
                pill.append(&b); pill.append(&cb); tb.append(&pill);
            }
            let add_b = Button::from_icon_name("tab-new-symbolic"); add_b.add_css_class("files-tab-add");
            let (st_c, ont_c) = (Rc::clone(&st), Rc::clone(&ont));
            add_b.connect_clicked(move |_| { let d = st_c.borrow().current_dir.clone(); ont_c(d); });
            tb.append(&add_b);
        })
    };
    *tabbar_fn.borrow_mut() = Some(Rc::clone(&rebuild_tabbar));

    // Context menu builder
    let show_context_menu: Rc<dyn Fn(f64, f64, Option<FileEntry>)> = {
        let pop = ctx_popover.clone();
        let st = Rc::clone(&state);
        let nav = Rc::clone(&navigate_to);
        let ont_ctx = Rc::clone(&open_new_tab);
        let rql_ctx = Rc::clone(&refresh_ql);
        let rf = Rc::clone(&reload_fn);
        let il_bar = inline_bar.clone();
        let il_lbl = inline_lbl.clone();
        let il_ent = inline_entry.clone();
        let st_r = status_right.clone();
        let op_b = op_bar.clone();
        let op_l = op_lbl.clone();
        let op_p = op_prog.clone();
        let cc = content_col.clone();

        Rc::new(move |x: f64, y: f64, target: Option<FileEntry>| {
            let menu = GtkBox::new(Orientation::Vertical, 2);
            menu.add_css_class("bar-pop-body");
            menu.set_width_request(196);

            let add_item = |label: &str, icon: &str, danger: bool| -> Button {
                let b = Button::new();
                b.add_css_class("bar-pop-row");
                if danger {
                    b.add_css_class("files-ctx-danger");
                }
                let r = GtkBox::new(Orientation::Horizontal, 8);
                let im = Image::from_icon_name(icon);
                im.set_pixel_size(14);
                let lb = Label::new(Some(label));
                lb.set_xalign(0.0);
                lb.set_hexpand(true);
                r.append(&im);
                r.append(&lb);
                b.set_child(Some(&r));
                menu.append(&b);
                b
            };

            if let Some(entry) = target {
                let open_b = add_item("Open", "document-open-symbolic", false);
                let p_open = entry.path.clone();
                let is_dir = entry.is_dir;
                let pop_c = pop.clone();
                let nav_c = Rc::clone(&nav);
                open_b.connect_clicked(move |_| {
                    pop_c.popdown();
                    if is_dir {
                        nav_c(p_open.clone(), true);
                    } else {
                        open_path(&p_open);
                    }
                });

                if entry.is_dir {
                    let tab_b = add_item("Open in New Tab", "tab-new-symbolic", false);
                    let (p_t, pop_c, ont_c) = (entry.path.clone(), pop.clone(), Rc::clone(&ont_ctx));
                    tab_b.connect_clicked(move |_| { pop_c.popdown(); ont_c(p_t.clone()); });
                    let term_b = add_item("Open in Terminal", "utilities-terminal-symbolic", false);
                    let p_term = entry.path.clone();
                    let pop_c = pop.clone();
                    term_b.connect_clicked(move |_| {
                        pop_c.popdown();
                        spawn_detached("foot", &[], Some(&p_term));
                    });
                }

                let ql_i = add_item("Quick Look", "document-properties-symbolic", false);
                let (p_q, st_q, pop_q, rql_q) = (entry.path.clone(), Rc::clone(&st), pop.clone(), Rc::clone(&rql_ctx));
                ql_i.connect_clicked(move |_| { pop_q.popdown(); { let mut s = st_q.borrow_mut(); s.selected_path = Some(p_q.clone()); s.quicklook_open = true; } rql_q(); });
                let copy_b = add_item("Copy", "edit-copy-symbolic", false);
                let p_copy = entry.path.clone();
                let st_c = Rc::clone(&st);
                let pop_c = pop.clone();
                let sr_c = st_r.clone();
                copy_b.connect_clicked(move |_| {
                    pop_c.popdown();
                    st_c.borrow_mut().clipboard = Some(ClipOp::Copy(p_copy.clone()));
                    sr_c.set_text("Copied to clipboard");
                });

                let cut_b = add_item("Cut", "edit-cut-symbolic", false);
                let p_cut = entry.path.clone();
                let st_c = Rc::clone(&st);
                let pop_c = pop.clone();
                let sr_c = st_r.clone();
                cut_b.connect_clicked(move |_| {
                    pop_c.popdown();
                    st_c.borrow_mut().clipboard = Some(ClipOp::Cut(p_cut.clone()));
                    sr_c.set_text("Ready to move");
                });

                let ren_b = add_item("Rename", "document-edit-symbolic", false);
                let p_ren = entry.path.clone();
                let n_ren = entry.name.clone();
                let st_c = Rc::clone(&st);
                let pop_c = pop.clone();
                let ib = il_bar.clone();
                let il = il_lbl.clone();
                let ie = il_ent.clone();
                ren_b.connect_clicked(move |_| {
                    pop_c.popdown();
                    st_c.borrow_mut().inline_action = Some(InlineAction::Rename(p_ren.clone()));
                    il.set_text("Rename");
                    ie.set_text(&n_ren);
                    ib.set_visible(true);
                    ie.grab_focus();
                });

                if !entry.is_dir && is_archive_file(&entry.name) {
                    let ex_b = add_item("Extract Here", "package-x-generic-symbolic", false);
                    let (p_ex, cur_d, pop_c, rf_c, sr_c) = (entry.path.clone(), st.borrow().current_dir.clone(), pop.clone(), Rc::clone(&rf), st_r.clone());
                    let (ob, ol, opw) = (op_b.clone(), op_l.clone(), op_p.clone());
                    ex_b.connect_clicked(move |_| {
                        pop_c.popdown();
                        ol.set_text("Extracting…"); ob.set_visible(true); opw.pulse();
                        let (p2, d2, sr2, rf2, ob2, op2) = (p_ex.clone(), cur_d.clone(), sr_c.clone(), Rc::clone(&rf_c), ob.clone(), opw.clone());
                        glib::spawn_future_local(async move {
                            let tid = glib::timeout_add_local(std::time::Duration::from_millis(120), move || { op2.pulse(); glib::ControlFlow::Continue });
                            let res = gio::spawn_blocking(move || extract_archive(&p2, &d2)).await;
                            tid.remove(); ob2.set_visible(false);
                            match res {
                                Ok(Ok(_)) => { sr2.set_text("Extracted"); if let Some(r) = rf2.borrow().as_ref() { r(); } }
                                Ok(Err(e)) => sr2.set_text(&format!("Extract failed: {e}")),
                                Err(_) => sr2.set_text("Extract failed"),
                            }
                        });
                    });
                }
                let zip_b = add_item("Compress to .zip", "package-x-generic-symbolic", false);
                let (p_zp, pop_c, rf_c, sr_c) = (entry.path.clone(), pop.clone(), Rc::clone(&rf), st_r.clone());
                let (ob, ol, opw) = (op_b.clone(), op_l.clone(), op_p.clone());
                zip_b.connect_clicked(move |_| {
                    pop_c.popdown();
                    ol.set_text("Compressing…"); ob.set_visible(true); opw.pulse();
                    let (p2, sr2, rf2, ob2, op2) = (p_zp.clone(), sr_c.clone(), Rc::clone(&rf_c), ob.clone(), opw.clone());
                    glib::spawn_future_local(async move {
                        let tid = glib::timeout_add_local(std::time::Duration::from_millis(120), move || { op2.pulse(); glib::ControlFlow::Continue });
                        let res = gio::spawn_blocking(move || compress_to_zip(&p2)).await;
                        tid.remove(); ob2.set_visible(false);
                        match res {
                            Ok(Ok(_)) => { sr2.set_text("Archive created"); if let Some(r) = rf2.borrow().as_ref() { r(); } }
                            Ok(Err(e)) => sr2.set_text(&format!("Zip failed: {e}")),
                            Err(_) => sr2.set_text("Zip failed"),
                        }
                    });
                });
                let path_b = add_item("Copy Path", "insert-link-symbolic", false);
                let p_str = entry.path.to_string_lossy().to_string();
                let pop_c = pop.clone();
                let cc_c = cc.clone();
                let sr_c = st_r.clone();
                path_b.connect_clicked(move |_| {
                    pop_c.popdown();
                    copy_text_to_clipboard(&cc_c, &p_str);
                    sr_c.set_text("Path copied");
                });

                let trash_b = add_item("Move to Trash", "user-trash-symbolic", true);
                let p_tr = entry.path.clone();
                let pop_c = pop.clone();
                let rf_c = Rc::clone(&rf);
                let sr_c = st_r.clone();
                trash_b.connect_clicked(move |_| {
                    pop_c.popdown();
                    let f = gio::File::for_path(&p_tr);
                    match f.trash(gio::Cancellable::NONE) {
                        Ok(()) => {
                            sr_c.set_text("Moved to Trash");
                            if let Some(r) = rf_c.borrow().as_ref() {
                                r();
                            }
                        }
                        Err(e) => sr_c.set_text(&format!("Trash failed: {e}")),
                    }
                });
            } else {
                let nf_b = add_item("New Folder", "folder-new-symbolic", false);
                let st_c = Rc::clone(&st);
                let pop_c = pop.clone();
                let ib = il_bar.clone();
                let il = il_lbl.clone();
                let ie = il_ent.clone();
                nf_b.connect_clicked(move |_| {
                    pop_c.popdown();
                    st_c.borrow_mut().inline_action = Some(InlineAction::NewFolder);
                    il.set_text("New Folder");
                    ie.set_text("");
                    ib.set_visible(true);
                    ie.grab_focus();
                });

                if st.borrow().clipboard.is_some() {
                    let paste_b = add_item("Paste Here", "edit-paste-symbolic", false);
                    let st_c = Rc::clone(&st);
                    let pop_c = pop.clone();
                    let rf_c = Rc::clone(&rf);
                    let sr_c = st_r.clone();
                    paste_b.connect_clicked(move |_| {
                        pop_c.popdown();
                        let (op, dst_dir) = {
                            let s = st_c.borrow();
                            (s.clipboard.clone(), s.current_dir.clone())
                        };
                        if let Some(op) = op {
                            let sr2 = sr_c.clone();
                            let rf2 = Rc::clone(&rf_c);
                            let st2 = Rc::clone(&st_c);
                            glib::spawn_future_local(async move {
                                let res = gio::spawn_blocking(move || match op {
                                    ClipOp::Copy(src) => {
                                        let name = src
                                            .file_name()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or("item");
                                        let dst = safe_unique_copy_path(&dst_dir, name);
                                        copy_recursive(&src, &dst).map(|()| false)
                                    }
                                    ClipOp::Cut(src) => {
                                        let name = src
                                            .file_name()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or("item");
                                        let dst = safe_unique_copy_path(&dst_dir, name);
                                        std::fs::rename(&src, &dst)
                                            .or_else(|_| {
                                                copy_recursive(&src, &dst).and_then(|()| {
                                                    if src.is_dir() {
                                                        std::fs::remove_dir_all(&src)
                                                            .map_err(|e| e.to_string())
                                                    } else {
                                                        std::fs::remove_file(&src)
                                                            .map_err(|e| e.to_string())
                                                    }
                                                })
                                            })
                                            .map(|()| true)
                                            .map_err(|e| e.to_string())
                                    }
                                })
                                .await;
                                match res {
                                    Ok(Ok(clear_clip)) => {
                                        if clear_clip {
                                            st2.borrow_mut().clipboard = None;
                                        }
                                        sr2.set_text("Done");
                                        if let Some(r) = rf2.borrow().as_ref() {
                                            r();
                                        }
                                    }
                                    Ok(Err(e)) => sr2.set_text(&format!("Paste failed: {e}")),
                                    Err(_) => sr2.set_text("Paste failed"),
                                }
                            });
                        }
                    });
                }

                let term_b = add_item("Open Terminal Here", "utilities-terminal-symbolic", false);
                let cur_dir = st.borrow().current_dir.clone();
                let pop_c = pop.clone();
                term_b.connect_clicked(move |_| {
                    pop_c.popdown();
                    spawn_detached("foot", &[], Some(&cur_dir));
                });

                let ref_b = add_item("Refresh", "view-refresh-symbolic", false);
                let pop_c = pop.clone();
                let rf_c = Rc::clone(&rf);
                ref_b.connect_clicked(move |_| {
                    pop_c.popdown();
                    if let Some(r) = rf_c.borrow().as_ref() {
                        r();
                    }
                });
            }

            pop.set_child(Some(&menu));
            pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            pop.popup();
        })
    };

    // Main reload closure
    let reload: Rc<dyn Fn()> = {
        let st = Rc::clone(&state);
        let rg = Rc::clone(&reload_gen);
        let tc = Rc::clone(&thumb_cache);
        let sort_b = sort_btn.clone();
        let rql = Rc::clone(&refresh_ql);
        let cb = crumb_box.clone();
        let pe = path_entry.clone();
        let fb = flow_box.clone();
        let lb = list_box.clone();
        let vs = view_stack.clone();
        let el = empty_lbl.clone();
        let sl = status_left.clone();
        let sr = status_right.clone();
        let bb = back_btn.clone();
        let fwb = fwd_btn.clone();
        let ub = up_btn.clone();
        let sb_list = Rc::clone(&side_buttons);
        let stv = st_val.clone();
        let stb = st_bar.clone();
        let nav = Rc::clone(&navigate_to);
        let ctx_fn = Rc::clone(&show_context_menu);
        let win_c = window.clone();

        Rc::new(move || {
            let my_gen = rg.get().wrapping_add(1);
            rg.set(my_gen);
            let (dir, show_hidden, sort_key, sort_dir, filter_query, view_mode, can_back, can_fwd) = {
                let s = st.borrow();
                (
                    s.current_dir.clone(),
                    s.show_hidden,
                    s.sort_key,
                    s.sort_dir,
                    s.filter_query.clone(),
                    s.view_mode,
                    s.history_idx > 0,
                    s.history_idx + 1 < s.history.len(),
                )
            };
            sort_b.set_label(&format!("{} {}", sort_key.label(), sort_dir.arrow()));

            bb.set_sensitive(can_back);
            fwb.set_sensitive(can_fwd);
            ub.set_sensitive(dir.parent().is_some());
            pe.set_text(&dir.to_string_lossy());

            let title_name = dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Files");
            win_c.set_title(Some(&format!("{title_name} — Files")));

            // Highlight active sidebar item
            for (btn, p) in sb_list.borrow().iter() {
                if *p == dir {
                    btn.add_css_class("active");
                } else {
                    btn.remove_css_class("active");
                }
            }

            // Rebuild breadcrumbs
            while let Some(c) = cb.first_child() {
                cb.remove(&c);
            }
            let segs = breadcrumb_segments(&dir, &home_dir());
            let last_i = segs.len().saturating_sub(1);
            for (i, (label, seg_path)) in segs.into_iter().enumerate() {
                if i > 0 {
                    let sep = Label::new(Some("›"));
                    sep.add_css_class("files-crumb-sep");
                    cb.append(&sep);
                }
                let btn = Button::with_label(&label);
                btn.add_css_class("files-crumb-btn");
                if i == last_i {
                    btn.add_css_class("active");
                }
                let nav_c = Rc::clone(&nav);
                btn.connect_clicked(move |_| nav_c(seg_path.clone(), true));
                cb.append(&btn);
            }

            let st_c = Rc::clone(&st);
            let rg_c = Rc::clone(&rg);
            let tc_c = Rc::clone(&tc);
            let rql_c = Rc::clone(&rql);
            let fb_c = fb.clone();
            let lb_c = lb.clone();
            let vs_c = vs.clone();
            let el_c = el.clone();
            let sl_c = sl.clone();
            let sr_c = sr.clone();
            let stv_c = stv.clone();
            let stb_c = stb.clone();
            let nav_c = Rc::clone(&nav);
            let ctx_c = Rc::clone(&ctx_fn);

            glib::spawn_future_local(async move {
                let dir_bg = dir.clone();
                let q_bg = filter_query.clone();
                let res = gio::spawn_blocking(move || {
                    let entries = read_dir_entries(&dir_bg, show_hidden, sort_key, sort_dir, &q_bg);
                    let usage = disk_usage(&dir_bg);
                    (entries, usage)
                })
                .await;

                if rg_c.get() != my_gen { return; }

                while let Some(c) = fb_c.first_child() {
                    fb_c.remove(&c);
                }
                while let Some(c) = lb_c.first_child() {
                    lb_c.remove(&c);
                }

                let Ok((entries_res, usage)) = res else {
                    el_c.set_text("Failed to read directory");
                    vs_c.set_visible_child_name("empty");
                    return;
                };

                if let Some((used, total)) = usage {
                    let frac = (used as f64 / total as f64).clamp(0.0, 1.0);
                    stb_c.set_fraction(frac);
                    stv_c.set_text(&format!("{} / {}", format_size(used), format_size(total)));
                }

                match entries_res {
                    Err(err) => {
                        el_c.set_text(&err);
                        vs_c.set_visible_child_name("empty");
                        sl_c.set_text("Error");
                    }
                    Ok(entries) => {
                        let count = entries.len();
                        let total_bytes: u64 = entries.iter().map(|e| e.size).sum();
                        let free_str = usage
                            .map(|(u, t)| format!("  ·  {} free", format_size(t.saturating_sub(u))))
                            .unwrap_or_default();
                        sl_c.set_text(&format!(
                            "{count} item{}  ·  {}{free_str}",
                            if count == 1 { "" } else { "s" },
                            format_size(total_bytes)
                        ));
                        st_c.borrow_mut().entries = entries.clone();

                        if entries.is_empty() {
                            el_c.set_text(if filter_query.is_empty() {
                                "Folder is empty"
                            } else {
                                "No matching files"
                            });
                            vs_c.set_visible_child_name("empty");
                            rql_c();
                            return;
                        }

                        match view_mode {
                            ViewMode::Grid => {
                                for entry in &entries {
                                    let tile = GtkBox::new(Orientation::Vertical, 6);
                                    tile.add_css_class("files-tile");
                                    tile.set_size_request(112, 94);
                                    tile.set_halign(Align::Center);
                                    tile.set_valign(Align::Center);

                                    let img = GtkBox::new(Orientation::Vertical, 0);
                                    img.set_size_request(76, 52);
                                    img.set_halign(Align::Center);
                                    img.set_valign(Align::Center);
                                    if !entry.is_dir && is_image_file(&entry.name) {
                                        if let Some(tex) = tc_c.borrow().get(&entry.path, entry.modified_secs) {
                                            let pic = Picture::for_paintable(&tex);
                                            pic.set_size_request(72, 46);
                                            img.add_css_class("files-thumb-frame"); img.append(&pic);
                                        } else {
                                            let ph = Image::from_icon_name(entry.icon_name); ph.set_pixel_size(44); img.append(&ph);
                                            let (p_bg, mt, slot_c, rg_t, tc_t) = (entry.path.clone(), entry.modified_secs, img.clone(), Rc::clone(&rg_c), Rc::clone(&tc_c));
                                            glib::spawn_future_local(async move {
                                                let res = gio::spawn_blocking(move || decode_scaled_image(&p_bg, 72, 46).map(|r| (p_bg, r))).await;
                                                if rg_t.get() != my_gen { return; }
                                                if let Ok(Some((op, raw))) = res {
                                                    let tex = raw_to_texture(&raw);
                                                    tc_t.borrow_mut().insert(op, mt, tex.clone());
                                                    while let Some(c) = slot_c.first_child() { slot_c.remove(&c); }
                                                    let pic = Picture::for_paintable(&tex);
                                                    pic.set_size_request(72, 46);
                                                    slot_c.add_css_class("files-thumb-frame"); slot_c.append(&pic);
                                                }
                                            });
                                        }
                                    } else {
                                        let ic = Image::from_icon_name(entry.icon_name); ic.set_pixel_size(44);
                                        if entry.is_hidden { ic.set_opacity(0.6); }
                                        img.append(&ic);
                                    }

                                    let lbl = Label::new(Some(&entry.name));
                                    lbl.add_css_class("files-tile-name");
                                    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                    lbl.set_max_width_chars(14);
                                    lbl.set_lines(2);
                                    lbl.set_wrap(true);
                                    lbl.set_justify(gtk4::Justification::Center);

                                    tile.append(&img);
                                    tile.append(&lbl);

                                    // Double-click to open & right-click context menu
                                    let click = GestureClick::new();
                                    click.set_button(0);
                                    let e_cl = entry.clone();
                                    let st_cl = Rc::clone(&st_c);
                                    let nav_cl = Rc::clone(&nav_c);
                                    let ctx_cl = Rc::clone(&ctx_c);
                                    let sr_cl = sr_c.clone();
                                    let tile_w = tile.clone();
                                    click.connect_pressed(move |g, n_press, x, y| {
                                        let btn_num = g.current_button();
                                        st_cl.borrow_mut().selected_path = Some(e_cl.path.clone());
                                        sr_cl.set_text(&e_cl.name);
                                        if btn_num == 3 {
                                            if let Some((cx, cy)) =
                                                tile_w.translate_coordinates(&tile_w.parent().and_then(|p| p.parent()).and_then(|p| p.parent()).unwrap_or_else(|| tile_w.clone().upcast()), x, y)
                                            {
                                                ctx_cl(cx, cy, Some(e_cl.clone()));
                                            } else {
                                                ctx_cl(x, y, Some(e_cl.clone()));
                                            }
                                        } else if btn_num == 1 && n_press == 2 {
                                            if e_cl.is_dir {
                                                nav_cl(e_cl.path.clone(), true);
                                            } else {
                                                open_path(&e_cl.path);
                                            }
                                        }
                                    });
                                    tile.add_controller(click);
                                    fb_c.insert(&tile, -1);
                                }
                                vs_c.set_visible_child_name("grid");
                            }
                            ViewMode::List => {
                                for entry in &entries {
                                    let row = GtkBox::new(Orientation::Horizontal, 10);
                                    row.add_css_class("files-list-row");
                                    let img = Image::from_icon_name(entry.icon_name);
                                    img.set_pixel_size(20);
                                    let name_l = Label::new(Some(&entry.name));
                                    name_l.add_css_class("files-list-name");
                                    name_l.set_xalign(0.0);
                                    name_l.set_hexpand(true);
                                    name_l.set_ellipsize(gtk4::pango::EllipsizeMode::End);

                                    let size_str = if entry.is_dir {
                                        "—".to_string()
                                    } else {
                                        format_size(entry.size)
                                    };
                                    let size_l = Label::new(Some(&size_str));
                                    size_l.add_css_class("files-list-meta");
                                    size_l.set_width_chars(9);
                                    size_l.set_xalign(1.0);

                                    let age_l = Label::new(Some(&format_age(entry.modified_secs)));
                                    age_l.add_css_class("files-list-meta");
                                    age_l.set_width_chars(9);
                                    age_l.set_xalign(1.0);

                                    row.append(&img);
                                    row.append(&name_l);
                                    row.append(&size_l);
                                    row.append(&age_l);

                                    let click = GestureClick::new();
                                    click.set_button(0);
                                    let e_cl = entry.clone();
                                    let st_cl = Rc::clone(&st_c);
                                    let nav_cl = Rc::clone(&nav_c);
                                    let ctx_cl = Rc::clone(&ctx_c);
                                    let sr_cl = sr_c.clone();
                                    click.connect_pressed(move |g, n_press, x, y| {
                                        let btn_num = g.current_button();
                                        st_cl.borrow_mut().selected_path = Some(e_cl.path.clone());
                                        sr_cl.set_text(&e_cl.name);
                                        if btn_num == 3 {
                                            ctx_cl(x, y, Some(e_cl.clone()));
                                        } else if btn_num == 1 && n_press == 2 {
                                            if e_cl.is_dir {
                                                nav_cl(e_cl.path.clone(), true);
                                            } else {
                                                open_path(&e_cl.path);
                                            }
                                        }
                                    });
                                    row.add_controller(click);
                                    lb_c.append(&row);
                                }
                                vs_c.set_visible_child_name("list");
                            }
                        }
                        rql_c();
                    }
                }
            });
        })
    };
    *reload_fn.borrow_mut() = Some(Rc::clone(&reload));

    // Selection tracking on FlowBox & ListBox
    {
        let st = Rc::clone(&state);
        let sr = status_right.clone();
        let rql_sel = Rc::clone(&refresh_ql);
        flow_box.connect_selected_children_changed(move |fb| {
            if let Some(child) = fb.selected_children().first() {
                let idx = child.index() as usize;
                let s = st.borrow();
                if let Some(e) = s.entries.get(idx) {
                    let name = e.name.clone();
                    let path = e.path.clone();
                    drop(s);
                    st.borrow_mut().selected_path = Some(path);
                    sr.set_text(&name);
                    rql_sel();
                }
            }
        });
    }
    {
        let st = Rc::clone(&state);
        let sr = status_right.clone();
        let rql_sel = Rc::clone(&refresh_ql);
        list_box.connect_row_selected(move |_, row| {
            if let Some(r) = row {
                let idx = r.index() as usize;
                let s = st.borrow();
                if let Some(e) = s.entries.get(idx) {
                    let name = e.name.clone();
                    let path = e.path.clone();
                    drop(s);
                    st.borrow_mut().selected_path = Some(path);
                    sr.set_text(&name);
                    rql_sel();
                }
            }
        });
    }

    // Right-click on empty background area
    {
        let bg_click = GestureClick::new();
        bg_click.set_button(3);
        let ctx = Rc::clone(&show_context_menu);
        bg_click.connect_pressed(move |_, _, x, y| {
            ctx(x, y, None);
        });
        view_stack.add_controller(bg_click);
    }

    // Wire Sidebar buttons
    for (btn, path) in side_buttons.borrow().iter() {
        let nav_c = Rc::clone(&navigate_to);
        let p = path.clone();
        btn.connect_clicked(move |_| nav_c(p.clone(), true));
    }

    // Wire Back / Forward / Up
    {
        let st = Rc::clone(&state);
        let nav = Rc::clone(&navigate_to);
        back_btn.connect_clicked(move |_| {
            let target = {
                let mut s = st.borrow_mut();
                if s.history_idx > 0 {
                    s.history_idx -= 1;
                    Some(s.history[s.history_idx].clone())
                } else {
                    None
                }
            };
            if let Some(p) = target {
                nav(p, false);
            }
        });
    }
    {
        let st = Rc::clone(&state);
        let nav = Rc::clone(&navigate_to);
        fwd_btn.connect_clicked(move |_| {
            let target = {
                let mut s = st.borrow_mut();
                if s.history_idx + 1 < s.history.len() {
                    s.history_idx += 1;
                    Some(s.history[s.history_idx].clone())
                } else {
                    None
                }
            };
            if let Some(p) = target {
                nav(p, false);
            }
        });
    }
    {
        let st = Rc::clone(&state);
        let nav = Rc::clone(&navigate_to);
        up_btn.connect_clicked(move |_| {
            let parent = st.borrow().current_dir.parent().map(Path::to_path_buf);
            if let Some(p) = parent {
                nav(p, true);
            }
        });
    }

    // Direct path entry (Enter to go)
    {
        let ps = path_stack.clone();
        let nav = Rc::clone(&navigate_to);
        path_entry.connect_activate(move |e| {
            let raw = e.text().to_string();
            let expanded = if let Some(rest) = raw.strip_prefix("~/") {
                home_dir().join(rest)
            } else if raw == "~" {
                home_dir()
            } else {
                PathBuf::from(raw.trim())
            };
            ps.set_visible_child_name("crumbs");
            if expanded.is_dir() {
                nav(expanded, true);
            }
        });
    }

    // Instant filter
    {
        let st = Rc::clone(&state);
        let rf = Rc::clone(&reload);
        let ss = Rc::clone(&syncing_search);
        search_entry.connect_search_changed(move |e| {
            if ss.get() { return; }
            st.borrow_mut().filter_query = e.text().to_string();
            rf();
        });
    }

    // Grid / List toggle
    {
        let st = Rc::clone(&state);
        let rf = Rc::clone(&reload);
        let gb = grid_btn.clone();
        let lb = list_btn.clone();
        grid_btn.connect_clicked(move |_| {
            st.borrow_mut().view_mode = ViewMode::Grid;
            gb.add_css_class("active");
            lb.remove_css_class("active");
            rf();
        });
    }
    {
        let st = Rc::clone(&state);
        let rf = Rc::clone(&reload);
        let gb = grid_btn.clone();
        let lb = list_btn.clone();
        list_btn.connect_clicked(move |_| {
            st.borrow_mut().view_mode = ViewMode::List;
            lb.add_css_class("active");
            gb.remove_css_class("active");
            rf();
        });
    }

    // Hidden files toggle
    {
        let st = Rc::clone(&state);
        let rf = Rc::clone(&reload);
        hidden_btn.connect_clicked(move |b| {
            let next = {
                let mut s = st.borrow_mut();
                s.show_hidden = !s.show_hidden;
                s.show_hidden
            };
            if next {
                b.add_css_class("active");
            } else {
                b.remove_css_class("active");
            }
            rf();
        });
    }

    // New folder button
    {
        let st = Rc::clone(&state);
        let ib = inline_bar.clone();
        let il = inline_lbl.clone();
        let ie = inline_entry.clone();
        new_folder_btn.connect_clicked(move |_| {
            st.borrow_mut().inline_action = Some(InlineAction::NewFolder);
            il.set_text("New Folder");
            ie.set_text("");
            ib.set_visible(true);
            ie.grab_focus();
        });
    }

    // Inline bar confirm/cancel
    let commit_inline: Rc<dyn Fn()> = {
        let st = Rc::clone(&state);
        let ib = inline_bar.clone();
        let ie = inline_entry.clone();
        let rf = Rc::clone(&reload);
        let sr = status_right.clone();
        Rc::new(move || {
            let name = ie.text().trim().to_string();
            let (action, cur_dir) = {
                let mut s = st.borrow_mut();
                (s.inline_action.take(), s.current_dir.clone())
            };
            ib.set_visible(false);
            if name.is_empty() || name.contains('/') {
                return;
            }
            if let Some(act) = action {
                let res = match act {
                    InlineAction::NewFolder => std::fs::create_dir(cur_dir.join(&name)),
                    InlineAction::Rename(old_p) => {
                        let new_p = old_p
                            .parent()
                            .unwrap_or(&cur_dir)
                            .join(&name);
                        std::fs::rename(&old_p, &new_p)
                    }
                };
                match res {
                    Ok(()) => {
                        sr.set_text(&format!("Saved {name}"));
                        rf();
                    }
                    Err(e) => sr.set_text(&format!("Failed: {e}")),
                }
            }
        })
    };
    {
        let c = Rc::clone(&commit_inline);
        inline_ok.connect_clicked(move |_| c());
    }
    {
        let c = Rc::clone(&commit_inline);
        inline_entry.connect_activate(move |_| c());
    }
    {
        let st = Rc::clone(&state);
        let ib = inline_bar.clone();
        inline_cancel.connect_clicked(move |_| {
            st.borrow_mut().inline_action = None;
            ib.set_visible(false);
        });
    }

    // Sort Popover & Quick Look buttons
    {
        let (st, sp, rf) = (Rc::clone(&state), sort_popover.clone(), Rc::clone(&reload));
        sort_btn.connect_clicked(move |_| {
            let menu = GtkBox::new(Orientation::Vertical, 2); menu.add_css_class("bar-pop-body"); menu.set_width_request(152);
            let (ck, cd) = { let s = st.borrow(); (s.sort_key, s.sort_dir) };
            for key in [SortKey::Name, SortKey::Modified, SortKey::Size, SortKey::Type] {
                let b = Button::new(); b.add_css_class("bar-pop-row");
                let r = GtkBox::new(Orientation::Horizontal, 8);
                let lb = Label::new(Some(key.label())); lb.set_xalign(0.0); lb.set_hexpand(true); r.append(&lb);
                if key == ck { let ar = Label::new(Some(cd.arrow())); ar.add_css_class("files-inline-lbl"); r.append(&ar); }
                b.set_child(Some(&r));
                let (st_c, sp_c, rf_c) = (Rc::clone(&st), sp.clone(), Rc::clone(&rf));
                b.connect_clicked(move |_| {
                    sp_c.popdown();
                    { let mut s = st_c.borrow_mut(); if s.sort_key == key { s.sort_dir = s.sort_dir.toggle(); } else { s.sort_key = key; s.sort_dir = key.default_dir(); } }
                    rf_c();
                });
                menu.append(&b);
            }
            sp.set_child(Some(&menu)); sp.popup();
        });
    }
    { let (st, rql) = (Rc::clone(&state), Rc::clone(&refresh_ql)); ql_btn.connect_clicked(move |_| { { let mut s = st.borrow_mut(); s.quicklook_open = !s.quicklook_open; } rql(); }); }
    { let (st, rql) = (Rc::clone(&state), Rc::clone(&refresh_ql)); ql_pane.close_btn.connect_clicked(move |_| { st.borrow_mut().quicklook_open = false; rql(); }); }
    { let (st, nav) = (Rc::clone(&state), Rc::clone(&navigate_to)); ql_pane.open_btn.connect_clicked(move |_| { if let Some(p) = st.borrow().selected_path.clone() { if p.is_dir() { nav(p, true); } else { open_path(&p); } } }); }
    { let (st, cc, sr) = (Rc::clone(&state), content_col.clone(), status_right.clone()); ql_pane.copy_btn.connect_clicked(move |_| { if let Some(p) = st.borrow().selected_path.clone() { copy_text_to_clipboard(&cc, &p.to_string_lossy()); sr.set_text("Path copied"); } }); }

    // Keyboard shortcuts
    {
        let key_ctrl = EventControllerKey::new();
        let st = Rc::clone(&state);
        let se = search_entry.clone();
        let ps = path_stack.clone();
        let pe = path_entry.clone();
        let ib = inline_bar.clone();
        let il = inline_lbl.clone();
        let ie = inline_entry.clone();
        let hb = hidden_btn.clone();
        let bb = back_btn.clone();
        let fwb = fwd_btn.clone();
        let rf = Rc::clone(&reload);
        let sr = status_right.clone();
        let rql_k = Rc::clone(&refresh_ql);
        let ont_k = Rc::clone(&open_new_tab);
        let ct_k = Rc::clone(&close_tab);
        let tf_k = Rc::clone(&rebuild_tabbar);
        let ss_k = Rc::clone(&syncing_search);
        let gb_k = grid_btn.clone();
        let lb_k = list_btn.clone();
        let ub_k = up_btn.clone();
        let nav_k = Rc::clone(&navigate_to);

        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            let alt = mods.contains(gdk::ModifierType::ALT_MASK);
            let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);

            if key == gdk::Key::Escape {
                if ib.is_visible() {
                    st.borrow_mut().inline_action = None;
                    ib.set_visible(false);
                    return glib::Propagation::Stop;
                }
                if ps.visible_child_name().as_deref() == Some("entry") {
                    ps.set_visible_child_name("crumbs");
                    return glib::Propagation::Stop;
                }
                if st.borrow().quicklook_open {
                    st.borrow_mut().quicklook_open = false;
                    rql_k();
                    return glib::Propagation::Stop;
                }
                if !se.text().is_empty() {
                    se.set_text("");
                    return glib::Propagation::Stop;
                }
            }
            let typing = se.has_focus() || pe.has_focus() || ie.has_focus();
            if key == gdk::Key::space && !typing && !ctrl && !alt {
                { let mut s = st.borrow_mut(); s.quicklook_open = !s.quicklook_open; }
                rql_k();
                return glib::Propagation::Stop;
            }
            if ctrl && (key == gdk::Key::t || key == gdk::Key::T) {
                let d = st.borrow().current_dir.clone(); ont_k(d);
                return glib::Propagation::Stop;
            }
            if ctrl && (key == gdk::Key::w || key == gdk::Key::W) && st.borrow().tabs.len() > 1 {
                let a = st.borrow().active_tab; ct_k(a);
                return glib::Propagation::Stop;
            }
            if ctrl && (key == gdk::Key::Tab || key == gdk::Key::ISO_Left_Tab) {
                let q = { let mut s = st.borrow_mut(); if s.tabs.len() <= 1 { return glib::Propagation::Stop; } s.save_active_tab(); s.active_tab = (s.active_tab + 1) % s.tabs.len(); s.load_active_tab(); s.filter_query.clone() };
                ss_k.set(true); se.set_text(&q); ss_k.set(false);
                tf_k(); rf();
                return glib::Propagation::Stop;
            }
            if ctrl && key == gdk::Key::_1 { gb_k.emit_clicked(); return glib::Propagation::Stop; }
            if ctrl && key == gdk::Key::_2 { lb_k.emit_clicked(); return glib::Propagation::Stop; }
            if key == gdk::Key::BackSpace && !typing && !ctrl && !alt {
                ub_k.emit_clicked(); return glib::Propagation::Stop;
            }
            if (key == gdk::Key::Return || key == gdk::Key::KP_Enter) && !typing && !ctrl && !alt {
                if let Some(p) = st.borrow().selected_path.clone() {
                    if p.is_dir() { nav_k(p, true); } else { open_path(&p); }
                    return glib::Propagation::Stop;
                }
            }
            if ctrl && !typing && (key == gdk::Key::c || key == gdk::Key::C) {
                if let Some(p) = st.borrow().selected_path.clone() {
                    st.borrow_mut().clipboard = Some(ClipOp::Copy(p)); sr.set_text("Copied");
                    return glib::Propagation::Stop;
                }
            }
            if ctrl && !typing && (key == gdk::Key::x || key == gdk::Key::X) {
                if let Some(p) = st.borrow().selected_path.clone() {
                    st.borrow_mut().clipboard = Some(ClipOp::Cut(p)); sr.set_text("Ready to move");
                    return glib::Propagation::Stop;
                }
            }
            if ctrl && (key == gdk::Key::f || key == gdk::Key::F) {
                se.grab_focus();
                return glib::Propagation::Stop;
            }
            if ctrl && (key == gdk::Key::l || key == gdk::Key::L) {
                ps.set_visible_child_name("entry");
                pe.grab_focus();
                pe.select_region(0, -1);
                return glib::Propagation::Stop;
            }
            if ctrl && (key == gdk::Key::h || key == gdk::Key::H) {
                hb.emit_clicked();
                return glib::Propagation::Stop;
            }
            if ctrl && shift && (key == gdk::Key::N || key == gdk::Key::n) {
                st.borrow_mut().inline_action = Some(InlineAction::NewFolder);
                il.set_text("New Folder");
                ie.set_text("");
                ib.set_visible(true);
                ie.grab_focus();
                return glib::Propagation::Stop;
            }
            if ctrl && (key == gdk::Key::r || key == gdk::Key::R) || key == gdk::Key::F5 {
                rf();
                return glib::Propagation::Stop;
            }
            if key == gdk::Key::F2 {
                if let Some(p) = st.borrow().selected_path.clone() {
                    let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
                    st.borrow_mut().inline_action = Some(InlineAction::Rename(p));
                    il.set_text("Rename");
                    ie.set_text(&name);
                    ib.set_visible(true);
                    ie.grab_focus();
                    return glib::Propagation::Stop;
                }
            }
            if key == gdk::Key::Delete && !se.has_focus() && !pe.has_focus() && !ie.has_focus() {
                if let Some(p) = st.borrow().selected_path.clone() {
                    let f = gio::File::for_path(&p);
                    if f.trash(gio::Cancellable::NONE).is_ok() {
                        sr.set_text("Moved to Trash");
                        rf();
                    }
                    return glib::Propagation::Stop;
                }
            }
            if alt && key == gdk::Key::Left {
                bb.emit_clicked();
                return glib::Propagation::Stop;
            }
            if alt && key == gdk::Key::Right {
                fwb.emit_clicked();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(key_ctrl);
    }

    reload();
    window.present();
}
