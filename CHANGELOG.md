## [1.5.1] - 2027-01-03

### Added
- **Unified 8-Icon Minos Squircle Set**: Completed gradient squircle + glass rim icon suite (`home`, `terminal`, `browser` cobalt, `files` amber, `code` indigo, `notes` sage, `settings` titanium, `vault` amethyst) synced across repo, `~/.config/myos/icons/`, and Spotlight.
- **Native Companion Apps Integration**: Wired `myos-files`, `myos-code`, and `myos-notes` into `myos-launcher` (6-icon taskbar) and `myos-home` Spotlight with Thai/English keywords.
- **Looped Thai Typography**: Switched Thai fallback in `config/fontconfig/fonts.conf` to Google's `Noto Sans Thai Looped` paired with `Google Sans Flex` and `Google Sans Code`.

### Changed
- **Dynamic Island**: Locked center Dynamic Island to pure borderless `#000000` across all states including hover/active.
- **GTK3 FileChooser Portal**: Styled `xdg-desktop-portal-gtk` with Dark Glass `#141620` and Indigo `#6366f1` selection.
- **Touchpad Tuning**: Refined `config/labwc/rc.xml` to `pointerSpeed = -0.05` and `scrollFactor = 0.75`.
- **Zen Home & Settings**: Simplified Home to 3 borderless ghost actions, raised Spotlight opacity to `0.92`, fixed GTK4 slider warnings, added live Vault status refresh, and enabled `SpawnFlags::SEARCH_PATH` in `myos-term -e`.

### Fixed
- **MPRIS UTF-8 Decoding**: Decoded `busctl` octal UTF-8 escape sequences for Thai/Korean/Unicode media titles in `myos-core`.

# Changelog — Minos (True Minimal)

## v1.5.0 (2027-01-02)
- **Center Dynamic Island (Phase 1 & 2)**: Added single-frame center pill on `myos-bar` (`island.rs`, `island_media.rs`, `60-dynamic-island.css`, `scripts/minios-osd`) with horizontal `GtkRevealer` HUD (Volume/Mute, Screen Brightness, Keyboard Backlight, Battery), async `busctl --user` MPRIS Live Media pill + Now Playing card (`myos-core/src/media.rs`), and centered Dark Glass Calendar popover.
- **Win11-Style Full-Width Dark Glass Taskbar (`myos-launcher`)**: Upgraded the bottom dock to an edge-to-edge full-width Dark Glass taskbar anchored Left+Right+Bottom with centered icons, soft Indigo active tint, and `#6366f1` underline indicator.
- **Zen Home Phase H1 (`myos-home`)**: Added live Ambient Status Subtitle (`Date · RAM % · Battery %`) and 5 auto-hiding Quick Action Chips (`Ask AI`, `Work`, `Chill`, `Status`, `Settings`) beneath the `460px` centered Spotlight bar.
- **Unified Dark Glass Popovers & Calendar Polish**: Standardized all 5 Top Bar popovers (`M` Menu, Calendar, Wi-Fi, Bluetooth, Control/Sound) to opaque `rgba(16, 18, 26, 0.97)` Dark Glass, Indigo sliders/active rows, Sage switches, and rounded `8px` `#6366f1` GTK4 Calendar selected day cells.

## v1.4.1 (2027-01-02)
- **OS-Wide Dark Glass Unification**: Standardized Cool Dark Glass canvas (`#10121a`), elevated surfaces (`#141620`/`#1a1d2a`), Indigo accent (`#6366f1`), Sage active toggles (`#5d9b7e`), and `14px`/`16px` radii across `myos-bar`, `myos-settings`, `myos-term`, `labwc`, `mako`, `pcmanfm`, and Firefox ESR.
- **Top Bar `M` Menu Redesign**: Rebuilt the system menu with a single outer frame, hairline dividers, live RAM/Uptime status hero, compact 4-column Power Dock, and a frameless high-contrast Dark Glass confirmation modal.
- **Settings & Terminal Visual Polish**: Matched `myos-settings` switches, sliders, and scale pills to the Wi-Fi popover style, and matched `myos-term` VTE canvas to `#10121a` with Indigo active tab outlines.
- **Standard Apps Theming**: Added native Minos Dark Glass `userChrome.css`/`userContent.css` for Firefox ESR (tabs, URL bar, bookmarks bar, New Tab) and cleaned up `gtk3-dark.css` for `pcmanfm` (Indigo pathbar/selection, hairline sidebar separators, flat statusbar).

