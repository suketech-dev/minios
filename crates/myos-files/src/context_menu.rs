use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::{gdk, gio, glib, prelude::*, Box as GtkBox, Button, Entry, Image, Label, Orientation, Popover, ProgressBar};
use myos_core::proc::spawn_detached;

use crate::archive::{compress_to_zip, extract_archive, is_archive_file};
use crate::fs_model::{copy_recursive, safe_unique_copy_path, FileEntry};
use crate::state::{copy_text_to_clipboard, open_path, AppState, ClipOp, InlineAction};

pub(crate) struct ContextMenuDeps {
    pub pop: Popover,
    pub st: Rc<RefCell<AppState>>,
    pub nav: Rc<dyn Fn(PathBuf, bool)>,
    pub ont_ctx: Rc<dyn Fn(PathBuf)>,
    pub rql_ctx: Rc<dyn Fn()>,
    pub rf: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
    pub il_bar: GtkBox,
    pub il_lbl: Label,
    pub il_ent: Entry,
    pub st_r: Label,
    pub op_b: GtkBox,
    pub op_l: Label,
    pub op_p: ProgressBar,
    pub cc: GtkBox,
}

pub(crate) fn build_context_menu(d: ContextMenuDeps) -> Rc<dyn Fn(f64, f64, Option<FileEntry>)> {
    let ContextMenuDeps {
        pop, st, nav, ont_ctx, rql_ctx, rf, il_bar, il_lbl, il_ent, st_r, op_b, op_l, op_p, cc,
    } = d;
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
                sr_c.set_text("Moving to Trash…");
                let (p2, sr2, rf2) = (p_tr.clone(), sr_c.clone(), Rc::clone(&rf_c));
                glib::spawn_future_local(async move {
                    let res = gio::spawn_blocking(move || {
                        gio::File::for_path(&p2).trash(gio::Cancellable::NONE).map_err(|e| e.to_string())
                    }).await;
                    match res {
                        Ok(Ok(())) => {
                            sr2.set_text("Moved to Trash");
                            if let Some(r) = rf2.borrow().as_ref() { r(); }
                        }
                        Ok(Err(e)) => sr2.set_text(&format!("Trash failed: {e}")),
                        Err(_) => sr2.set_text("Trash failed"),
                    }
                });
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
                                    if src.parent() == Some(dst_dir.as_path()) {
                                        return Ok(true);
                                    }
                                    let name = src
                                        .file_name()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("item");
                                    let dst = safe_unique_copy_path(&dst_dir, name);
                                    std::fs::rename(&src, &dst)
                                        .or_else(|_| {
                                            copy_recursive(&src, &dst).and_then(|()| {
                                                let is_real_dir = std::fs::symlink_metadata(&src)
                                                    .map(|m| m.is_dir())
                                                    .unwrap_or(false);
                                                if is_real_dir {
                                                    std::fs::remove_dir_all(&src).map_err(|e| e.to_string())
                                                } else {
                                                    std::fs::remove_file(&src).map_err(|e| e.to_string())
                                                }
                                            })
                                        })
                                        .map(|()| true)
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
}
