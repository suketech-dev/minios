#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

export CARGO_BUILD_JOBS=2

echo "==> Running myos-core unit tests..."
cargo test -p myos-core

echo "==> Building MiniOS workspace (release, jobs=2)..."
cargo build --release --workspace

echo "==> Installing binaries to ~/.local/bin..."
mkdir -p "$HOME/.local/bin" "$HOME/.config/sway" "$HOME/.config/myos"
install -m 755 target/release/myos-bar "$HOME/.local/bin/myos-bar"
install -m 755 target/release/myos-launcher "$HOME/.local/bin/myos-launcher"
install -m 755 target/release/myos-control "$HOME/.local/bin/myos-control"

echo "==> Installing Sway config and GTK4 CSS..."
[ -f "$HOME/.config/sway/config" ] && cp -f "$HOME/.config/sway/config" "$HOME/.config/sway/config.bak"; install -m 644 config/sway/config "$HOME/.config/sway/config"
[ -f "$HOME/.config/myos/style.css" ] && cp -f "$HOME/.config/myos/style.css" "$HOME/.config/myos/style.css.bak"; install -m 644 config/theme/style.css "$HOME/.config/myos/style.css"

PROFILE="$HOME/.bash_profile"
touch "$PROFILE"
if ! grep -q 'HOME/.local/bin' "$PROFILE"; then
    printf '\nexport PATH="$HOME/.local/bin:$PATH"\n' >> "$PROFILE"
fi
if ! grep -q 'exec sway' "$PROFILE"; then
    printf '\n' >> "$PROFILE"
    cat config/profile/tty1-sway.sh >> "$PROFILE"
fi

echo "==> MiniOS installed! Log out and log in on tty1 to auto-start Sway (tty2 stays recovery)."
