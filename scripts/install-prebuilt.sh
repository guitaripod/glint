#!/bin/sh
set -eu

prefix="${PREFIX:-$HOME/.local}"

install -Dm755 glint "$prefix/bin/glint"
mkdir -p "$prefix/share/applications"
sed "s|@EXEC@|$prefix/bin/glint|" glint.desktop.in > "$prefix/share/applications/glint.desktop"
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$prefix/share/applications" >/dev/null 2>&1 || true
fi
printf 'installed %s/bin/glint\n' "$prefix"
