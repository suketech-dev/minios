# MiniOS

Lightweight custom Linux desktop shell built on **Debian 13 (`trixie`)**, **labwc**, and **Rust / GTK4**, tuned for a **MacBook Air 2015** (`1440x900`, `4 GB RAM` + `1.9G zram0`, Intel HD Graphics 6000) running from an external USB HDD.

Designed around the **Shibui Zen Glass** Dark & Light design system (**WCAG 2.1 AA verified**).

## Workspace Architecture (8 Crates · 71 Unit Tests)

| Crate | Purpose |
| :--- | :--- |
| `myos-core` | GTK-free core library (audio, battery, brightness, memory, power, detached process helpers, Wi-Fi scan/connect, validation) |
| `myos-ui` | Shared GTK4 CSS hot-reload (`~/.config/myos/style.css` via `gio::FileMonitor`) and icon utilities |
| `myos-bar` | Top Bar (`M` menu, active app title, clock, Wi-Fi Scan & Connect, Bluetooth Scan/Pair/Connect, Sound & output switcher popovers with `Settings…` deep-links) |
| `myos-control` | **System Settings** — 2-pane `920x600` XDG window with 8 categories (`Appearance`, `Display`, `Network & Bluetooth`, `Sound`, `Power & Lock`, `Devices & Input` + `labwc` Trackpad, `Privacy & Security` + Audit & Vault, `System` + Battery Health), bespoke symbolic SVG icons, single-instance `--page <id>` deep-linking, `MINIOS_MODAL_ONLY=1` power modal, and `--blur-wallpaper` CLI |
| `myos-files` | Native Zen Finder file manager with Trash sidebar, QuickLook, archive support, and `gocryptfs` Encrypted Vault integration |
| `myos-home` | Desktop overlay dashboard (clock, greeting, search, system telemetry) |
| `myos-launcher` | Bottom Slim Taskbar / dock and application launcher |
| `myos-monitor` | Native System Monitor (CPU, memory, storage, uptime, processes) |

## Configuration, Icons & Scripts

- `config/theme/parts/{dark,light}/` — Modular Shibui Zen Glass CSS assembled into `config/theme/{style.css,light.css}` via `scripts/minios-css-build` (live hot-reload path: `~/.config/myos/style.css`)
- `config/icons/minios-settings/` — 8 bespoke symbolic SVG category icons installed into the `MiniOS` icon theme
- `config/labwc/{rc.xml,autostart}` — Window rules, shortcuts, touchpad (`naturalScroll`, `tap`), boot-to-lock (`gtklock`), and `swayidle`
- `config/polkit/50-minios-networkmanager.rules` — Allows `netdev`/`sudo` users to run `nmcli dev wifi rescan`
- `scripts/` — `minios-css-build`, `minios-health`, `minios-layout`, `minios-lock`, `minios-personalize`, `minios-sec-check`, `minios-theme`, `minios-vault`, `minios-ws`

## Build, Verify & Install

```bash
export PATH="$HOME/.cargo/bin:$PATH"
./scripts/minios-css-build
cargo test --workspace
cargo build --release --workspace
./scripts/minios-health        # 7/7 checks (CSS sync, tests, -D warnings, clippy, 0 unsafe, <=1000 LOC)
./scripts/minios-sec-check     # 8/8 security posture checks
./install.sh --system
```

### Quick CLI Usage

```bash
myos-control --page network    # Open or switch System Settings directly to a category
minios-theme dark              # Switch system-wide theme (dark | light)
minios-vault status            # Check or manage ~/Vault (status | open | lock)
```

## System Tuning & Security Hardening

- **Memory & I/O:** `/dev/zram0` (`1.9G`), `intel_cpufreq` (`schedutil`), `mq-deadline` (`read_ahead_kb=1024`)
- **Input:** `keyd` (`/etc/keyd/default.conf`) for macOS-style `Cmd` shortcuts + `labwc` libinput touchpad settings
- **Security:** `ufw` (`22/tcp` rate-limited), key-only SSH, least-privilege `sudoers`, `sysctl` hardening, `unattended-upgrades`, `gocryptfs` Encrypted Vault, `gtklock` + `swayidle` + `wlopm`
