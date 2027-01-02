#!/usr/bin/env bash
# Renders the listing images from listing.html. Needs Chromium and Noto Color Emoji.
set -euo pipefail
cd "$(dirname "$0")"
chromium=${CHROMIUM:-chromium}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

render() { # section, width, height, file name
    "$chromium" --headless --disable-gpu --hide-scrollbars --force-device-scale-factor=1 \
        --user-data-dir="$tmp/$4" --window-size="$2,$3" --virtual-time-budget=3000 \
        --screenshot="$PWD/$4.png" "file://$PWD/listing.html#$1" 2>/dev/null
}

jobs=()
run() {
    render "$@" & jobs+=($!)
    # Four at a time.
    if (( ${#jobs[@]} == 4 )); then finish; fi
}
finish() {
    for job in "${jobs[@]}"; do wait "$job"; done
    jobs=()
}

run cover 1260 1000 cover-1260x1000
run cover 1920 480 banner-1920x480
n=1
for section in cover info insert timing themes start; do
    run "$section" 1920 1080 "wide-$n-$section"
    run "$section" 1600 1600 "square-$n-$section"
    n=$((n + 1))
done
finish
