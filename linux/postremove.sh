#!/bin/sh
# Forgets the rules that are no longer there.
if [ -S /run/udev/control ] && command -v udevadm >/dev/null; then
  udevadm control --reload || :
fi
