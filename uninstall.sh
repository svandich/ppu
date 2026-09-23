#!/usr/bin/env bash
# Reverses install.sh. Does not touch ~/.config/ppu/config.toml (your rules)
# unless --purge is passed.
set -euo pipefail

bin_dir="$HOME/.local/bin"
apps_dir="$HOME/.local/share/applications"
icon_dir="$HOME/.local/share/icons/hicolor/scalable/apps"

rm -f "$bin_dir/ppu"
rm -f "$apps_dir/ppu.desktop"
rm -f "$apps_dir/ppu-config.desktop"
rm -f "$icon_dir/ppu.svg"

update-desktop-database "$apps_dir" 2>/dev/null || true
gtk-update-icon-cache "$HOME/.local/share/icons/hicolor" 2>/dev/null || true

echo "Removed ppu binary and desktop entries."

if [[ "${1:-}" == "--purge" ]]; then
  config_dir="${XDG_CONFIG_HOME:-$HOME/.config}/ppu"
  rm -rf "$config_dir"
  echo "Removed config at $config_dir"
else
  echo "Your rules were left in place. Re-run with --purge to remove them too."
fi
