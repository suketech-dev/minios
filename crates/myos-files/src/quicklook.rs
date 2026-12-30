use std::cell::Cell;
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Image, Label, Orientation, Picture, ScrolledWindow,
    Separator,
};

use crate::fs_model::{
    count_dir_items, file_ext_lower, format_age, format_size, is_image_file, is_text_previewable,
    read_text_preview, FileEntry,
};
use crate::thumb_cache::{decode_scaled_image, raw_to_texture};

#[derive(Clone)]
pub struct QuickLookPane {
    pub sep: Separator,
    pub root: GtkBox,
    pub close_btn: Button,
    pub open_btn: Button,
    pub copy_btn: Button,
    preview_box: GtkBox,
    name_lbl: Label,
    meta_box: GtkBox,
    gen: Rc<Cell<u64>>,
}

impl QuickLookPane {
    pub fn new() -> Self {
        let sep = Separator::new(Orientation::Vertical);
        sep.add_css_class("files-divider");
        sep.set_visible(false);

        let root = GtkBox::new(Orientation::Vertical, 10);
        root.add_css_class("files-quicklook");
        root.set_size_request(284, -1);
        root.set_hexpand(false);
        root.set_visible(false);

        let hdr = GtkBox::new(Orientation::Horizontal, 6);
        let hdr_lbl = Label::new(Some("QUICK LOOK"));
        hdr_lbl.add_css_class("files-side-hdr");
        hdr_lbl.set_xalign(0.0);
        hdr_lbl.set_hexpand(true);
        let close_btn = Button::from_icon_name("window-close-symbolic");
        close_btn.add_css_class("files-icon-btn");
        close_btn.set_tooltip_text(Some("Close Quick Look (Esc)"));
        hdr.append(&hdr_lbl);
        hdr.append(&close_btn);

        let preview_box = GtkBox::new(Orientation::Vertical, 0);
        preview_box.add_css_class("files-ql-preview");
        preview_box.set_size_request(256, 190);
        preview_box.set_halign(Align::Fill);
        preview_box.set_valign(Align::Start);

        let name_lbl = Label::new(Some("Select a file"));
        name_lbl.add_css_class("files-ql-name");
        name_lbl.set_xalign(0.0);
        name_lbl.set_wrap(true);
        name_lbl.set_max_width_chars(28);

        let meta_box = GtkBox::new(Orientation::Vertical, 6);
        meta_box.add_css_class("files-ql-meta");

        let spacer = GtkBox::new(Orientation::Vertical, 0);
        spacer.set_vexpand(true);

        let actions = GtkBox::new(Orientation::Horizontal, 8);
        let open_btn = Button::with_label("Open");
        open_btn.add_css_class("files-pill-primary");
        open_btn.set_hexpand(true);
        let copy_btn = Button::with_label("Copy Path");
        copy_btn.add_css_class("files-pill-btn");
        copy_btn.set_hexpand(true);
        actions.append(&open_btn);
        actions.append(&copy_btn);

        root.append(&hdr);
        root.append(&preview_box);
        root.append(&name_lbl);
        root.append(&meta_box);
        root.append(&spacer);
        root.append(&actions);

        Self { sep, root, close_btn, open_btn, copy_btn, preview_box, name_lbl, meta_box, gen: Rc::new(Cell::new(0)) }
    }

