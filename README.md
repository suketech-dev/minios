# MiniOS

Lightweight custom Linux desktop shell built on **Debian 13 (trixie)**, **labwc**, and **Rust / GTK4**, tuned for a MacBook Air 2015 (1440x900, 4 GB RAM, Intel HD Graphics 6000) running from an external USB HDD.

## Architecture

| Crate | Purpose |
| :--- | :--- |
| myos-core | GTK-free core library (audio, battery, brightness, memory, power, wifi, validation) |
| myos-ui | Shared GTK4 CSS hot-reload (gio::FileMonitor) and icon utilities |
| myos-bar | Top bar (M power/about menu, status indicators, clock) |
| myos-control | V6 Liquid Glass Control Center & Settings (Wi-Fi, Bluetooth, Theme, sliders, Personalize) |
| myos-home | Desktop overlay dashboard (clock, search, system telemetry, workspace links) |
| myos-launcher | Bottom dock and application launcher |

### Configuration & Scripts
- config/theme/{style.css,light.css} — System-wide V6 Liquid Glass (Dark & Light)
- config/labwc/rc.xml — Window rules, shortcuts, right-side window buttons (:iconify,max,close)
- scripts/ — minios-theme, minios-personalize, minios-lock, minios-layout, minios-ws

## Build, Test & Install

    export PATH="$HOME/.cargo/bin:$PATH"
    cargo test --workspace
    cargo build --release --workspace
    ./install.sh --system

## System Tuning & Hardening
- **Memory & I/O:** /dev/zram0 (1.9G), intel_cpufreq (schedutil), mq-deadline (read_ahead_kb=1024)
- **Input:** keyd (/etc/keyd/default.conf) for macOS-style Cmd shortcuts
- **Security:** ufw (22/tcp rate-limited), key-only SSH, sysctl hardening, unattended-upgrades, swayidle + wlopm
