<div align="center">

# MiniOS v1.1.0

**True Minimal Wayland Desktop — 1 Brain, 3 Shells, 0 Bloat Apps.**

<p>
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/version-v1.1.0-111827?style=flat-square" alt="Version v1.1.0"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/rust-Edition%202024-dea584?style=flat-square" alt="Rust Edition 2024"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/GTK4-0.11.5-4a86cf?style=flat-square" alt="GTK4 0.11.5"></a>
  <a href="#system-profile"><img src="https://img.shields.io/badge/Debian-13.8%20trixie-a81d33?style=flat-square" alt="Debian 13.8 trixie"></a>
  <a href="#quality-security--accessibility"><img src="https://img.shields.io/badge/health-7%2F7%20PASS-10b981?style=flat-square" alt="Health 7/7 PASS"></a>
  <a href="#quality-security--accessibility"><img src="https://img.shields.io/badge/security-14%2F14%20PASS-10b981?style=flat-square" alt="Security 14/14 PASS"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/license-MIT-6b7280?style=flat-square" alt="MIT License"></a>
</p>

A Dark-only, ultra-lightweight Wayland desktop shell built in **Rust + GTK4** on top of **Debian 13 (`trixie`) + `labwc`**, engineered to revive 4 GB RAM laptops and run smoothly from an external USB HDD/SSD.

