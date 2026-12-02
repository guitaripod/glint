#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
binary="${root}/target/release/glint"
runs="${RUNS:-15}"
rect="${RECT:-300,200,500,350}"
out="/tmp/glint-bench.png"

cargo build --release --manifest-path "${root}/Cargo.toml" >/dev/null

median() {
    sort -n | awk '{ values[NR] = $1 } END { if (NR == 0) { print "n/a"; exit } print values[int((NR + 1) / 2)] }'
}

measure() {
    local label="$1"
    shift
    local samples=()
    for _ in $(seq 1 "${runs}"); do
        local start end
        start=$(date +%s%N)
        "$@" >/dev/null 2>&1
        end=$(date +%s%N)
        samples+=("$(( (end - start) / 1000000 ))")
    done
    printf '%-28s %s ms\n' "${label}" "$(printf '%s\n' "${samples[@]}" | median)"
}

measure "area 500x350" "${binary}" area "${rect}" -o "${out}" --no-copy --no-notify
measure "screen 4K" "${binary}" screen -o "${out}" --no-copy --no-notify
measure "full workspace" "${binary}" full -o "${out}" --no-copy --no-notify

overlay=()
for _ in $(seq 1 "${runs}"); do
    start=$(date +%s%N)
    GLINT_SELECT="${rect}" "${binary}" -o "${out}" --no-copy --no-notify >/dev/null 2>&1
    end=$(date +%s%N)
    overlay+=("$(( (end - start) / 1000000 ))")
done

printf '%-28s %s ms\n' "overlay + capture + save" "$(printf '%s\n' "${overlay[@]}" | median)"
rm -f "${out}"
