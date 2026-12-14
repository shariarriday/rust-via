#!/bin/sh
# Applies the udev rule right away, so the keyboard works after a replug.
udevadm control --reload-rules 2>/dev/null || true
udevadm trigger --subsystem-match=hidraw --subsystem-match=input --subsystem-match=misc \
  2>/dev/null || true
