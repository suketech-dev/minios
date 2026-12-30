# MiniOS v2 — True Minimal

**1 Brain, 3 Shells, 0 Bloat Apps.**
A Dark-only, ultra-lightweight Wayland desktop shell built in **Rust + GTK4** on top of **Debian 13 (`trixie`) + `labwc`**, designed to run smoothly on 4 GB RAM older Macs/laptops from an external USB/SSD.

## 4 Pillars

1. **Revival OS** — Smooth, refined daily experience on 4 GB RAM hardware (tested on MacBook Air 2015, Intel HD 6000).
2. **Focus / Calm OS** — Opinionated Dark Glass default with zero theme/customization clutter.
3. **Portable Personal OS** — Runs from external USB/SSD with built-in `gocryptfs` Encrypted Vault (`minios-vault`) and instant lock/clipboard-clear (`minios-lock`).
4. **Command / AI-First OS** — `myos-home` Spotlight is the single command center for apps, Vault actions, instant math, and web search.

## Architecture (5 Crates, 3 Shell Binaries)

| Crate | Role |
|---|---|
| `myos-core` | Shared system backends (Wi-Fi/NetworkManager, Bluetooth, Audio, Brightness, Battery, Power) |
| `myos-ui` | Shared GTK4 widgets and Shibui Dark Glass helpers |
| `myos-bar` | Top Bar with quick popovers (Wi-Fi, Bluetooth, Volume + Display Brightness, Battery, Encrypted Vault, native Restart/Shut Down dialogs, About MiniOS) |
| `myos-home` | Zen Home & Command Spotlight (`Terminal`, `Firefox`, `Files`, `Open/Lock Vault`, `Lock Screen`, instant calculator, web search) |
| `myos-launcher` | Slim bottom dock (`Home`, `Terminal -> foot`, `Firefox -> firefox-esr`, `Files -> pcmanfm`) |

Standard lightweight apps: **`firefox-esr`** (Web), **`foot`** (Terminal), **`pcmanfm`** (Files).

## Key Directories & Scripts

- `config/theme/parts/dark/` — Modular Dark Glass CSS bundled into `config/theme/style.css` via `scripts/minios-css-build`.
- `config/labwc/` — Primary Wayland compositor config (`rc.xml`, `autostart`, `environment`, `themerc-dark`).
- `scripts/` — `minios-css-build`, `minios-health`, `minios-layout`, `minios-lock`, `minios-sec-check`, `minios-theme`, `minios-vault`, `minios-ws`.

## Quick Start

    ./install.sh --system      # Test, build release, install to /usr/local/bin, reload live session
    scripts/minios-health      # Verify CSS sync, tests, 0 warnings, 0 clippy, 0 unsafe, <=1000 LOC
