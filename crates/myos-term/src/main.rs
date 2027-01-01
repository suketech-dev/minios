mod tab;
mod theme;

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerKey,
    Orientation, PropagationPhase, Revealer, SearchEntry, Stack, WindowHandle,
};
use vte4::prelude::*;

use crate::tab::{create_tab, TermTab};
use crate::theme::{clamp_scale, SCALE_STEP, TERM_CSS};

struct TermState {
    tabs: Vec<TermTab>,
    active: usize,
    next_id: usize,
    tab_bar: GtkBox,
    stack: Stack,
    window: ApplicationWindow,
}

fn active_term(state: &Rc<RefCell<TermState>>) -> Option<vte4::Terminal> {
    let st = state.borrow();
    st.tabs.get(st.active).map(|t| t.term.clone())
}

fn select_tab_by_id(state: &Rc<RefCell<TermState>>, id: &str) {
    let mut st = state.borrow_mut();
    if let Some(idx) = st.tabs.iter().position(|t| t.id == id) {
        st.active = idx;
        st.stack.set_visible_child_name(id);
        for (i, t) in st.tabs.iter().enumerate() {
            if i == idx { t.btn.add_css_class("active"); } else { t.btn.remove_css_class("active"); }
        }
        let term = st.tabs[idx].term.clone();
        drop(st);
        term.grab_focus();
    }
}

fn close_tab_by_id(state: &Rc<RefCell<TermState>>, id: &str) {
    let (next_id, should_close, win) = {
        let mut st = state.borrow_mut();
        let Some(idx) = st.tabs.iter().position(|t| t.id == id) else { return; };
        let removed = st.tabs.remove(idx);
        st.tab_bar.remove(&removed.btn);
        st.stack.remove(&removed.scroller);
        if st.tabs.is_empty() {
            (None, true, st.window.clone())
        } else {
            let new_idx = idx.min(st.tabs.len() - 1);
            st.active = new_idx;
            (Some(st.tabs[new_idx].id.clone()), false, st.window.clone())
        }
    };
    if should_close { win.close(); } else if let Some(nid) = next_id { select_tab_by_id(state, &nid); }
}

fn cycle_tab(state: &Rc<RefCell<TermState>>, delta: isize) {
    let target = {
        let st = state.borrow();
        if st.tabs.len() < 2 { return; }
        let len = st.tabs.len() as isize;
        let idx = ((st.active as isize + delta).rem_euclid(len)) as usize;
        st.tabs[idx].id.clone()
    };
    select_tab_by_id(state, &target);
}

fn add_tab(state: &Rc<RefCell<TermState>>) {
    let (id, label) = {
        let mut st = state.borrow_mut();
        st.next_id += 1;
        (format!("tab-{}", st.next_id), format!("Shell {}", st.next_id))
    };
    let st_exit = Rc::clone(state);
    let on_exit: Rc<dyn Fn(&str)> = Rc::new(move |tid| close_tab_by_id(&st_exit, tid));
    let tab = create_tab(id.clone(), &label, None, on_exit);

    let st_click = Rc::clone(state);
    let id_click = id.clone();
    tab.btn.connect_clicked(move |_| select_tab_by_id(&st_click, &id_click));

    {
        let mut st = state.borrow_mut();
        st.tab_bar.append(&tab.btn);
        st.stack.add_named(&tab.scroller, Some(&tab.id));
        st.tabs.push(tab);
    }
    select_tab_by_id(state, &id);
}

fn apply_search(term: &vte4::Terminal, query: &str, forward: bool) {
    if query.is_empty() {
        term.search_set_regex(None, 0);
        return;
    }
    if let Ok(re) = vte4::Regex::for_search(query, 0x0000_0408) {
        term.search_set_regex(Some(&re), 0);
        if forward { term.search_find_next(); } else { term.search_find_previous(); }
    }
}

