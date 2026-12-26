#!/bin/sh
# Applies the rules to devices that are already plugged in. Containers and chroots have no udev to notify.
if [ -S /run/udev/control ] && command -v udevadm >/dev/null; then
  udevadm control --reload || :
  udevadm trigger --subsystem-match=hidraw --action=change || :
fi
