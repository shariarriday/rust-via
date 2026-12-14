#!/bin/sh
# Applies the udev rule right away, so the keyboard works after a replug.
udevadm control --reload-rules 2>/dev/null || true
udevadm trigger 2>/dev/null || true