## v1.4.0 (2027-01-02)
- **Native Dark Glass Terminal (`myos-term`)**: Added Rust + GTK4 + VTE4 terminal with multi-tab support, scrollback search, font zoom, `-e <cmd>`, and `Ctrl+Shift+K` AI Command Bar with Safety Guard, integrated into Dock, Spotlight, and `labwc`.
- **System Settings (`myos-settings`)**: Added 2-pane Dark Glass Settings app across 7 sections (Display & Appearance, Sound, Network & Bluetooth, Power & Lock with live `swayidle` toggle, Input & Touchpad editing `labwc/rc.xml`, Privacy & AI with `0600` masked key manager, and System & About), integrated into Top Bar `M` menu and Spotlight.
- **Display Wake & Top Bar Polish**: Switched `swayidle` screen sleep from `wlopm` to `brightnessctl -s set 0` / `brightnessctl -r` to eliminate `ngl` wake flicker, and aligned Top Bar Vault/Focus pills to flat icon style.
- **Codebase Refactor (R1–R4)**: Removed all stale `GSK_RENDERER=cairo` overrides across shells, extracted shared `myos-core` modules (`sysinfo`, `bluetooth`, `vault`), split `quick_popovers.rs` (`wifi_popover.rs` + `control_popover.rs`) and `myos-home/src/main.rs` (`search.rs`), and removed duplicate `about_ui.rs` (all `.rs` files <= 572 LOC, `8/8` health PASS).

## v1.3.0 (2027-01-01)
- **GPU Rendering & iOS Spring Motion**: Switched all 3 GTK4 shells (`myos-bar`, `myos-home`, `myos-launcher`) to `GSK_RENDERER=ngl` on Intel HD 6000 (0 GL errors) and added GPU-friendly spring micro-transitions (`config/theme/parts/dark/50-fluid-motion.css`).
- **Firefox & Trackpad Fluidity**: Enabled native Wayland (`MOZ_ENABLE_WAYLAND=1`), GPU WebRender, Intel VA-API, Mass-Spring-Damper scroll physics + overscroll bounce, idle-I/O `libxul.so` page-cache pre-warm on boot, and tuned `libinput` touchpad physics.
- **Zero-Blocking UI & Spotlight UX**: Made `myos-bar` EN/TH layout polling/toggle fully async (`gio::spawn_blocking`), upgraded Spotlight file cache to background pre-warm + stale-while-revalidate (`< 1ms` RAM lookup), and added automatic `Layer::Overlay` dismiss when a new app window opens.
- **Codebase & Health Guardrails**: Split `myos-bar` into `power_menu.rs` and `status_poll.rs` (`main.rs` `864` → `371` LOC), constrained Vault/Focus pills cleanly inside the `26px` Top Bar island, and added Check #8 (live brand icon `cmp -s` sync) to `scripts/minios-health` (`8/8 PASS`).

## v1.2.0 (2027-01-01)
- **Minos Brand & Visual Identity (r8)**: Rebranded user-facing OS name to Minos, deployed isometric 3D M vector logo pack (`#6366f1` indigo), refreshed `README.md` with custom pillar icons, and synced `gtklock` avatar (`686 B`) in `install.sh`.
- **Spotlight Intelligence Phase 1**: Added subsequence fuzzy matching + RAM frecency (`fuzzy.rs`), instant local converter (`convert.rs`: units, bases, percentages, `#hex` RGB), and bilingual EN/TH natural-language intents.
- **Spotlight Intelligence Phase 2**: Added opt-in context-aware AI (`@clip`, `@sys`, `@win`), 4-turn RAM-only multi-turn history with `New Chat`, and a 2-step Safety Guard for dangerous `!` shell commands (`ai_ctx.rs`).
- **Spotlight Intelligence Phase 3**: Added zero-prefix smart AI fallback, file `mtime` recency + `.ext` filtering (`f .rs`), and 1-word Macros (`macros.rs`: `work`/`chill` + `~/.config/myos/macros.conf`).
- **Spotlight Intelligence Phase 4**: Added local content grep (`g <text>`, skips Vault) and structured AI Native Actions (`do <task>` via `minios-ai --action` with strict safe allowlist preview).

