# shellcheck shell=bash
# Shared helpers for the release scripts. Sourced, never executed.
#
# They check build artifacts (glibc floor, x86 baseline) and write and verify
# the SHA256SUMS that the upload and download actions pass between jobs.

set -euo pipefail

die() {
  echo "::error::$*" >&2
  exit 1
}

sha256() {
  if command -v sha256sum > /dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi
}

# Windows runners pass D:\a\_temp style paths; Git Bash tools want /d/a/_temp.
posix() {
  if command -v cygpath > /dev/null; then cygpath -u "$1"; else printf '%s' "$1"; fi
}
