use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

pub fn home_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/home/popsuke".to_string()))
}

pub fn cmd_ok(bin: &str, args: &[&str]) -> bool {
    Command::new(bin)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn cmd_out(bin: &str, args: &[&str]) -> String {
    Command::new(bin)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub fn spawn_bg(bin: &str, args: &[String]) {
    let _ = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn parse_privacy_conf(text: &str) -> (bool, bool) {
    let mut vault_lock = true;
    let mut clip_clear = true;
    for line in text.lines() {
        if line.trim() == "vault_autolock=0" {
            vault_lock = false;
        } else if line.trim() == "clipboard_autoclear=0" {
            clip_clear = false;
        }
    }
    (vault_lock, clip_clear)
}

pub fn run_lock(args: &[String]) -> u8 {
    if cmd_ok("pgrep", &["-x", "gtklock"]) {
        return 0;
    }
    let home = home_dir();
    let css = home.join(".config/myos/gtklock-dark.css");
    let custom_wall = home.join(".config/myos/wallpaper-custom-dark");
    let wall = if custom_wall.is_file() {
        custom_wall
    } else {
        home.join("myos/config/theme/wallpaper.png")
    };
    let layout_xml = home.join(".config/myos/gtklock-layout.xml");

    let _ = crate::layout_set("us");
    thread::sleep(Duration::from_millis(100));

    let priv_txt = fs::read_to_string(home.join(".config/myos/privacy.conf")).unwrap_or_default();
    let (vault_lock, clip_clear) = parse_privacy_conf(&priv_txt);
    if vault_lock {
        let _ = run_vault(&["lock".to_string()]);
    }
    if clip_clear {
        let _ = cmd_ok("wl-copy", &["--clear"]);
    }

    let mut gargs: Vec<String> = Vec::new();
    for a in args {
        if matches!(a.as_str(), "--daemonize" | "-d" | "-f") {
            gargs.push("-d".to_string());
        }
    }
    gargs.extend([
        "-b".into(), wall.to_string_lossy().into_owned(),
        "-s".into(), css.to_string_lossy().into_owned(),
        "-x".into(), layout_xml.to_string_lossy().into_owned(),
        "-t".into(), "%H:%M".into(),
        "-D".into(), "%A, %d %B".into(),
        "-f".into(),
    ]);
    let err = Command::new("gtklock").args(&gargs).exec();
    eprintln!("myos-ctl lock: failed to exec gtklock: {err}");
    1
}

pub fn run_ws(args: &[String]) -> u8 {
    if args.len() < 3 {
        eprintln!("Usage: minios-ws <ws> <app_id> <cmd...>");
        return 2;
    }
    let (ws, app_id, cmd) = (&args[0], &args[1], &args[2..]);
    if std::env::var("SWAYSOCK").map(|v| !v.is_empty()).unwrap_or(false) {
        let _ = cmd_ok("swaymsg", &[&format!("workspace number {ws}")]);
        let tree = cmd_out("swaymsg", &["-t", "get_tree"]).to_lowercase();
        let needle_a = format!("\"app_id\": \"{}\"", app_id.to_lowercase());
        let needle_c = format!("\"class\": \"{}\"", app_id.to_lowercase());
        if !tree.contains(&needle_a) && !tree.contains(&needle_c) {
            spawn_bg(&cmd[0], &cmd[1..]);
        }
        return 0;
    }
    if cmd_ok("wlrctl", &["toplevel", "focus", &format!("app_id:{app_id}")]) {
        return 0;
    }
    spawn_bg(&cmd[0], &cmd[1..]);
    0
}

pub fn run_vault(args: &[String]) -> u8 {
    let home = home_dir();
    let cipher = home.join(".local/share/minios-vault.cipher");
    let mount = home.join("Vault");
    let conf = cipher.join("gocryptfs.conf");
    let sub = args.first().map(String::as_str).unwrap_or("status");
    let is_mounted = || cmd_ok("mountpoint", &["-q", &mount.to_string_lossy()]);

    match sub {
        "status" => {
            if !conf.is_file() {
                println!("UNINIT");
            } else if is_mounted() {
                println!("UNLOCKED");
            } else {
                println!("LOCKED");
            }
            0
        }
        "open" => {
            let _ = fs::create_dir_all(&cipher);
            let _ = fs::create_dir_all(&mount);
            if !conf.is_file() {
                println!("=== MiniOS Encrypted Vault Setup (first time) ===");
                if !Command::new("gocryptfs").args(["-init", &cipher.to_string_lossy()]).status().map(|s| s.success()).unwrap_or(false) {
                    return 1;
                }
                println!("Vault initialized. Unlocking ~/Vault...");
            }
            if !is_mounted() {
                if !Command::new("gocryptfs").args([cipher.as_os_str(), mount.as_os_str()]).status().map(|s| s.success()).unwrap_or(false) {
                    return 1;
                }
                println!("UNLOCKED: {}", mount.display());
            } else {
                println!("ALREADY_UNLOCKED: {}", mount.display());
            }
            thread::sleep(Duration::from_millis(600));
            0
        }
        "lock" => {
            if is_mounted() {
                let ok = cmd_ok("fusermount3", &["-u", &mount.to_string_lossy()])
                    || cmd_ok("fusermount", &["-u", &mount.to_string_lossy()]);
                if !ok {
                    return 1;
                }
                println!("LOCKED");
            } else {
                println!("ALREADY_LOCKED");
            }
            0
        }
        "backup" => {
            if !conf.is_file() {
                eprintln!("ERROR: Vault is not initialized ({})", cipher.display());
                return 1;
            }
            let dest = args.get(1).map(PathBuf::from).unwrap_or_else(|| home.join("Backups"));
            let _ = fs::create_dir_all(&dest);
            let ts = cmd_out("date", &["+%Y%m%d-%H%M%S"]).trim().to_string();
            let out = dest.join(format!("minios-vault-{ts}.tar.gz"));
            let parent = cipher.parent().unwrap_or_else(|| Path::new("/"));
            let base = cipher.file_name().unwrap_or_default();
            let ok = Command::new("tar")
                .arg("-C").arg(parent)
                .arg("-czf").arg(&out)
                .arg(base)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !ok {
                return 1;
            }
            let _ = fs::set_permissions(&out, fs::Permissions::from_mode(0o600));
            let sz = cmd_out("du", &["-h", &out.to_string_lossy()]);
            let sz = sz.split_whitespace().next().unwrap_or("?");
            println!("BACKUP_OK: {} ({sz})", out.display());
            0
        }
        _ => {
            eprintln!("Usage: minios-vault [status|open|lock|backup [dest_dir]]");
            1
        }
    }
}

pub fn run_theme() -> u8 {
    let home = home_dir();
    let repo_theme = home.join("myos/config/theme");
    let repo_ff = home.join("myos/config/firefox");
    let conf_dir = home.join(".config/myos");
    for d in [&conf_dir, &home.join(".config/gtk-3.0"), &home.join(".config/gtk-4.0"), &home.join(".config/foot")] {
        let _ = fs::create_dir_all(d);
    }
    let _ = fs::write(conf_dir.join("theme"), "dark\n");
    let tmp_css = conf_dir.join(".style.css.tmp");
    if fs::copy(repo_theme.join("style.css"), &tmp_css).is_ok() {
        let _ = fs::rename(&tmp_css, conf_dir.join("style.css"));
    }
    if repo_theme.join("gtk3-dark.css").is_file() {
        let _ = fs::copy(repo_theme.join("gtk3-dark.css"), home.join(".config/gtk-3.0/gtk.css"));
    }
    let ini = "[Settings]\ngtk-application-prefer-dark-theme=1\ngtk-theme-name=Adwaita-dark\ngtk-icon-theme-name=MiniOS\ngtk-font-name=Google Sans Flex 10\n";
    for ver in ["gtk-3.0", "gtk-4.0"] {
        let _ = fs::write(home.join(".config").join(ver).join("settings.ini"), ini);
    }
    for base in [home.join(".config/mozilla/firefox"), home.join(".mozilla/firefox")] {
        if let Ok(entries) = fs::read_dir(&base) {
            for entry in entries.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if p.is_dir() && name.contains(".default") {
                    let chrome = p.join("chrome");
                    let _ = fs::create_dir_all(&chrome);
                    for f in ["userChrome.css", "userContent.css"] {
                        if repo_ff.join(f).is_file() {
                            let _ = fs::copy(repo_ff.join(f), chrome.join(f));
                        }
                    }
                    let ujs = p.join("user.js");
                    let existing = fs::read_to_string(&ujs).unwrap_or_default();
                    let pref = "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true);";
                    if !existing.contains("toolkit.legacyUserProfileCustomizations.stylesheets") {
                        let sep = if existing.is_empty() || existing.ends_with('\n') { "" } else { "\n" };
                        let _ = fs::write(&ujs, format!("{existing}{sep}{pref}\n"));
                    }
                }
            }
        }
    }
    let _ = cmd_ok("gsettings", &["set", "org.gnome.desktop.interface", "color-scheme", "prefer-dark"]);
    let _ = cmd_ok("gsettings", &["set", "org.gnome.desktop.interface", "gtk-theme", "Adwaita-dark"]);
    let wall = repo_theme.join("wallpaper.png");
    if wall.is_file() {
        let _ = cmd_ok("pkill", &["-x", "swaybg"]);
        spawn_bg("swaybg", &["-i".into(), wall.to_string_lossy().into_owned(), "-m".into(), "fill".into()]);
    }
    println!("THEME_APPLIED=dark");
    0
}

pub fn run_css_build(args: &[String]) -> u8 {
    let check = args.first().map(String::as_str) == Some("--check");
    let theme = home_dir().join("myos/config/theme");
    let parts_dir = theme.join("parts/dark");
    let mut files: Vec<PathBuf> = fs::read_dir(&parts_dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("css"))
        .collect();
    files.sort();
    let mut bundle = String::new();
    for f in files {
        if let Ok(c) = fs::read_to_string(&f) {
            bundle.push_str(&c);
        }
    }
    let target = theme.join("style.css");
    if check {
        let cur = fs::read_to_string(&target).unwrap_or_default();
        if cur != bundle {
            eprintln!("CSS_OUT_OF_SYNC: {} (run myos-ctl css-build)", target.display());
            return 1;
        }
    } else if fs::write(&target, bundle).is_err() {
        return 1;
    }
    println!("CSS_BUILD_OK");
    0
}

pub fn run_dnd(args: &[String]) -> u8 {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let flag = PathBuf::from(dir).join("myos-notify.dnd");
    match args.first().map(String::as_str).unwrap_or("status") {
        "on" => { let _ = fs::write(&flag, "1\n"); println!("DND=on"); 0 }
        "off" => { let _ = fs::remove_file(&flag); println!("DND=off"); 0 }
        "status" => { println!("{}", if flag.exists() { "on" } else { "off" }); 0 }
        _ => { eprintln!("Usage: myos-ctl dnd [on|off|status]"); 1 }
    }
}
