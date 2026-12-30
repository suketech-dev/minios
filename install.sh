#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

SYSTEM_INSTALL=0
for arg in "$@"; do
  [[ "$arg" == "--system" ]] && SYSTEM_INSTALL=1
done

export CARGO_BUILD_JOBS=2

echo "==> Running workspace tests..."
cargo test --workspace

echo "==> Building MiniOS workspace (release, jobs=2)..."
cargo build --release --workspace

echo "==> Installing binaries and helper scripts..."
mkdir -p "$HOME/.local/bin" "$HOME/.config/labwc" "$HOME/.config/sway" \
         "$HOME/.config/myos" "$HOME/.config/foot" \
         "$HOME/.local/share/themes/MiniOS/openbox-3"

BINS=(myos-bar myos-launcher myos-home myos-control)
SCRIPTS=(minios-layout minios-lock minios-personalize minios-theme minios-ws)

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
else
  install -m 644 config/labwc/themerc-dark "$HOME/.local/share/themes/MiniOS/openbox-3/themerc"
fi
[[ -f "$HOME/.config/myos/style.css" ]] || install -m 644 config/theme/style.css "$HOME/.config/myos/style.css"

PROFILE="$HOME/.bash_profile"
touch "$PROFILE"
if ! grep -q 'HOME/.local/bin' "$PROFILE"; then
  printf '\nexport PATH="$HOME/.local/bin:$PATH"\n' >> "$PROFILE"
fi

echo "==> MiniOS installed! (Use --system to also sync /usr/local/bin)"