## v1.1.0
- Upgrade Rust workspace from Edition 2021 to Edition 2024 (`rustc 1.101.0`, `let`-chains cleanup).
- Upgrade GUI stack to `gtk4 0.11.5`, `gtk4-layer-shell 0.9.0`, `glib`/`gio` `0.22.11`, and `gdk4`/`gsk4` `0.11.5`.

## v1.0.1
- Fix `install.sh` to install `gtklock-dark.css` and `gtklock-layout.xml` into `~/.config/myos/` for fresh installs.
- Harden `scripts/minios-ai` against empty `candidates` lists and fall back on HTTP `404`.
- Apply `umask 077` before `mkdir -p` in `scripts/minios-vault backup`.

## v1.0.0 (2027-01-01)
- First stable release of MiniOS v2 — True Minimal ("1 Brain, 3 Shells, 0 Bloat Apps").
- Verified on MacBook Air 2015 (`MacBookAir7,2`, USB HDD): ~593 MiB OS RAM, 0 B swap, `minios-health` 7/7 PASS, `minios-sec-check` 14/14 PASS.

## v0.9.0
- Remove dead Light Mode and v1 config files (Dark-only hygiene)
- Harden `minios-sec-check` with `ai.key` (600), Vault backup (600), and Firefox HDD profile checks
- Add unit tests for Spotlight `w` window-switcher parser (`parse_toplevel_list`)

## v0.8.0
- Added Spotlight Window Switcher (`w [filter]` / `win [filter]` via `wlrctl`).
- Synced workspace crate versions (`Cargo.toml`) and `About MiniOS` dialog to `v0.8.0`.
- Added `CHANGELOG.md`.

## v0.7.0
- Added Spotlight `sys` / `status` / `ip` live Dark Glass status card with 1-click `Copy IP`.
- Verified `chmod 600` encrypted `minios-vault backup` archive generation.
- Moved Firefox disk cache to 128 MiB RAM cap (`/etc/firefox-esr/minios-hdd.js`) for USB HDD smoothness.

## v0.6.0
- Extracted Spotlight inline cards into `crates/myos-home/src/cards.rs` (`main.rs` 890 -> 686 LOC).
- Added Spotlight `vault backup` / `backup vault` command.

## v0.5.0
- Added Spotlight `help` / `?cmds` inline Dark Glass cheat-sheet.
- Extracted `crates/myos-bar/src/status_pills.rs` (`main.rs` 964 -> 868 LOC) and unified `myos_core::focus_timer_path()`.
- Fixed `scripts/minios-theme` wallpaper path and added encrypted `minios-vault backup`.

## v0.4.0
- Added `scripts/minios-hw-profile` (auto-HiDPI PPI scaling & backlight safe floor) + Spotlight `scale <1|1.25|1.5|2|auto>`.

## v0.3.0
- Added 0px-when-idle Top Bar Vault Unlocked amber indicator (1-click lock) and RAM-only Focus Timer (`focus <mins>` / `stop`) with `tnum` countdown pill.
- Removed 468 lines of dead v1 CSS and extracted `10-home-spotlight.css`.

## v0.2.0 – v0.2.2
- Rebuilt MiniOS v2 ("1 Brain, 3 Shells, 0 Bloat Apps"): borderless Dark Glass Top Bar, Floating Pill Dock, Global Spotlight Overlay (`Alt+Space` / `Super+S`), 30s cached file search, `?` Gemini AI card, `!` AI Shell Assistant, RAM-only `clip` history, `shot` / `shot full`, and `focus` DND.