    pub fn update(&self, is_open: bool, entry: Option<FileEntry>) {
        self.root.set_visible(is_open);
        self.sep.set_visible(is_open);
        if !is_open { return; }

        let my_gen = self.gen.get().wrapping_add(1);
        self.gen.set(my_gen);
        while let Some(c) = self.preview_box.first_child() { self.preview_box.remove(&c); }
        while let Some(c) = self.meta_box.first_child() { self.meta_box.remove(&c); }

        let Some(entry) = entry else {
            self.name_lbl.set_text("No item selected");
            self.open_btn.set_sensitive(false);
            self.copy_btn.set_sensitive(false);
            let hint = Label::new(Some("Click any file or folder to preview"));
            hint.add_css_class("files-empty-lbl");
            hint.set_halign(Align::Center);
            hint.set_valign(Align::Center);
            hint.set_vexpand(true);
            self.preview_box.append(&hint);
            return;
        };

        self.open_btn.set_sensitive(true);
        self.copy_btn.set_sensitive(true);
        self.name_lbl.set_text(&entry.name);

        let add_row = |box_w: &GtkBox, k: &str, v: &str| {
            let r = GtkBox::new(Orientation::Horizontal, 8);
            let kl = Label::new(Some(k));
            kl.add_css_class("files-ql-meta-key");
            kl.set_xalign(0.0);
            kl.set_hexpand(true);
            let vl = Label::new(Some(v));
            vl.add_css_class("files-ql-meta-val");
            vl.set_xalign(1.0);
            vl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            vl.set_max_width_chars(20);
            r.append(&kl);
            r.append(&vl);
            box_w.append(&r);
        };

        let kind = if entry.is_dir {
            "Folder".to_string()
        } else {
            let ext = file_ext_lower(&entry.name);
            if ext.is_empty() { "File".to_string() } else { format!("{} file", ext.to_ascii_uppercase()) }
        };
        add_row(&self.meta_box, "Kind", &kind);
        if !entry.is_dir { add_row(&self.meta_box, "Size", &format_size(entry.size)); }
        add_row(&self.meta_box, "Modified", &format_age(entry.modified_secs));

        if entry.is_dir {
            let ic = Image::from_icon_name(entry.icon_name);
            ic.set_pixel_size(64);
            ic.set_vexpand(true);
            self.preview_box.append(&ic);
            let p_bg = entry.path.clone();
            let g_c = Rc::clone(&self.gen);
            let mb = self.meta_box.clone();
            glib::spawn_future_local(async move {
                let res = gio::spawn_blocking(move || count_dir_items(&p_bg)).await;
                if g_c.get() == my_gen {
                    if let Ok(Some(n)) = res {
                        let r = GtkBox::new(Orientation::Horizontal, 8);
                        let kl = Label::new(Some("Contains"));
                        kl.add_css_class("files-ql-meta-key");
                        kl.set_xalign(0.0);
                        kl.set_hexpand(true);
                        let vl = Label::new(Some(&format!("{n} item{}", if n == 1 { "" } else { "s" })));
                        vl.add_css_class("files-ql-meta-val");
                        r.append(&kl);
                        r.append(&vl);
                        mb.append(&r);
                    }
                }
            });
        } else if is_image_file(&entry.name) {
            let ld = Label::new(Some("Loading preview…"));
            ld.add_css_class("files-empty-lbl");
            ld.set_vexpand(true);
            self.preview_box.append(&ld);
            let p_bg = entry.path.clone();
            let g_c = Rc::clone(&self.gen);
            let pb = self.preview_box.clone();
            glib::spawn_future_local(async move {
                let res = gio::spawn_blocking(move || decode_scaled_image(&p_bg, 256, 190)).await;
                if g_c.get() != my_gen { return; }
                while let Some(c) = pb.first_child() { pb.remove(&c); }
                if let Ok(Some(raw)) = res {
                    let pic = Picture::for_paintable(&raw_to_texture(&raw));
                                        pic.set_can_shrink(true);
                    pic.set_vexpand(true);
                    pb.append(&pic);
                } else {
                    let ic = Image::from_icon_name("image-x-generic");
                    ic.set_pixel_size(56);
                    ic.set_vexpand(true);
                    pb.append(&ic);
                }
            });
        } else if is_text_previewable(&entry.name) {
            let p_bg = entry.path.clone();
            let g_c = Rc::clone(&self.gen);
            let pb = self.preview_box.clone();
            glib::spawn_future_local(async move {
                let res = gio::spawn_blocking(move || read_text_preview(&p_bg, 16384)).await;
                if g_c.get() != my_gen { return; }
                while let Some(c) = pb.first_child() { pb.remove(&c); }
                if let Ok(Some((mut txt, trunc))) = res {
                    if trunc { txt.push_str("\n… (truncated)"); }
                    let lbl = Label::new(Some(&txt));
                    lbl.add_css_class("files-ql-code");
                    lbl.set_xalign(0.0);
                    lbl.set_yalign(0.0);
                    lbl.set_wrap(true);
                    lbl.set_selectable(true);
                    let sc = ScrolledWindow::builder().vexpand(true).hexpand(true).child(&lbl).build();
                    pb.append(&sc);
                }
            });
        } else {
            let ic = Image::from_icon_name(entry.icon_name);
            ic.set_pixel_size(64);
            ic.set_vexpand(true);
            self.preview_box.append(&ic);
        }
    }
}
