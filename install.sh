#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

SYSTEM_INSTALL=0
NO_RESTART=0
for arg in "$@"; do
  [[ "$arg" == "--system" ]] && SYSTEM_INSTALL=1
  [[ "$arg" == "--no-restart" ]] && NO_RESTART=1
done

export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
export CARGO_BUILD_JOBS=2

echo "==> Running workspace tests..."
cargo test --workspace

echo "==> Building MiniOS workspace (release, jobs=2)..."
cargo build --release --workspace

echo "==> Installing binaries and helper scripts..."
mkdir -p "$HOME/.local/bin" "$HOME/.config/labwc" "$HOME/.config/sway" \
         "$HOME/.config/myos" "$HOME/.config/foot" "$HOME/.config/mako" \
         "$HOME/.local/share/themes/MiniOS/openbox-3"

BINS=(myos-bar myos-launcher myos-home myos-control myos-monitor myos-files)
SCRIPTS=(minios-css-build minios-health minios-layout minios-lock minios-personalize minios-sec-check minios-theme minios-vault minios-ws)

for p in "${BINS[@]}"; do
  pkill -x "$p" 2>/dev/null || true
done
sleep 0.2

for b in "${BINS[@]}"; do
  install -m 755 "target/release/$b" "$HOME/.local/bin/$b"
  if [[ "$SYSTEM_INSTALL" -eq 1 ]]; then
    sudo install -m 755 "target/release/$b" "/usr/local/bin/$b"
  fi
done

for s in "${SCRIPTS[@]}"; do
  install -m 755 "scripts/$s" "$HOME/.local/bin/$s"
  if [[ "$SYSTEM_INSTALL" -eq 1 ]]; then
    sudo install -m 755 "scripts/$s" "/usr/local/bin/$s"
  fi
done

echo "==> Rebuilding theme CSS bundles..."
./scripts/minios-css-build
echo "==> Installing labwc, Sway (rollback), foot, and theme configs..."
install -m 644 config/labwc/rc.xml "$HOME/.config/labwc/rc.xml"
install -m 644 config/labwc/environment "$HOME/.config/labwc/environment"
install -m 755 config/labwc/autostart "$HOME/.config/labwc/autostart"
install -m 644 config/sway/config "$HOME/.config/sway/config"
install -m 644 config/foot/foot.ini "$HOME/.config/foot/foot.ini"

THEME="dark"
[[ -f "$HOME/.config/myos/theme" ]] && THEME="$(tr -d '[:space:]' < "$HOME/.config/myos/theme")"
if [[ "$THEME" == "light" ]]; then
  install -m 644 config/labwc/themerc-light "$HOME/.local/share/themes/MiniOS/openbox-3/themerc"
  install -m 644 config/mako/config-light "$HOME/.config/mako/config"
  cat config/theme/style.css config/theme/light.css > "$HOME/.config/myos/style.css"
  mkdir -p "$HOME/.config/gtk-3.0" && install -m 644 config/theme/gtk3-light.css "$HOME/.config/gtk-3.0/gtk.css"
else
  install -m 644 config/labwc/themerc-dark "$HOME/.local/share/themes/MiniOS/openbox-3/themerc"
  install -m 644 config/mako/config-dark "$HOME/.config/mako/config"
  install -m 644 config/theme/style.css "$HOME/.config/myos/style.css"
  mkdir -p "$HOME/.config/gtk-3.0" && install -m 644 config/theme/gtk3-dark.css "$HOME/.config/gtk-3.0/gtk.css"
fi

if [[ -d config/icons/MiniOS ]]; then
  mkdir -p "$HOME/.local/share/icons/MiniOS"
  cp -a config/icons/MiniOS/. "$HOME/.local/share/icons/MiniOS/"
  mkdir -p "$HOME/.config/myos/icons"
  install -m 644 config/icons/MiniOS/scalable/apps/{home,terminal,browser,files,monitor,control}.svg "$HOME/.config/myos/icons/"
  if [[ -d config/icons/minios-settings ]]; then
    mkdir -p "$HOME/.local/share/icons/MiniOS/scalable/actions"
    install -m 644 config/icons/minios-settings/*.svg "$HOME/.local/share/icons/MiniOS/scalable/actions/"
    install -m 644 config/icons/minios-settings/minios-settings-appearance-symbolic.svg "$HOME/.local/share/icons/MiniOS/scalable/actions/preferences-desktop-theme-symbolic.svg"
  fi
  gtk-update-icon-cache -f "$HOME/.local/share/icons/MiniOS" >/dev/null 2>&1 || true
fi

if [[ -d config/pcmanfm/actions ]]; then
  mkdir -p "$HOME/.local/share/file-manager/actions"
  install -m 644 config/pcmanfm/actions/*.desktop "$HOME/.local/share/file-manager/actions/"
fi

PROFILE="$HOME/.bash_profile"
touch "$PROFILE"
if ! grep -q 'HOME/.local/bin' "$PROFILE"; then
  printf '\nexport PATH="$HOME/.local/bin:$PATH"\n' >> "$PROFILE"
fi

if [[ "$NO_RESTART" -eq 0 ]]; then
  RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
  WL_DISP="${WAYLAND_DISPLAY:-wayland-0}"
  if [[ -S "$RUNTIME_DIR/$WL_DISP" ]] && (pgrep -u "$USER" -x labwc >/dev/null || pgrep -u "$USER" -x sway >/dev/null); then
    echo "==> Live Wayland session detected ($WL_DISP); restarting shell daemons..."
    export XDG_RUNTIME_DIR="$RUNTIME_DIR"
    export WAYLAND_DISPLAY="$WL_DISP"
    export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=$RUNTIME_DIR/bus}"
    export GSK_RENDERER=cairo
    if pgrep -u "$USER" -x labwc >/dev/null; then
      labwc --reconfigure >/dev/null 2>&1 || true
    fi
    pkill -x mako 2>/dev/null || true
    if command -v mako >/dev/null 2>&1; then
      setsid -f mako >/dev/null 2>&1 < /dev/null
    fi
    for app in myos-bar myos-home myos-launcher; do
      setsid -f "$HOME/.local/bin/$app" >/dev/null 2>&1 < /dev/null
    done
    sleep 0.4
  fi
fi

if [[ "${SYSTEM_INSTALL:-0}" -eq 1 ]] && [[ -f config/polkit/50-minios-networkmanager.rules ]]; then
  sudo install -m 644 config/polkit/50-minios-networkmanager.rules /etc/polkit-1/rules.d/50-minios-networkmanager.rules
fi

if [[ "${SYSTEM_INSTALL:-0}" -eq 1 ]] && [[ -f config/networkmanager/50-minios-privacy.conf ]]; then
  sudo mkdir -p /etc/NetworkManager/conf.d
  sudo install -m 644 config/networkmanager/50-minios-privacy.conf /etc/NetworkManager/conf.d/50-minios-privacy.conf
  sudo nmcli general reload conf >/dev/null 2>&1 || true
fi

echo "==> MiniOS installed! (Use --system to also sync /usr/local/bin)"
