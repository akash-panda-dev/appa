#!/bin/sh
set -eu

# Wraps an app in a DMG with an Applications link, laid out by
# packaging/macos/dmg (the background and Finder's .DS_Store). Signs nothing:
# scripts/notarize-app.sh signs and notarizes the DMG it makes with this.
if [ "$#" -ne 3 ]; then
  echo "Usage: $0 <app path> <dmg path> <volume name>" >&2
  exit 1
fi

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
bundle=$1
dmg=$2
volume=$3
work=$(mktemp -d "${TMPDIR:-/tmp}/appa-dmg.XXXXXX")
trap 'rm -rf "$work"' EXIT HUP INT TERM

mkdir "$work/staging"
/usr/bin/ditto "$bundle" "$work/staging/$(basename "$bundle")"
ln -s /Applications "$work/staging/Applications"
cp "$root/packaging/macos/dmg/background.tiff" "$work/staging/.background.tiff"
cp "$root/packaging/macos/dmg/DS_Store" "$work/staging/.DS_Store"
# hdiutil on GitHub's hosted runners intermittently fails (Resource busy).
attempt=1
while :; do
  rm -f "$dmg"
  hdiutil create -quiet -fs APFS -format ULFO -volname "$volume" -srcfolder "$work/staging" "$dmg" && break
  [ "$attempt" -lt 5 ] || exit 1
  echo "hdiutil create failed (attempt $attempt); retrying" >&2
  attempt=$((attempt + 1))
  sleep 10
done