[4 Pillars](#4-core-pillars) · [System Profile](#system-profile) · [Architecture](#architecture) · [Spotlight](#spotlight-commands--shortcuts) · [AI Setup](#ai-setup) · [Quick Start](#quick-start--verification)

</div>

## 4 Core Pillars

| Pillar | Design Goal |
|---|---|
| **Revival OS** | Smooth daily performance on 4 GB RAM hardware (`~129 MiB` for all 3 shells, `~593–647 MiB` total OS RAM, `0 B` swap) with Firefox disk cache moved to a `128 MiB` RAM cap. |
| **Focus / Calm OS** | Opinionated **Dark Glass** only — zero Light Mode or theme-clutter menus, built-in Do Not Disturb, and a calm RAM-only Focus Timer. |
| **Portable Personal OS** | Boots from external USB HDD/SSD with `gocryptfs` Encrypted Vault (`minios-vault` + `600`/`700` encrypted backup), `minios-lock` (EN layout reset, Vault lock, clipboard clear), `swayidle`, and `minios-hw-profile` (auto-HiDPI & backlight floor). |
| **Command / AI-First OS** | **`myos-home` Spotlight** (`Alt+Space` / `Super+S` over any window) is the single command center for apps, open windows, files, system controls, Vault, clipboard, screenshots, terminal commands, calculator, and Gemini AI. |

## System Profile

Verified live on **MacBook Air 2015 (`MacBookAir7,2`)** booting from an external USB HDD:

| Layer | Verified Specification |
|---|---|
| **Base OS & Compositor** | Debian `13.8` (`trixie`) · Kernel `6.12.122+deb13-amd64` · `labwc 0.8.3` (Sway rollback preserved) |
| **Shell Stack** | Rust `1.101.0` (Edition 2024) · `gtk4 0.11.5` (`libgtk4 4.18.6`) · `gtk4-layer-shell 0.9.0` · **2 external crates**, `5,837` LOC (`24` `.rs` files) |
| **Reference Hardware** | Intel Core i5-5250U · Intel HD 6000 · `1440×900` (`126.1 PPI`, scale `1.00`) · `3.7 GiB` RAM + `1.9 GiB` `zram0` |
| **Live Footprint** | **129 MiB** combined 3-shell RSS · **~593–647 MiB** total OS RAM (**3.1–3.2 GiB** available) · **0 B** swap · `< 1%` idle CPU |
| **USB HDD Tuning** | `ext4 rw,noatime` · `mq-deadline` scheduler · `tmpfs /tmp` · volatile `journald` (`24M`) · `/etc/firefox-esr/minios-hdd.js` · `hid_apple fnmode=3` |

## Architecture

MiniOS follows a strict **5 Crates, 3 Shell Binaries, 3 Standard Apps, 10 Helper Scripts** layout:

| Component | Role |
|---|---|
| `myos-bar` | Borderless Dark Glass Top Bar + quick popovers (Wi-Fi, Bluetooth, Volume/Brightness, Battery, Vault, Power, About) + 0px-when-idle dynamic pills (Vault Unlocked amber 1-click lock, Focus Timer indigo `tnum` countdown) |
| `myos-home` | Zen Home & Global Spotlight Overlay (`Alt+Space` / `Super+S`) — single command center ("1 Brain") |
| `myos-launcher` | Centered Floating Dark Glass Pill Dock (`Home`, `Terminal -> foot`, `Firefox -> firefox-esr`, `Files -> pcmanfm`) |
| `myos-core` & `myos-ui` | Shared hardware/system backends (NetworkManager, Bluetooth, Audio, Brightness, Battery, Power) and GTK4 Dark Glass helpers |
| **Standard Apps (3)** | `firefox-esr` (Web), `foot` (Terminal), `pcmanfm` (Files) |
| **Helper Scripts (10)** | `/usr/local/bin/`: `minios-ai`, `minios-css-build`, `minios-health`, `minios-hw-profile`, `minios-layout`, `minios-lock`, `minios-sec-check`, `minios-theme`, `minios-vault`, `minios-ws` |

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
| `shot` / `shot full` | Screenshot selection (`slurp` + `grim`) or full screen to clipboard (`wl-copy`) |
| `focus <1..240>[m]` / `focus stop` | RAM-only Focus Timer (`tnum` Top Bar pill) + auto Do Not Disturb (`makoctl`) |
| `vol N` / `mute` / `bright N` / `night on\|off` | Audio, display brightness, and 4200K Night Shift (`wlsunset`) |
| `scale <1\|1.25\|1.5\|2\|auto>` | Override or reset HiDPI display scale (`minios-hw-profile`) |
| `sys` / `status` / `ip` | Inline live System Status card (RAM, Battery, Uptime, LAN IP + 1-click Copy IP, Vault) |
| `help` / `?cmds` | Inline Spotlight commands & shortcuts cheat-sheet |
| `vault backup` | Archive encrypted Vault cipher to `~/Backups` (`700` dir / `600` archive) |
| `sleep` / `reboot` / `shutdown` | Power actions (`reboot` / `shutdown` show inline confirm card) |

## AI Setup

`scripts/minios-ai` is a zero-dependency Python 3 stdlib client using the `x-goog-api-key` header (`gemini-flash-lite-latest` default, 10s timeout, automatic fallback on HTTP `404`/`429`/`500`/`503`):

```bash
mkdir -p ~/.config/myos
printf '%s\n' 'YOUR_GEMINI_API_KEY' > ~/.config/myos/ai.key
chmod 600 ~/.config/myos/ai.key
```

## Quality, Security & Accessibility

- **Codebase Health (`minios-health`)**: **7/7 PASS** — `49` workspace unit tests, `0` compiler/clippy warnings, `0` `unsafe`, `0` production `unwrap()`/`expect()`/`panic!`, all `.rs` files `<= 1000` LOC, CSS bundle sync verified.
- **Security Hardening (`minios-sec-check`)**: **14/14 PASS** — UFW active, SSH port 22 only (key-only, no root login), AppArmor active, `unattended-upgrades`, Wi-Fi scan MAC randomization, `swayidle` + Vault auto-lock, `ai.key` (`600`), Vault cipher/backups (`700`/`600`), Firefox HDD RAM-cache active.
- **UI & WCAG 2.1 AA**: `>= 11px` font floor across all CSS parts, `font-feature-settings: "tnum"` on numeric displays, `:focus-visible`/`:focus-within` rings, AA/AAA Dark Glass contrast.
- **Full Live QA**: **28/28 PASS** — full release history in [CHANGELOG.md](CHANGELOG.md).

## Quick Start & Verification

```bash
./install.sh --system      # Test, build release, install to /usr/local/bin, reload live session
scripts/minios-health      # Verify CSS sync, tests, 0 warnings, 0 clippy, 0 unsafe, <=1000 LOC (7/7 PASS)
scripts/minios-sec-check   # Verify Vault, permissions, firewall, idle auto-lock, HDD profile (14/14 PASS)
```
