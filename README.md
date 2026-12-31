# MiniOS v2 — True Minimal (`v1.0.0`)

**1 Brain, 3 Shells, 0 Bloat Apps.**
A Dark-only, ultra-lightweight Wayland desktop shell built in **Rust + GTK4** on top of **Debian 13 (`trixie`) + `labwc`**, designed to run smoothly on 4 GB RAM older Macs/laptops from an external USB/SSD (~130 MiB combined RAM for all 3 shells).

## 4 Pillars

1. **Revival OS** — Smooth, refined daily experience on 4 GB RAM hardware (tested on MacBook Air 2015, Intel HD 6000, ~593 MiB total OS RAM).
2. **Focus / Calm OS** — Opinionated Dark Glass default with zero theme/customization clutter, built-in Do Not Disturb, and a calm RAM-only Focus Timer.
3. **Portable Personal OS** — Runs from external USB/SSD with built-in `gocryptfs` Encrypted Vault (`minios-vault`), instant lock/clipboard-clear (`minios-lock`), `swayidle` auto-lock, an amber Top Bar Vault indicator, and `minios-hw-profile` (auto-HiDPI & backlight safe floor across laptops).
4. **Command / AI-First OS** — `myos-home` Spotlight (`Alt+Space` / `Super+S` over any window) is the single command center for apps, cached file search, system controls, RAM-only clipboard, screenshots, terminal commands, calculator, and Gemini AI.

## Architecture (5 Crates, 3 Shell Binaries)

| Crate | Role |
|---|---|
| `myos-core` | Shared system backends (Wi-Fi/NetworkManager, Bluetooth, Audio, Brightness, Battery, Power) |
| `myos-ui` | Shared GTK4 widgets and Shibui Dark Glass helpers |
| `myos-bar` | Borderless Dark Glass Top Bar + quick popovers (Wi-Fi, Bluetooth, Volume + Display Brightness, Battery, Vault, Restart/Shut Down, About) + 0px-when-idle dynamic pills (Vault Unlocked amber 1-click lock, Focus Timer `tnum` countdown) |
| `myos-home` | Zen Home & Global Spotlight Overlay (`Alt+Space` / `Super+S`) — single command center ("1 Brain") |
| `myos-launcher` | Centered Floating Dark Glass Pill Dock (`Home`, `Terminal -> foot`, `Firefox -> firefox-esr`, `Files -> pcmanfm`) |

Standard lightweight apps: **`firefox-esr`** (Web), **`foot`** (Terminal), **`pcmanfm`** (Files).

## Spotlight Commands & Shortcuts

| Input / Shortcut | Action |
|---|---|
| `Alt+Space` / `Super+S` | Toggle Global Spotlight Overlay (`Esc` to dismiss) |
| `Super+Space` | Toggle Keyboard Layout (`EN` / `TH` via `minios-layout`) |
| `Super+L` / `Super+Return` | Lock Screen + Vault (`minios-lock`) / Open `foot` Terminal |
| `? <prompt>` | Ask Gemini AI in a scrollable inline Dark Glass card (`Copy` / `Open Gemini Web`) |
| `! <natural language>` | AI Shell Assistant (`minios-ai --cmd`) with preview card (`Run in Terminal` / `Copy` / `Cancel`) |
| `> <command>` | Run command directly in `foot` terminal |
| `w [filter]` / `win [filter]` | Switch directly to any open window (`wlrctl`) |
| `f <query>` (or 3+ chars) | 30s in-memory cached local file search |
| `clip` / `clip <q>` / `clip clear` | RAM-only clipboard history (8 items, never written to disk) |
| `shot` / `shot full` | Screenshot selection (`slurp`+`grim`) or full screen -> clipboard (`wl-copy`) |
| `focus <1..240>[m]` / `focus stop` | RAM-only Focus Timer (`tnum` Top Bar pill) + auto Do Not Disturb (`makoctl`) |
| `vol N` / `mute` / `bright N` / `night on|off` | Audio, display brightness, and 4200K Night Shift (`wlsunset`) |
| `scale <1\|1.25\|1.5\|2\|auto>` | Override or reset HiDPI display scale (`minios-hw-profile`) |
| `sys` / `status` / `ip` | Inline live System Status card (RAM, Battery, Uptime, LAN IP + Copy IP, Vault) |
| `help` / `?cmds` | Inline Spotlight commands & shortcuts cheat-sheet |
| `vault backup` | Archive encrypted Vault cipher to `~/Backups` (`chmod 600`) |
| `sleep` / `reboot` / `shutdown` | Power actions (`reboot`/`shutdown` show inline confirm card) |

## AI Setup (`scripts/minios-ai`)

Zero-dependency Python stdlib client using `x-goog-api-key` header (`gemini-flash-lite-latest` default with 10s timeout and auto-fallback):

```bash
mkdir -p ~/.config/myos
printf '%s\n' 'YOUR_GEMINI_API_KEY' > ~/.config/myos/ai.key
chmod 600 ~/.config/myos/ai.key
```

## Key Directories & Scripts

- `config/theme/parts/dark/` — Modular Dark Glass CSS (`00-base.css`, `10-home-spotlight.css`, `20-zen-shell.css`, `40-zen-popovers.css`) bundled into `config/theme/style.css` via `scripts/minios-css-build`.
- `config/labwc/` — Primary Wayland compositor config (`rc.xml`, `autostart`, `environment`, `themerc-dark`).
- `scripts/` — `minios-ai`, `minios-css-build`, `minios-health`, `minios-hw-profile`, `minios-layout`, `minios-lock`, `minios-sec-check`, `minios-theme`, `minios-vault`, `minios-ws`.

## Quick Start & Verification

```bash
./install.sh --system      # Test, build release, install to /usr/local/bin, reload live session
scripts/minios-health      # Verify CSS sync, tests, 0 warnings, 0 clippy, 0 unsafe, <=1000 LOC (7/7 PASS)
scripts/minios-sec-check   # Verify Vault, permissions, firewall, idle auto-lock (14/14 PASS)
```
