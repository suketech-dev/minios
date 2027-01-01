<div align="center">

<img src="assets/banner.svg" width="100%" alt="Minos Desktop System">

### True Minimal Wayland Desktop
**1 Brain · 3 Shells · 0 Bloat Apps**

<p>
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/Minos-v1.5.0-6366f1?style=flat-square" alt="Minos v1.5.0"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-2024-18181b?style=flat-square&logo=rust&logoColor=dea584" alt="Rust 2024"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/GTK4-0.11.5-18181b?style=flat-square&logo=gtk&logoColor=60a5fa" alt="GTK4 0.11.5"></a>
  <a href="#system-profile"><img src="https://img.shields.io/badge/Debian-13.8-18181b?style=flat-square&logo=debian&logoColor=f87171" alt="Debian 13.8"></a>
  <a href="#system-profile"><img src="https://img.shields.io/badge/Wayland-labwc-18181b?style=flat-square&logo=wayland&logoColor=fbbf24" alt="Wayland labwc"></a>
</p>

[Quick Start](#quick-start--verification) · [Pillars](#4-core-pillars) · [Spotlight](#spotlight-1-brain) · [Architecture](#architecture) · [System Profile](#system-profile) · [AI Setup](#ai-setup)

<br>

| 3 Shells | OS RAM | Swap | Live QA |
| :---: | :---: | :---: | :---: |
| **129 MiB** | **~593–647 MiB** | **0 B** | **28/28** |

</div>

## Quick Start & Verification

```bash
./install.sh --system      # Test, build release, install to /usr/local/bin, reload live session
scripts/minios-health      # Verify CSS sync, tests, 0 warnings, 0 clippy, 0 unsafe, <=1000 LOC (7/7 PASS)
scripts/minios-sec-check   # Verify Vault, permissions, firewall, idle auto-lock, HDD profile (14/14 PASS)
```

## 4 Core Pillars

<table>
  <tr>
    <td width="50%" valign="top">
      <h3 align="left"><img src="assets/icons/revival.svg" width="20" height="20" alt=""> Revival OS</h3>
      Gives 4 GB RAM older Macs and laptops 5+ more years of smooth daily use. Runs in <b>~593–647 MiB</b> total OS RAM (<b>129 MiB</b> for all 3 shells, <b>0 B</b> swap) with Firefox disk cache moved to a <code>128 MiB</code> RAM cap.
    </td>
    <td width="50%" valign="top">
      <h3 align="left"><img src="assets/icons/focus.svg" width="20" height="20" alt=""> Focus / Calm OS</h3>
      Opinionated <b>Dark Glass</b> only — zero Light Mode toggles or theme clutter. Built-in Do Not Disturb and a calm RAM-only Focus Timer with tabular numerals (<code>tnum</code>) on the Top Bar.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3 align="left"><img src="assets/icons/portable.svg" width="20" height="20" alt=""> Portable Personal OS</h3>
      Boots cleanly from an external USB HDD/SSD with built-in <code>gocryptfs</code> Encrypted Vault (<code>minios-vault</code> + <code>600</code>/<code>700</code> encrypted backup), <code>minios-lock</code>, <code>swayidle</code> auto-lock, and <code>minios-hw-profile</code> (auto-HiDPI &amp; backlight floor).
    </td>
    <td width="50%" valign="top">
      <h3 align="left"><img src="assets/icons/command.svg" width="20" height="20" alt=""> Command / AI-First OS</h3>
      <b><code>myos-home</code> Spotlight</b> (<code>Alt+Space</code> / <code>Super+S</code> over any window) is the single command center for apps, open windows, files, system controls, Vault, clipboard, screenshots, terminal commands, calculator, and Gemini AI.
    </td>
  </tr>
</table>

## Spotlight ("1 Brain")

Core shortcuts: **`Alt+Space`** / **`Super+S`** (Spotlight) · **`Super+Space`** (EN/TH layout) · **`Super+L`** (Lock + Vault) · **`Super+Return`** (`foot` Terminal)

<details open>
<summary><b>All Spotlight Commands (click to collapse)</b></summary>

| Input | Action |
|---|---|
| `? <prompt>` | Ask Gemini AI (opt-in `@clip` / `@sys` / `@win`, 4-turn RAM memory + `New Chat`; zero-prefix questions auto-detected) |
| `do <task>` | AI Native OS Actions (allowlisted safe commands, inline preview & `Apply Actions`, no bash) |
| `g <text>` | Local content grep inside `~/Documents` & `~/myos` (skips Vault) |
| `work` / `chill` | 1-word Macros (`~/.config/myos/macros.conf` customizable) |
| `#hex` / `0xff` / `32c to f` / `15% of 2400` | Instant local converter & calculator (fuzzy + RAM frecency + EN/TH intents) |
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

</details>

## Architecture

```mermaid
flowchart LR
    LABWC["labwc 0.8.3 (Wayland)"] --> BAR["myos-bar (Top Bar & Popovers)"]
    LABWC --> HOME["myos-home (Spotlight 1 Brain)"]
    LABWC --> DOCK["myos-launcher (Pill Dock)"]
    BAR --> CORE["myos-core + myos-ui (Rust 2024 / GTK4 0.11.5)"]
    HOME --> CORE
    DOCK --> CORE
    HOME --> AI["minios-ai (Gemini API)"]
    HOME --> VAULT["minios-vault (gocryptfs)"]
    DOCK --> APPS["firefox-esr · foot · pcmanfm"]
```

<details>
<summary><b>Component roles</b></summary>

| Component | Role |
|---|---|
| **`myos-bar`** | Borderless Dark Glass Top Bar + popovers (Wi-Fi, Bluetooth, Volume/Brightness, Battery, Vault, Power, About) + 0px-when-idle status pills (Vault amber 1-click lock, Focus indigo countdown) |
| **`myos-home`** | Zen Home & Global Spotlight Overlay (`Alt+Space` / `Super+S`) — unified command center ("1 Brain") |
| **`myos-launcher`** | Symmetrical Floating Dark Glass Pill Dock (`Home`, `Terminal -> foot`, `Firefox -> firefox-esr`, `Files -> pcmanfm`) |
| **`myos-core` & `myos-ui`** | Shared system backends (NetworkManager, Bluetooth, Audio, Brightness, Battery, Power) & GTK4 Dark Glass helpers (`5,837` LOC total) |
| **Standard Apps (3)** | `firefox-esr` (Web) · `foot` (Terminal) · `pcmanfm` (Files) |
| **Helper Scripts (10)** | `/usr/local/bin/`: `minios-ai`, `minios-css-build`, `minios-health`, `minios-hw-profile`, `minios-layout`, `minios-lock`, `minios-sec-check`, `minios-theme`, `minios-vault`, `minios-ws` |

</details>

## System Profile

<details>
<summary><b>Verified hardware and software</b></summary>

Verified live on **MacBook Air 2015 (`MacBookAir7,2`)** booting from an external USB HDD:

| Layer | Verified Specification |
|---|---|
| **OS & Kernel** | Debian `13.8` (`trixie`) · Kernel `6.12.122+deb13-amd64` · `labwc 0.8.3` (Sway rollback preserved) |
| **Rust & GTK4 Stack** | `rustc 1.101.0` (Edition 2024) · `gtk4 0.11.5` (`libgtk4 4.18.6`) · `gtk4-layer-shell 0.9.0` · **2 external crates** |
| **Hardware** | Intel Core i5-5250U · Intel HD 6000 · `1440×900` (`126.1 PPI`, scale `1.00`) · `3.7 GiB` RAM + `1.9 GiB` `zram0` |
| **Live Footprint** | **129 MiB** combined 3-shell RSS · **~593–647 MiB** OS RAM (**3.1–3.2 GiB** free) · **0 B** swap · `< 1%` idle CPU |
| **USB HDD Tuning** | `ext4 rw,noatime` · `mq-deadline` · `tmpfs /tmp` · `usbcore.autosuspend=-1` · volatile `journald` · `/etc/firefox-esr/minios-hdd.js` |

</details>

## AI Setup

`scripts/minios-ai` is a zero-dependency Python 3 stdlib client using the `x-goog-api-key` header (`gemini-flash-lite-latest` default, 10s timeout, automatic fallback on HTTP `404`/`429`/`500`/`503`):

```bash
mkdir -p ~/.config/myos
printf '%s\n' 'YOUR_GEMINI_API_KEY' > ~/.config/myos/ai.key
chmod 600 ~/.config/myos/ai.key
```

## Quality, Security & Accessibility

<p>
  <a href="#quality-security--accessibility"><img src="https://img.shields.io/badge/Health-7%2F7%20PASS-059669?style=flat-square" alt="Health 7/7 PASS"></a>
  <a href="#quality-security--accessibility"><img src="https://img.shields.io/badge/Security-14%2F14%20PASS-059669?style=flat-square" alt="Security 14/14 PASS"></a>
  <a href="#quality-security--accessibility"><img src="https://img.shields.io/badge/Live%20QA-28%2F28%20PASS-059669?style=flat-square" alt="Live QA 28/28 PASS"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/External%20Crates-2%20Only-4078c0?style=flat-square" alt="2 External Crates"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/License-MIT-6b7280?style=flat-square" alt="MIT License"></a>
</p>

- **Codebase Health (`minios-health`)**: **7/7 PASS** — `49` workspace unit tests, `0` compiler/clippy warnings, `0` `unsafe`, `0` production `unwrap()`/`expect()`/`panic!`, all `.rs` files `<= 1000` LOC, CSS bundle sync verified.
- **Security Hardening (`minios-sec-check`)**: **14/14 PASS** — UFW active, SSH port 22 only (key-only, no root login), AppArmor active, `unattended-upgrades`, Wi-Fi scan MAC randomization, `swayidle` + Vault auto-lock, `ai.key` (`600`), Vault cipher/backups (`700`/`600`), Firefox HDD RAM-cache active.
- **UI & WCAG 2.1 AA**: `>= 11px` font floor, `font-feature-settings: "tnum"` on numeric displays, `:focus-visible`/`:focus-within` rings, AA/AAA Dark Glass contrast.
- **Full Live QA**: **28/28 PASS** — release history in [CHANGELOG.md](CHANGELOG.md).

<div align="center">
<br>
<img src="config/theme/icons/apps/minios.svg" width="48" alt="Minos">
<br>
<sub>Minos v1.5.0 · MIT License</sub>
</div>
