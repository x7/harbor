#!/bin/sh
set -e
here=$(cd "$(dirname "$0")" && pwd)
share=${XDG_DATA_HOME:-$HOME/.local/share}

install -Dm755 "$here/harbor" "$HOME/.local/bin/harbor"
install -Dm644 "$here/harbor.png" "$share/icons/hicolor/512x512/apps/harbor.png"
install -Dm644 "$here/harbor.desktop" "$share/applications/harbor.desktop"
sed -i "s|^Exec=harbor|Exec=$HOME/.local/bin/harbor|" "$share/applications/harbor.desktop"
echo "Harbor is in your app menu now."