fn build_ui(app: &Application) {
    if let Some(display) = gdk::Display::default() {
        let css = CssProvider::new();
        css.load_from_string(TERM_CSS);
        gtk4::style_context_add_provider_for_display(&display, &css, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Minos Terminal")
        .default_width(880)
        .default_height(540)
        .decorated(false)
        .build();
    window.add_css_class("term-window");

    let tab_bar = GtkBox::new(Orientation::Horizontal, 4);
    tab_bar.set_hexpand(true);
    let stack = Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    let state = Rc::new(RefCell::new(TermState {
        tabs: Vec::new(), active: 0, next_id: 0, tab_bar: tab_bar.clone(), stack: stack.clone(), window: window.clone(),
    }));

    let header = GtkBox::new(Orientation::Horizontal, 4);
    header.add_css_class("term-header");
    let new_btn = Button::from_icon_name("list-add-symbolic");
    new_btn.add_css_class("term-icon-btn");
    new_btn.set_tooltip_text(Some("New Tab (Ctrl+Shift+T)"));
    let search_btn = Button::from_icon_name("edit-find-symbolic");
    search_btn.add_css_class("term-icon-btn");
    search_btn.set_tooltip_text(Some("Find (Ctrl+Shift+F)"));
    let close_btn = Button::from_icon_name("window-close-symbolic");
    close_btn.add_css_class("term-icon-btn");

    header.append(&tab_bar);
    header.append(&new_btn);
    header.append(&search_btn);
    header.append(&close_btn);
    let handle = WindowHandle::new();
    handle.set_child(Some(&header));

    let search_entry = SearchEntry::new();
    search_entry.set_hexpand(true);
    search_entry.set_placeholder_text(Some("Search terminal output…"));
    let prev_btn = Button::from_icon_name("go-up-symbolic");
    prev_btn.add_css_class("term-icon-btn");
    let next_btn = Button::from_icon_name("go-down-symbolic");
    next_btn.add_css_class("term-icon-btn");
    let search_box = GtkBox::new(Orientation::Horizontal, 6);
    search_box.add_css_class("term-search-bar");
    search_box.append(&search_entry);
    search_box.append(&prev_btn);
    search_box.append(&next_btn);
    let revealer = Revealer::builder().child(&search_box).reveal_child(false).build();

    let root = GtkBox::new(Orientation::Vertical, 0);
    root.append(&handle);
    root.append(&revealer);
    root.append(&stack);
    window.set_child(Some(&root));

    let st_new = Rc::clone(&state);
    new_btn.connect_clicked(move |_| add_tab(&st_new));
    let win_close = window.clone();
    close_btn.connect_clicked(move |_| win_close.close());
    let rev_btn = revealer.clone();
    let entry_btn = search_entry.clone();
    search_btn.connect_clicked(move |_| {
        let show = !rev_btn.reveals_child();
        rev_btn.set_reveal_child(show);
        if show { entry_btn.grab_focus(); }
    });

    let st_s = Rc::clone(&state);
    search_entry.connect_search_changed(move |e| {
        if let Some(t) = active_term(&st_s) { apply_search(&t, &e.text(), false); }
    });
    let st_p = Rc::clone(&state);
    prev_btn.connect_clicked(move |_| if let Some(t) = active_term(&st_p) { t.search_find_previous(); });
    let st_n = Rc::clone(&state);
    next_btn.connect_clicked(move |_| if let Some(t) = active_term(&st_n) { t.search_find_next(); });

    let key = EventControllerKey::new();
    key.set_propagation_phase(PropagationPhase::Capture);
    let st_k = Rc::clone(&state);
    let rev_k = revealer.clone();
    let ent_k = search_entry.clone();
    key.connect_key_pressed(move |_, kv, _, mods| {
        let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        if kv == gdk::Key::Escape && rev_k.reveals_child() {
            rev_k.set_reveal_child(false);
            if let Some(t) = active_term(&st_k) { t.grab_focus(); }
            return gtk4::glib::Propagation::Stop;
        }
        if !ctrl { return gtk4::glib::Propagation::Proceed; }
        match (shift, kv) {
            (true, gdk::Key::C | gdk::Key::c) => { if let Some(t) = active_term(&st_k) { t.copy_clipboard_format(vte4::Format::Text); } gtk4::glib::Propagation::Stop }
            (true, gdk::Key::V | gdk::Key::v) => { if let Some(t) = active_term(&st_k) { t.paste_clipboard(); } gtk4::glib::Propagation::Stop }
            (true, gdk::Key::T | gdk::Key::t) => { add_tab(&st_k); gtk4::glib::Propagation::Stop }
            (true, gdk::Key::W | gdk::Key::w) => {
                let id = { let s = st_k.borrow(); s.tabs.get(s.active).map(|t| t.id.clone()) };
                if let Some(id) = id { close_tab_by_id(&st_k, &id); }
                gtk4::glib::Propagation::Stop
            }
            (true, gdk::Key::F | gdk::Key::f) => {
                let show = !rev_k.reveals_child();
                rev_k.set_reveal_child(show);
                if show { ent_k.grab_focus(); } else if let Some(t) = active_term(&st_k) { t.grab_focus(); }
                gtk4::glib::Propagation::Stop
            }
            (false, gdk::Key::Tab) => { cycle_tab(&st_k, 1); gtk4::glib::Propagation::Stop }
            (true, gdk::Key::ISO_Left_Tab) => { cycle_tab(&st_k, -1); gtk4::glib::Propagation::Stop }
            (_, gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add) => {
                if let Some(t) = active_term(&st_k) { t.set_font_scale(clamp_scale(t.font_scale() + SCALE_STEP)); }
                gtk4::glib::Propagation::Stop
            }
            (_, gdk::Key::minus | gdk::Key::KP_Subtract) => {
                if let Some(t) = active_term(&st_k) { t.set_font_scale(clamp_scale(t.font_scale() - SCALE_STEP)); }
                gtk4::glib::Propagation::Stop
            }
            (false, gdk::Key::_0 | gdk::Key::KP_0) => {
                if let Some(t) = active_term(&st_k) { t.set_font_scale(1.0); }
                gtk4::glib::Propagation::Stop
            }
            _ => gtk4::glib::Propagation::Proceed,
        }
    });
    window.add_controller(key);

    add_tab(&state);
    window.present();
}

fn main() {
    let app = Application::builder().application_id("dev.minos.Term").build();
    app.connect_activate(build_ui);
    app.run();
}
