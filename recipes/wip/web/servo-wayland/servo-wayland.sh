#!/usr/bin/env bash

# bug within egui/llvm causing broken fonts
export GALLIUM_DRIVER=softpipe
# Wayland client: needs a compositor (cosmic-comp) and its WAYLAND_DISPLAY / XDG_RUNTIME_DIR

exec /usr/lib/servo/bin/servoshell-wayland "$@"
