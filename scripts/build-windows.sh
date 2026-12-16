#!/bin/sh
# Build one Windows release, dist/appa-<version>-windows-<x64|arm64>.exe (the
# GUI app) and .com (crates/console, the console entry point installed as
# appa.com beside it), from Git Bash on Windows: APPA_WINDOWS_ARCH=x86_64
# (default; Vulkan SDK required) or aarch64 (clang-cl and Ninja, best on an
# ARM64 host). scripts/build-windows-installer.ps1 wraps them in the
# Setup.exe installer.
set -eu

script_root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
root=${APPA_RELEASE_SOURCE:-$script_root}
version=${APPA_VERSION:-$(cargo metadata --no-deps --format-version 1 --manifest-path "$root/Cargo.toml" | jq -r '.packages[] | select(.name == "appa") | .version')}
dist=${APPA_RELEASE_DIST:-"$root/dist"}
target_dir=${CARGO_TARGET_DIR:-"$root/target"}
arch=${APPA_WINDOWS_ARCH:-x86_64}
case "$arch" in
  x86_64) label=x64 ;;
  aarch64) label=arm64 ;;
  *)
    echo "APPA_WINDOWS_ARCH must be x86_64 or aarch64." >&2
    exit 1
    ;;
esac
triple="$arch-pc-windows-msvc"

for command in cargo jq; do
  if ! command -v "$command" >/dev/null 2>&1; then
    echo "Windows builds require $command." >&2
    exit 1
  fi
done
case "$(uname -s)" in
  MINGW64* | MSYS*) ;;
  *)
    echo "Windows releases must be built from Git Bash on Windows." >&2
    exit 1
    ;;
esac
if ! printf '%s\n' "$version" | grep -Eq '^([0-9]+\.[0-9]+\.[0-9]+(-beta\.[0-9]+)?|0\.0\.0-dev-[0-9]+)$'; then
  echo "Release builds need a version like 2.4.0, 2.5.0-beta.1, or 2.5.0-dev.3, not $version." >&2
  exit 1
fi
if [ -n "$(git -C "$root" status --porcelain)" ]; then
  echo "Commit or remove all working-tree changes before building a release." >&2
  exit 1
fi

"$script_root/scripts/set-crate-version.sh" "$root" "$version"
mkdir -p "$dist"
# Portable native code: ggml otherwise tunes its CPU kernels to this build
# machine (for example AVX-512), and the release would crash on older CPUs.
cmake_args="-DGGML_NATIVE=OFF"
if [ "$arch" = aarch64 ]; then
  # ggml's ARM CPU backend refuses MSVC; clang-cl uses LLVM codegen, so
  # ggml's own threadpool replaces OpenMP there.
  cmake_args="$cmake_args -DGGML_OPENMP=OFF"
  export CC=clang-cl CXX=clang-cl CMAKE_GENERATOR=Ninja
fi
# Cargo reads .cargo/config.toml (the static Windows runtime) from the
# working directory, not from --manifest-path.
(cd "$root" && TRANSCRIBE_CMAKE_ARGS="$cmake_args" cargo build --locked --release --target "$triple")
(cd "$root" && cargo build --locked --release --target "$triple" -p appa-console)
executable="$dist/appa-$version-windows-$label.exe"
console="$dist/appa-$version-windows-$label.com"
cp "$target_dir/$triple/release/appa.exe" "$executable"
cp "$target_dir/$triple/release/appa-console.exe" "$console"
test "$(head -c 2 "$executable")" = MZ
test "$(head -c 2 "$console")" = MZ
# An executable for the other architecture cannot run here; the installer
# test checks it on its own runner. appa.com runs the appa.exe beside it, as
# installed.
if [ "$(uname -m)" = "$arch" ]; then
  pair=$(mktemp -d)
  cp "$executable" "$pair/appa.exe"
  cp "$console" "$pair/appa.com"
  test "$("$pair/appa.com" --version | awk 'NF { value=$NF } END { print value }')" = "$version"
  rm -rf "$pair"
fi
echo "$executable"
