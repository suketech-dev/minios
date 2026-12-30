use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::{
    gio, glib, prelude::*, Align, ApplicationWindow, Box as GtkBox, Button, Entry, FlowBox,
    GestureClick, Image, Label, ListBox, Orientation, Picture, ProgressBar, Stack,
};
use myos_core::proc::home_dir;

use crate::fs_model::{
    breadcrumb_segments, disk_usage, format_age, format_size, is_image_file, read_dir_entries,
    FileEntry, SortDir, SortKey,
};
use crate::state::{open_path, AppState, ViewMode};
use crate::thumb_cache::{decode_scaled_image, raw_to_texture, ThumbCache};

pub(crate) struct ViewDeps {
    pub st: Rc<RefCell<AppState>>,
    pub rg: Rc<Cell<u64>>,
    pub tc: Rc<RefCell<ThumbCache>>,
    pub sort_b: Button,
    pub rql: Rc<dyn Fn()>,
    pub cb: GtkBox,
    pub pe: Entry,
    pub fb: FlowBox,
    pub lb: ListBox,
    pub vs: Stack,
    pub el: Label,
    pub sl: Label,
    pub sr: Label,
    pub bb: Button,
    pub fwb: Button,
    pub ub: Button,
    pub sb_list: Rc<RefCell<Vec<(Button, PathBuf)>>>,
    pub stv: Label,
    pub stb: ProgressBar,
    pub nav: Rc<dyn Fn(PathBuf, bool)>,
    pub ctx_fn: Rc<dyn Fn(f64, f64, Option<FileEntry>)>,
    pub win_c: ApplicationWindow,
}

pub(crate) fn build_reload(d: ViewDeps) -> Rc<dyn Fn()> {
    let ViewDeps {
        st, rg, tc, sort_b, rql, cb, pe, fb, lb, vs, el, sl, sr,
        bb, fwb, ub, sb_list, stv, stb, nav, ctx_fn, win_c,
    } = d;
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
}
