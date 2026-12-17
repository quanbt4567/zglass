#!/usr/bin/env bash
set -euo pipefail

if [ "$(id -u)" -ne 0 ] && [ -f "/usr/local/bin/zglass" ] && command -v sudo >/dev/null 2>&1; then
    exec sudo bash "$0" "$@"
fi

rm -f /usr/local/bin/zglass \
      /usr/local/share/applications/zglass.desktop \
      /usr/local/share/icons/hicolor/256x256/apps/zglass.png \
      "$HOME/.local/bin/zglass" \
      "$HOME/.local/share/applications/zglass.desktop" \
      "$HOME/.local/share/icons/hicolor/256x256/apps/zglass.png"

echo "Đã gỡ cài đặt zglass."
