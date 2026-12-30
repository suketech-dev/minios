//! Zen Sidebar + Encrypted Vault status pill & inline Lock Banner for myos-files.
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Image, Label, Orientation, ProgressBar};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub(crate) struct SidebarWidgets {
    pub root: GtkBox,
    pub side_buttons: Rc<RefCell<Vec<(Button, PathBuf)>>>,
    pub vault_btn: Button,
    pub vault_icon: Image,
    pub vault_pill: Label,
    pub st_val: Label,
    pub st_bar: ProgressBar,
}

pub(crate) struct VaultBanner {
    pub root: GtkBox,
    pub lock_btn: Button,
}

pub(crate) fn is_vault_unlocked() -> bool {
    myos_core::proc::cmd_out("minios-vault", &["status"]).trim() == "UNLOCKED"
}

pub(crate) fn path_is_inside_vault(path: &Path, home: &Path) -> bool {
    let mnt = home.join("Vault");
    path == mnt || path.starts_with(&mnt)
}

pub(crate) fn update_vault_badge(icon: &Image, pill: &Label, unlocked: bool) {
    icon.set_icon_name(Some(if unlocked { "changes-allow-symbolic" } else { "changes-prevent-symbolic" }));
    pill.set_text(if unlocked { "Open" } else { "Locked" });
    if unlocked {
        pill.add_css_class("unlocked");
    } else {
        pill.remove_css_class("unlocked");
    }
}

pub(crate) fn build_sidebar(home: &Path) -> SidebarWidgets {
    let sidebar = GtkBox::new(Orientation::Vertical, 2);
    sidebar.add_css_class("files-sidebar");
    sidebar.set_size_request(204, -1);
    sidebar.set_hexpand_set(true);
    sidebar.set_hexpand(false);

    let fav_hdr = Label::new(Some("FAVORITES"));
    fav_hdr.add_css_class("files-side-hdr");
    fav_hdr.set_xalign(0.0);
    sidebar.append(&fav_hdr);

    let mut places: Vec<(&str, &str, PathBuf)> = vec![
        ("Home", "user-home-symbolic", home.to_path_buf()),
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
    let add_side_btn = |container: &GtkBox, label: &str, icon: &str, path: PathBuf| {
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
        side_buttons.borrow_mut().push((btn, path));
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
    let _ = std::fs::create_dir_all(&trash_dir);
    add_side_btn(&sidebar, "Trash", "user-trash-symbolic", trash_dir);
    add_side_btn(&sidebar, "Disk (/)", "drive-harddisk-symbolic", PathBuf::from("/"));

    let vault_btn = Button::new();
    vault_btn.add_css_class("files-side-item");
    let v_row = GtkBox::new(Orientation::Horizontal, 9);
    let vault_icon = Image::from_icon_name("changes-prevent-symbolic");
    vault_icon.set_pixel_size(15);
    let v_lb = Label::new(Some("Vault"));
    v_lb.set_xalign(0.0);
    v_lb.set_hexpand(true);
    let vault_pill = Label::new(Some("Locked"));
    vault_pill.add_css_class("files-vault-pill");
    vault_pill.set_valign(Align::Center);
    v_row.append(&vault_icon);
    v_row.append(&v_lb);
    v_row.append(&vault_pill);
    vault_btn.set_child(Some(&v_row));
    sidebar.append(&vault_btn);

    let side_spacer = GtkBox::new(Orientation::Vertical, 0);
    side_spacer.set_vexpand(true);
    sidebar.append(&side_spacer);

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

    SidebarWidgets { root: sidebar, side_buttons, vault_btn, vault_icon, vault_pill, st_val, st_bar }
}

pub(crate) fn build_vault_banner() -> VaultBanner {
    let root = GtkBox::new(Orientation::Horizontal, 10);
    root.add_css_class("files-vault-banner");
    root.set_visible(false);
    let ic = Image::from_icon_name("changes-allow-symbolic");
    ic.set_pixel_size(15);
    let lbl = Label::new(Some("Encrypted Vault · Unlocked"));
    lbl.add_css_class("files-vault-banner-lbl");
    lbl.set_xalign(0.0);
    lbl.set_hexpand(true);
    let lock_btn = Button::with_label("Lock Vault");
    lock_btn.add_css_class("files-vault-lock-btn");
    root.append(&ic);
    root.append(&lbl);
    root.append(&lock_btn);
    VaultBanner { root, lock_btn }
}

#[cfg(test)]
mod tests {
    use super::path_is_inside_vault;
    use std::path::Path;

    #[test]
    fn detects_vault_paths() {
        let h = Path::new("/home/popsuke");
        assert!(path_is_inside_vault(Path::new("/home/popsuke/Vault"), h));
        assert!(path_is_inside_vault(Path::new("/home/popsuke/Vault/docs/a.txt"), h));
        assert!(!path_is_inside_vault(Path::new("/home/popsuke/VaultBackup"), h));
        assert!(!path_is_inside_vault(Path::new("/home/popsuke/Documents"), h));
    }
}
