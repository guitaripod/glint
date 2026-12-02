#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
binary="${root}/target/release/glint"
rect="${1:-2400,2000,500,350}"
work="$(mktemp -d)"

cargo build --release --manifest-path "${root}/Cargo.toml" >/dev/null

"${binary}" area "${rect}" -o "${work}/reference.png" --no-copy --no-notify
GLINT_SELECT="${rect}" timeout 20 "${binary}" -o "${work}/through-overlay.png" --no-copy --no-notify

reference="$(magick "${work}/reference.png" -format '%[fx:mean]' info:)"
overlay="$(magick "${work}/through-overlay.png" -format '%[fx:mean]' info:)"
rmse="$(magick compare -metric RMSE "${work}/reference.png" "${work}/through-overlay.png" null: 2>&1 || true)"

echo "reference mean : ${reference}"
echo "overlay mean   : ${overlay}"
echo "rmse           : ${rmse}"

rm -rf "${work}"
