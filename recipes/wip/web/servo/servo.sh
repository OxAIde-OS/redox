#!/usr/bin/env bash
# /usr/bin/servo: starts servoshell with the settings that work on the Surface Pro 3.
#
# Without Orbital (cosmic-comp on KMS, WAYLAND_DISPLAY set) the Wayland servoshell runs on the GPU (crocus, gbm-try libs).
# With Orbital it is an Orbital client. Both paths run under a free-memory guard (see run_guarded).
#
# Switches (touch the file): /etc/servo-cpu softpipe rasteriser, /etc/servo-gl Mesa's default driver,
# /etc/servo-gpu force the GPU even if those exist, /etc/servo-wayland keep WAYLAND_DISPLAY on the Orbital path,
# /etc/servo-hidpi native device pixel ratio (default 1), /etc/servo-minfree-mb free-memory limit (default 300).

# Memory guard: there is no OOM killer on Redox and a runaway servoshell hung the SP3. The context table's "private"
# column is reserved address space (GBs for a healthy Servo), so the guard watches SYSTEM free memory (`free`, KiB)
# and kills servoshell when it drops below /etc/servo-minfree-mb.
run_guarded() {
    local minfree_mb pid out freekb
    minfree_mb=$(cat /etc/servo-minfree-mb 2>/dev/null || echo 300)
    "$@" &
    pid=$!
    (
        while kill -0 "$pid" 2>/dev/null; do
            sleep 3
            out=$(free 2>/dev/null | tail -n 1)
            set -- $out
            freekb=$4
            case "$freekb" in ''|*[!0-9]*) continue;; esac
            if [ "$((freekb / 1024))" -lt "$minfree_mb" ]; then
                echo "servo wrapper: free memory $((freekb / 1024)) MB < ${minfree_mb} MB, killing servoshell $pid" > /scheme/debug/no-preserve
                kill -9 "$pid"
            fi
        done
    ) &
    wait "$pid"
}

ARGS=()
[ -e /etc/servo-hidpi ] || ARGS+=(--device-pixel-ratio 1)

# No Orbital (cosmic-comp on KMS): the Wayland servoshell on the GPU.
if [ ! -e /scheme/orbital ] && [ -n "$WAYLAND_DISPLAY" ] && [ -x /usr/lib/servo/bin/servoshell-wayland ]; then
    unset COSMIC_CLIENT_MESA_DRIVER LIBGL_ALWAYS_SOFTWARE GALLIUM_DRIVER EGL_PLATFORM
    if [ -d /usr/lib/gbm-try ]; then
        case ":$LD_LIBRARY_PATH:" in
            *:/usr/lib/gbm-try:*) ;;
            *) export LD_LIBRARY_PATH=/usr/lib/gbm-try${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH} ;;
        esac
    fi
    export MESA_LOADER_DRIVER_OVERRIDE=crocus
    run_guarded /usr/lib/servo/bin/servoshell-wayland "${ARGS[@]}" "$@"
    exit $?
fi

# Orbital path. softpipe is the only rasteriser that paints web content on the CPU (llvmpipe shows a white page and a
# stuck UI); the GPU (crocus via the i915d render node) is the default.
# Started from the COSMIC app library it inherits WAYLAND_DISPLAY=wayland-1 and winit would pick Wayland
# (cosmic-comp: black window): Servo is an Orbital client here, /etc/servo-wayland keeps the variable.
if [ ! -e /etc/servo-wayland ]; then
    unset WAYLAND_DISPLAY
    : "${DISPLAY:=orbital:99.0}"
    : "${ORBITAL_DISPLAY:=/scheme/orbital}"
    export DISPLAY ORBITAL_DISPLAY
fi
if [ -e /etc/servo-gpu ] || { [ ! -e /etc/servo-cpu ] && [ ! -e /etc/servo-gl ]; }; then
    # The COSMIC session exports software-GL settings; Servo started from the app library would never open the
    # render node, so drop them here.
    unset COSMIC_CLIENT_MESA_DRIVER LIBGL_ALWAYS_SOFTWARE LIBGL_DRIVERS_PATH GALLIUM_DRIVER
    # resize-aware libEGL + liborbital only for Servo, system libs untouched
    [ -d /usr/lib/servo-egl ] && export LD_LIBRARY_PATH=/usr/lib/servo-egl${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}
    export EGL_PLATFORM=surfaceless MESA_LOADER_DRIVER_OVERRIDE=crocus
elif [ ! -e /etc/servo-gl ]; then
    export GALLIUM_DRIVER=softpipe
fi
run_guarded /usr/lib/servo/bin/servoshell "${ARGS[@]}" "$@"
