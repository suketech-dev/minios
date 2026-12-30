use std::rc::Rc;
use crate::wifi_ui::set_status;
use std::path::PathBuf;
use std::process::Command;
use gtk4::prelude::*;
use gtk4::{glib, Align, ApplicationWindow, Box as GtkBox, Button, Label, Orientation};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell};

#[allow(deprecated)]
pub(crate) fn pick_image<F: Fn(PathBuf) + 'static>(win: ApplicationWindow, title: &str, on_pick: F) {
    let filter = gtk4::FileFilter::new();
    filter.set_name(Some("Images (PNG, JPG, WebP)"));
    for pat in ["*.png", "*.PNG", "*.jpg", "*.JPG", "*.jpeg", "*.JPEG", "*.webp", "*.WEBP"] {
        filter.add_pattern(pat);
    }

    let picker = gtk4::Window::builder()
        .title(title)
        .default_width(760)
        .default_height(480)
        .resizable(true)
        .build();
    picker.init_layer_shell();
    picker.set_layer(Layer::Overlay);
    picker.set_keyboard_mode(KeyboardMode::Exclusive);
    picker.add_css_class("picker-window");

    let root = GtkBox::new(Orientation::Vertical, 0);
    let chooser = gtk4::FileChooserWidget::new(gtk4::FileChooserAction::Open);
    chooser.set_vexpand(true);
    chooser.set_hexpand(true);
    chooser.add_filter(&filter);

    if let Ok(home) = std::env::var("HOME") {
        let dl = PathBuf::from(&home).join("Downloads");
        let start = if dl.is_dir() { dl } else { PathBuf::from(&home) };
        let _ = chooser.set_current_folder(Some(&gtk4::gio::File::for_path(start)));
    }

    let bar = GtkBox::new(Orientation::Horizontal, 8);
    bar.set_halign(Align::End);
    bar.set_margin_top(10);
    bar.set_margin_bottom(10);
    bar.set_margin_start(12);
    bar.set_margin_end(12);

    let cancel_btn = Button::with_label("Cancel");
    let select_btn = Button::with_label("Select");
    select_btn.add_css_class("suggested-action");
    bar.append(&cancel_btn);
    bar.append(&select_btn);

    root.append(&chooser);
    root.append(&bar);
    picker.set_child(Some(&root));

    win.set_visible(false);
    let on_pick = Rc::new(on_pick);

    {
        let (p_c, w_c) = (picker.clone(), win.clone());
        cancel_btn.connect_clicked(move |_| {
            p_c.close();
            w_c.set_visible(true);
        });
    }
    {
        let (p_c, w_c, ch_c, cb) = (picker.clone(), win.clone(), chooser.clone(), on_pick.clone());
        select_btn.connect_clicked(move |_| {
            if let Some(path) = ch_c.file().and_then(|f| f.path()) {
                cb(path);
            }
            p_c.close();
            w_c.set_visible(true);
        });
    }
    {
        let w_c = win.clone();
        picker.connect_close_request(move |_| {
            w_c.set_visible(true);
            glib::Propagation::Proceed
        });
    }

    picker.present();
}

pub(crate) fn run_personalize<F: Fn() + 'static>(args: Vec<String>, status_lbl: Label, on_done: F) {
    glib::spawn_future_local(async move {
        let res = gtk4::gio::spawn_blocking(move || {
            match Command::new("minios-personalize").args(&args).output() {
                Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).trim().to_string()),
                Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
                Err(e) => Err(e.to_string()),
            }
        })
        .await;
        match res {
            Ok(Ok(msg)) => {
                on_done();
                set_status(&status_lbl, if msg.is_empty() { "Updated" } else { &msg });
            }
            Ok(Err(e)) => set_status(&status_lbl, &format!("Error: {e}")),
            Err(_) => set_status(&status_lbl, "Personalize task failed"),
        }
    });
}
