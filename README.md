# MiniOS v2 — True Minimal (`v1.1.0`)

**1 Brain, 3 Shells, 0 Bloat Apps.**
A Dark-only, ultra-lightweight Wayland desktop shell built in **Rust (Edition 2024) + GTK4** on top of **Debian 13 (`trixie`) + `labwc`** (with Sway rollback preserved), engineered to run smoothly on 4 GB RAM older Macs/laptops from an external USB HDD/SSD.

## System Profile (Verified Live)

| Attribute | Verified Specification |
|---|---|
| Base OS & Compositor | Debian 13 (`trixie`) + `labwc` Wayland (`GSK_RENDERER=cairo`) |
| Shell Stack | Rust + `gtk4` (`0.11`) + `gtk4-layer-shell` (`0.9`) — **2 external crates**, `5,837` LOC across `24` `.rs` files |
| Reference Hardware | MacBook Air 2015 (`MacBookAir7,2`), `1440x900` (`126.1 PPI`, scale `1.00`), Intel HD 6000, `3.7 GiB` RAM + `1.9 GiB` `zram0` |
| Live Footprint | **~130 MiB** combined RSS for all 3 shells, **~593–647 MiB** total OS RAM (**3.1–3.2 GiB** available, **0 B** swap) |
| USB HDD Tuning | `ext4 rw,noatime`, `mq-deadline` scheduler, volatile `journald` (`24M`), Firefox disk cache disabled (`128 MiB` RAM cap via `/etc/firefox-esr/minios-hdd.js`), `hid_apple fnmode=3` |

## 4 Core Pillars

1. **Revival OS** — Smooth, refined daily experience on 4 GB RAM hardware with minimal disk I/O and RAM footprint.
2. **Focus / Calm OS** — Opinionated **Dark Glass** only (no Light Mode or customization clutter), built-in Do Not Disturb, and a calm RAM-only Focus Timer.
3. **Portable Personal OS** — Runs from external USB HDD/SSD with `gocryptfs` Encrypted Vault (`minios-vault` + `chmod 600`/`700` encrypted `backup`), `minios-lock` (resets layout to `EN`, locks Vault, clears clipboard), `swayidle` (5m lock / 8m display off / lock before sleep), and `minios-hw-profile` (auto-HiDPI scale & backlight floor).
4. **Command / AI-First OS** — `myos-home` Spotlight (`Alt+Space` / `Super+S` over any window) is the single command center for apps, open windows, files, system controls, Vault, clipboard, screenshots, terminal commands, calculator, and Gemini AI.

## Architecture (5 Crates, 3 Shells, 3 Apps, 10 Scripts)

| Component | Role |
|---|---|
| `myos-bar` | Borderless Dark Glass Top Bar + quick popovers (Wi-Fi, Bluetooth, Volume/Brightness, Battery, Vault, Power, About) + 0px-when-idle dynamic pills (Vault Unlocked amber 1-click lock, Focus Timer indigo `tnum` countdown) |
| `myos-home` | Zen Home & Global Spotlight Overlay (`Alt+Space` / `Super+S`) — single command center ("1 Brain") |
| `myos-launcher` | Centered Floating Dark Glass Pill Dock (`Home`, `Terminal -> foot`, `Firefox -> firefox-esr`, `Files -> pcmanfm`) |
| `myos-core` / `myos-ui` | Shared system backends (NetworkManager, Bluetooth, Audio, Brightness, Battery, Power) & GTK4 Dark Glass helpers |
| Standard Apps (3) | **`firefox-esr`** (Web), **`foot`** (Terminal), **`pcmanfm`** (Files) |
| Helper Scripts (10) | Installed in `/usr/local/bin/`: `minios-ai`, `minios-css-build`, `minios-health`, `minios-hw-profile`, `minios-layout`, `minios-lock`, `minios-sec-check`, `minios-theme`, `minios-vault`, `minios-ws` |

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
| `sys` / `status` / `ip` | Inline live System Status card (RAM, Battery, Uptime, LAN IP + 1-click Copy IP, Vault) |
| `help` / `?cmds` | Inline Spotlight commands & shortcuts cheat-sheet |
| `vault backup` | Archive encrypted Vault cipher to `~/Backups` (`700` dir / `600` archive) |
| `sleep` / `reboot` / `shutdown` | Power actions (`reboot`/`shutdown` show inline confirm card) |

## AI Setup (`scripts/minios-ai`)

Zero-dependency Python 3 stdlib client using `x-goog-api-key` header (`gemini-flash-lite-latest` default with 10s timeout and automatic fallback on HTTP `404`/`429`/`500`/`503`):

```bash
mkdir -p ~/.config/myos
printf '%s\n' 'YOUR_GEMINI_API_KEY' > ~/.config/myos/ai.key
chmod 600 ~/.config/myos/ai.key
```

## Quality, Security & Accessibility

- **Codebase Health (`minios-health`)**: **7/7 PASS** — `49` workspace unit tests, `0` compiler/clippy warnings, `0` `unsafe`, `0` production `unwrap()`/`expect()`/`panic!`, all `.rs` files `<= 1000` LOC, CSS bundle sync verified.
- **Security Hardening (`minios-sec-check`)**: **14/14 PASS** — UFW active, SSH port 22 only (key-only, no root login), AppArmor active, `unattended-upgrades`, Wi-Fi scan MAC randomization, `swayidle` + Vault auto-lock, `ai.key` (`600`), Vault backups (`600`/`700`), Firefox HDD RAM-cache active.
- **UI & WCAG 2.1 AA**: `>= 11px` font floor across all CSS parts, `font-feature-settings: "tnum"` on numeric displays, `:focus-visible`/`:focus-within` rings, AA/AAA Dark Glass contrast.
- **Full Live QA**: **28/28 PASS** — release history tracked in [CHANGELOG.md](CHANGELOG.md).

## Quick Start & Verification

```bash
./install.sh --system      # Test, build release, install to /usr/local/bin, reload live session
scripts/minios-health      # Verify CSS sync, tests, 0 warnings, 0 clippy, 0 unsafe, <=1000 LOC (7/7 PASS)
scripts/minios-sec-check   # Verify Vault, permissions, firewall, idle auto-lock, HDD profile (14/14 PASS)
```
