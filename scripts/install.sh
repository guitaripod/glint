#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
bin_dir="${HOME}/.local/bin"
applications_dir="${HOME}/.local/share/applications"

cargo build --release --manifest-path "${root}/Cargo.toml"

install -Dm755 "${root}/target/release/glint" "${bin_dir}/glint"
mkdir -p "${applications_dir}"

cat > "${applications_dir}/glint.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=glint
Comment=Fast screenshots for KDE Plasma Wayland
Exec=${bin_dir}/glint
Icon=camera-photo
Terminal=false
Categories=Graphics;Utility;
X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2;
DESKTOP

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${applications_dir}" >/dev/null
fi

echo "installed ${bin_dir}/glint"
