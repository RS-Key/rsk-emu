#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors

# Test only windows owned by this process tree on a private X server.
set -euo pipefail
umask 077
app=$(realpath "${1:-target/release/rsk-emu}")
test -x "$app"
work=$(mktemp -d)
export HOME="$work"
export RSK_EMU_HOME="$HOME/keys" XDG_RUNTIME_DIR="$HOME/runtime"
export XDG_CONFIG_HOME="$HOME/config" XDG_CACHE_HOME="$HOME/cache"
export LIBGL_ALWAYS_SOFTWARE=1
unset WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS
mkdir -p "$XDG_RUNTIME_DIR"
cd "$HOME"

cleanup() {
    if [[ -n ${gui:-} ]]; then kill "$gui" 2>/dev/null || true; fi
    if [[ -n ${server:-} ]]; then kill "$server" 2>/dev/null || true; fi
    for key in button-lab spare; do
        "$app" stop "$key" >/dev/null 2>&1 || true
    done
    rm -rf -- "$work"
}
trap cleanup EXIT

"$app" start --name button-lab --board default --offline --export-only >button.json
"$app" start --name spare --board display --offline --export-only >spare.json
for mode in destroy disconnect; do
    Xvfb -displayfd 3 -screen 0 1600x1000x24 -nolisten tcp 3>"$mode.display" >"$mode.xvfb" 2>&1 &
    server=$!
    for _ in {1..100}; do
        if [[ -s $mode.display ]]; then break; fi
        sleep .1
    done
    test -s "$mode.display"
    DISPLAY=":$(cat "$mode.display")"
    export DISPLAY
    openbox >"$mode.openbox" 2>&1 &
    wm=$!
    # Starting the GUI while Openbox takes over the display can leave its window unmapped.
    if ! timeout 10 bash -c 'until xdotool get_desktop >/dev/null 2>&1; do sleep .1; done'; then
        echo "$mode: Openbox did not publish the current desktop" >&2
        cat "$mode.xvfb" "$mode.openbox" >&2
        exit 1
    fi
    "$app" >"$mode.gui" 2>&1 &
    gui=$!
    if ! window=$(timeout 30 xdotool search --sync --onlyvisible --all --pid "$gui" --name "RS-Key Emulator" | head -1); then
        echo "$mode: no visible emulator window for PID $gui" >&2
        cat "$mode.xvfb" "$mode.openbox" "$mode.gui" >&2
        exit 1
    fi
    test "$(xdotool getwindowpid "$window")" = "$gui"
    xdotool windowactivate --sync "$window"
    sleep 1
    xdotool key --clearmodifiers alt+F4
    sleep 1
    kill -0 "$gui"
    if [[ $mode == destroy ]]; then
        xdotool windowclose "$window"
        sleep .3
    fi
    kill "$server"
    wait "$server" || true
    server=
    wait "$wm" || true
    timeout 10 tail --pid="$gui" -f /dev/null
    status=0
    wait "$gui" || status=$?
    gui=
    cat "$mode.gui"
    if (( status > 1 )) || grep -qi panic "$mode.gui"; then exit 1; fi
    "$app" status button-lab >"button-$mode.json"
    "$app" status spare >"spare-$mode.json"
done

python3 - <<'PY'
import json
from pathlib import Path

for key in ("button", "spare"):
    before = json.loads(Path(key + ".json").read_bytes())
    for mode in ("destroy", "disconnect"):
        after = json.loads(Path(f"{key}-{mode}.json").read_bytes())
        assert after["process"] and after["listening"], (key, mode)
        assert after["export_port"] == before["export_port"], (key, mode)
        assert after["control_epoch"] == before["control_epoch"], (key, mode)
        assert not after["touch_pending"], (key, mode)
PY
