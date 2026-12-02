#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
binary="${root}/target/release/glint"
rect="${1:-300,200,500,350}"
work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

cargo build --release --manifest-path "${root}/Cargo.toml" >/dev/null

info="$("${binary}" screen -v -o "${work}/screen.png" --no-copy --no-notify 2>&1 \
    | grep -o '[0-9]*×[0-9]* @ [0-9.]*×')"
scale="${info##*@ }"
scale="${scale%×}"

trace="$(GLINT_SELECT="${rect}" GLINT_AUTOCONFIRM=1 GLINT_TRACE=1 \
    "${binary}" -o "${work}/overlay.png" --no-copy --no-notify 2>&1)"

stage() {
    printf '%s\n' "${trace}" | sed -n "s/.*stage $1 at \([0-9]*\) ms.*/\1/p" | tail -1
}

expected="$(python3 - "${rect}" "${scale}" <<'PY'
import sys

x, y, width, height = (float(value) for value in sys.argv[1].split(","))
scale = float(sys.argv[2])
print(f"{round(width * scale)}x{round(height * scale)}")
PY
)"
actual="$(magick identify -format '%wx%h' "${work}/overlay.png")"
captured="$(stage captured)"
presented="$(stage presented)"
mean="$(magick "${work}/overlay.png" -format '%[fx:mean]' info:)"

[ "${actual}" = "${expected}" ] || {
    echo "size mismatch: overlay ${actual}, selection ${expected} at ${scale}x"
    exit 1
}
[ -n "${captured}" ] && [ -n "${presented}" ] && [ "${captured}" -lt "${presented}" ] || {
    echo "capture must precede present (captured=${captured:-?} presented=${presented:-?})"
    exit 1
}
python3 -c "import sys; sys.exit(0 if float('${mean}') > 0.001 else 1)" || {
    echo "overlay exported a blank image (mean ${mean})"
    exit 1
}

echo "overlay export : ${actual} at ${scale}x, mean ${mean}"
echo "ordering       : captured ${captured} ms, presented ${presented} ms, exported after"
echo "pass"
