#!/usr/bin/env bash
# Dev-friendly install: builds ppu and installs it for the current user,
# without going through makepkg/pacman. Use packaging/PKGBUILD instead if
# you want a proper Arch package.
set -euo pipefail

cd "$(dirname "$0")"

echo "Building ppu (release)..."
cargo build --release --locked

bin_dir="$HOME/.local/bin"
apps_dir="$HOME/.local/share/applications"
icon_dir="$HOME/.local/share/icons/hicolor/scalable/apps"

install -Dm755 target/release/ppu "$bin_dir/ppu"
install -Dm644 packaging/ppu.desktop "$apps_dir/ppu.desktop"
install -Dm644 packaging/ppu-config.desktop "$apps_dir/ppu-config.desktop"
install -Dm644 assets/ppu.svg "$icon_dir/ppu.svg"

update-desktop-database "$apps_dir" 2>/dev/null || true
gtk-update-icon-cache "$HOME/.local/share/icons/hicolor" 2>/dev/null || true

echo
echo "Installed ppu to $bin_dir/ppu"
if [[ ":$PATH:" != *":$bin_dir:"* ]]; then
  echo "Note: $bin_dir is not on your PATH. Add it to your shell profile."
fi
echo
echo "Next steps:"
echo "  ppu edit           # edit rules"
echo "  ppu register-scheme steam   # route steam:// links through ppu too"
