# Append to ~/.bash_profile (or ~/.profile)
# Auto-starts Sway strictly on tty1; tty2..tty6 stay clean text recovery shells.
if [ -z "${DISPLAY:-}" ] && [ -z "${WAYLAND_DISPLAY:-}" ] && [ "$(tty)" = "/dev/tty1" ]; then
    export XDG_CURRENT_DESKTOP=sway
    export XDG_SESSION_TYPE=wayland
    export MOZ_ENABLE_WAYLAND=1
    exec sway
fi
