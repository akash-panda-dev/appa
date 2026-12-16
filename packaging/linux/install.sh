#!/bin/sh
set -eu

# Installs an Appa executable built from this checkout for the current user
# (scripts/install-linux.sh builds it and runs this script): the executable
# lands in <support>/versions/<version>/appa, ~/.local/bin/appa links to it,
# and Appa gets its desktop entry, autostart entry, and systemd user unit.
# APPA_INSTALL_ARTIFACT names the executable and APPA_INSTALL_VERSION its
# version. Nothing is downloaded.
install_dir=${APPA_INSTALL_DIR:-"$HOME/.local/bin"}
data_home=${XDG_DATA_HOME:-$HOME/.local/share}
config_home=${XDG_CONFIG_HOME:-$HOME/.config}
support_dir=${APPA_APPLICATION_SUPPORT_DIR:-"$data_home/appa"}
applications="$data_home/applications"
autostart="$config_home/autostart"
units="$config_home/systemd/user"
unit="$units/appa.service"

require() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "Appa installation requires $1." >&2
    exit 1
  fi
}

fail() {
  echo "$1" >&2
  exit 1
}

safe_user_directory() {
  path=$1
  if [ -L "$path" ]; then
    fail "Refusing directory symlink: $path"
  fi
  mkdir -p "$path"
  if [ "$(stat -c %u "$path")" != "$(id -u)" ]; then
    fail "Appa requires a user-owned directory: $path"
  fi
  if find "$path" -maxdepth 0 -perm /022 -print -quit | grep -q .; then
    fail "Appa refuses a group- or world-writable directory: $path"
  fi
}

managed_directory() {
  path=$1
  if [ -L "$path" ]; then
    fail "Refusing managed symlink: $path"
  fi
  mkdir -p "$path"
  if [ "$(stat -c %u "$path")" != "$(id -u)" ]; then
    fail "Appa requires a user-owned directory: $path"
  fi
  chmod 700 "$path"
}

# Appa's desktop entries: its own, or the autostart entry the desktop's
# Background portal writes for it (#812).
appa_entry() {
  grep -Fxq 'X-Appa-Managed=true' "$1" || grep -Fxq 'X-XDP-Autostart=io.github.akashpandadev.appa' "$1"
}

uninstall() {
  if [ -f "$unit" ] && grep -Fxq '# X-Appa-Managed=true' "$unit"; then
    if command -v systemctl >/dev/null 2>&1; then
      active_unit=$(systemctl --user show appa.service --property=FragmentPath --value 2>/dev/null || true)
      if [ "$active_unit" = "$unit" ]; then
        systemctl --user disable --now appa.service || fail "Could not stop appa.service; refusing to uninstall a running service."
      fi
    fi
    rm -f "$unit"
    if command -v systemctl >/dev/null 2>&1; then
      systemctl --user daemon-reload >/dev/null 2>&1 || true
    fi
  fi
  if [ -L "$support_dir" ]; then
    fail "Refusing managed symlink: $support_dir"
  fi
  if [ -e "$support_dir" ]; then
    managed_directory "$support_dir"
    managed_directory "$support_dir/updates"
    exec 9> "$support_dir/updates/update.lock"
    if ! flock -n 9; then
      fail "An Appa install or update is already in progress."
    fi
  fi
  binary="$install_dir/appa"
  expected="$support_dir/current/appa"
  if [ -L "$binary" ] && [ "$(readlink "$binary")" = "$expected" ]; then
    rm -f "$binary"
  fi
  for desktop in \
    "$applications/io.github.akashpandadev.appa.desktop" \
    "$autostart/io.github.akashpandadev.appa.desktop" \
    "$applications/appa.desktop" \
    "$autostart/appa.desktop"
  do
    if [ -f "$desktop" ] && [ ! -L "$desktop" ] && appa_entry "$desktop"; then
      rm -f "$desktop"
    fi
  done
  # The icons Appa writes into the user's theme when no package ships them,
  # marked by a PNG text chunk.
  for icon in "$data_home"/icons/hicolor/*/apps/io.github.akashpandadev.appa.png; do
    if [ -f "$icon" ] && [ ! -L "$icon" ] && LC_ALL=C grep -Faq 'X-Appa-Managed=true' "$icon"; then
      rm -f "$icon"
    fi
  done
  # The tray's symbolic icon, written at startup even beside packaged icons.
  tray_icon="$data_home/icons/hicolor/scalable/apps/io.github.akashpandadev.appa-symbolic.svg"
  if [ -f "$tray_icon" ] && [ ! -L "$tray_icon" ] && LC_ALL=C grep -Faq 'X-Appa-Managed=true' "$tray_icon"; then
    rm -f "$tray_icon"
  fi
  if [ -d "$data_home/icons/hicolor" ] && [ ! -L "$data_home/icons/hicolor" ]; then
    touch "$data_home/icons/hicolor" 2>/dev/null || true
  fi
  rm -f "$support_dir/current" "$support_dir/.current.next" "$support_dir/install.json"
  rm -rf "$support_dir/versions"
  echo "Removed Appa. Logs and settings remain in $support_dir."
}

case "$(uname -s) $(uname -m)" in
  "Linux x86_64" | "Linux aarch64") ;;
  *)
    echo "Appa supports x86_64 and aarch64 Linux." >&2
    exit 1
    ;;
esac
if [ "$(id -u)" -eq 0 ]; then
  echo "Install Appa as your desktop user, not root." >&2
  exit 1
fi
umask 022
for command in find flock grep readlink stat; do
  require "$command"
done

case ${1:-install} in
  install) ;;
  uninstall)
    uninstall
    exit 0
    ;;
  *)
    echo "Usage: $0 [install|uninstall]" >&2
    exit 1
    ;;
esac

for command in sha256sum sort sync; do
  require "$command"
done

temporary=$(mktemp -d)
application_staged=
autostart_staged=
unit_staged=
binary_staged=
current_staged=
version_staged=
cleanup() {
  rm -rf "$temporary"
  for path in \
    "$application_staged" \
    "$autostart_staged" \
    "$unit_staged" \
    "$binary_staged" \
    "$current_staged" \
    "$version_staged"
  do
    if [ -n "$path" ]; then
      rm -f "$path"
    fi
  done
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
artifact_path=${APPA_INSTALL_ARTIFACT:-}
version=${APPA_INSTALL_VERSION:-}
test -n "$artifact_path" || fail "Run scripts/install-linux.sh from the Appa checkout; it builds Appa and installs that build."

# The version is display text that names a directory, never compared.
printf '%s\n' "$version" | grep -Eq '^[0-9A-Za-z][0-9A-Za-z.+_-]{0,127}$' \
  || fail "Linux release has an invalid version."
test -x "$artifact_path" || fail "Appa executable is missing: $artifact_path"

# Explain why the executable cannot start: a glibc older than the
# one it was built against, or the Arch packages behind missing libraries.
explain_unrunnable() {
  needed=$(grep -ao 'GLIBC_2\.[0-9][0-9]*' "$artifact_path" 2>/dev/null \
    | sed 's/^GLIBC_//' | sort -uV | tail -1)
  have=$(getconf GNU_LIBC_VERSION 2>/dev/null | awk '{ print $2 }')
  if [ -n "$needed" ] && [ -n "$have" ] &&
    [ "$(printf '%s\n%s\n' "$needed" "$have" | sort -V | head -1)" != "$needed" ]; then
    fail "Appa $version needs glibc $needed or newer, and this system has glibc $have. The Linux beta needs Debian 12, Ubuntu 23.04, Fedora 37, or a newer or rolling distribution."
  fi
  packages=
  if command -v ldd >/dev/null 2>&1; then
    for library in $(ldd "$artifact_path" 2>/dev/null | awk '/not found/ { print $1 }'); do
      case "$library" in
        libasound.*) package=alsa-lib ;;
        libopenblas.* | libblas.*) package=openblas ;;
        libvulkan.*) package=vulkan-icd-loader ;;
        libxkbcommon-x11.*) package=libxkbcommon-x11 ;;
        libxkbcommon.*) package=libxkbcommon ;;
        libX11.* | libX11-xcb.*) package=libx11 ;;
        libxcb*) package=libxcb ;;
        libXcursor.*) package=libxcursor ;;
        libXi.*) package=libxi ;;
        libXrandr.*) package=libxrandr ;;
        libfontconfig.*) package=fontconfig ;;
        libfreetype.*) package=freetype2 ;;
        libwayland-*) package=wayland ;;
        libudev.* | libsystemd.*) package=systemd-libs ;;
        libssl.* | libcrypto.*) package=openssl ;;
        *) package=$library ;;
      esac
      case " $packages " in
        *" $package "*) ;;
        *) packages="$packages $package" ;;
      esac
    done
  fi
  if [ -n "$packages" ]; then
    fail "Appa needs libraries that are not installed. Install them, then run this installer again:
  sudo pacman -S --needed$packages"
  fi
  fail "Appa could not run. Install the required Arch runtime libraries."
}

# The pipeline's status is awk's, so an executable that cannot start shows up
# as an empty version.
reported_version=$("$artifact_path" --version 2>/dev/null \
  | awk 'NF { value=$NF } END { print value }') || true
if [ -z "$reported_version" ]; then
  explain_unrunnable
fi
test "$reported_version" = "$version" \
  || fail "Downloaded executable reports the wrong version."

managed_directory "$support_dir"
managed_directory "$support_dir/versions"
managed_directory "$support_dir/updates"
exec 9> "$support_dir/updates/update.lock"
if ! flock -n 9; then
  echo "An Appa install or update is already in progress." >&2
  exit 1
fi
current="$support_dir/current"
# Installs what was asked for, whatever version is installed now: versions
# are never compared.
if [ -e "$current" ] || [ -L "$current" ]; then
  if [ ! -L "$current" ]; then
    fail "Refusing unmanaged current version path: $current"
  fi
  readlink "$current" | grep -Eq '^versions/[0-9A-Za-z][0-9A-Za-z.+_-]{0,127}$' \
    || fail "Installed Appa has an invalid current version link."
fi
version_dir="$support_dir/versions/$version"
managed_directory "$version_dir"

safe_user_directory "$install_dir"
safe_user_directory "$applications"
safe_user_directory "$autostart"
safe_user_directory "$units"
binary="$install_dir/appa"
if printf '%s' "$binary" | LC_ALL=C grep -Eq '["\\[:cntrl:]]'; then
  fail "Appa install path contains unsupported characters."
fi
expected_binary="$support_dir/current/appa"
if printf '%s' "$support_dir" | LC_ALL=C grep -Eq '["\\[:cntrl:]]'; then
  fail "Appa service path contains unsupported characters."
fi
if [ -L "$unit" ] || { [ -e "$unit" ] && ! grep -Fxq '# X-Appa-Managed=true' "$unit"; }; then
  fail "Refusing to replace an unmanaged systemd unit: $unit"
fi
if { [ -e "$binary" ] || [ -L "$binary" ]; } \
  && { [ ! -L "$binary" ] || [ "$(readlink "$binary")" != "$expected_binary" ]; }
then
  fail "Refusing to replace an unmanaged file: $binary"
fi
if [ -e "$support_dir/current" ] && [ ! -L "$support_dir/current" ]; then
  fail "Refusing to replace an unmanaged file: $support_dir/current"
fi
# Named for Appa's app id, which its windows and the desktop portal use.
application_entry="$applications/io.github.akashpandadev.appa.desktop"
autostart_entry="$autostart/io.github.akashpandadev.appa.desktop"
for desktop in "$application_entry" "$autostart_entry"; do
  if [ -L "$desktop" ]; then
    fail "Refusing to replace a desktop-entry symlink: $desktop"
  fi
  if [ -e "$desktop" ] && ! appa_entry "$desktop"; then
    fail "Refusing to replace an unmanaged desktop entry: $desktop"
  fi
done

application_staged=$(mktemp "$applications/.io.github.akashpandadev.appa.desktop.XXXXXX")
autostart_staged=$(mktemp "$autostart/.io.github.akashpandadev.appa.desktop.XXXXXX")
unit_staged=$(mktemp "$units/.appa.service.XXXXXX")
umask 077
cat > "$application_staged" <<EOF
[Desktop Entry]
Type=Application
Name=Appa
Comment=Local voice dictation
Exec="$binary"
Icon=io.github.akashpandadev.appa
Terminal=false
Categories=Utility;Accessibility;
StartupNotify=true
StartupWMClass=io.github.akashpandadev.appa
Actions=quit;
X-Appa-Managed=true

[Desktop Action quit]
Name=Quit Appa
Exec="$binary" quit
EOF
cat > "$autostart_staged" <<EOF
[Desktop Entry]
Type=Application
Name=Appa
Comment=Local voice dictation
Exec="$binary" start
Icon=io.github.akashpandadev.appa
Terminal=false
X-GNOME-Autostart-enabled=true
X-Appa-Managed=true
EOF
chmod 644 "$application_staged" "$autostart_staged"

# systemd expands percent specifiers, and ExecStart also expands dollar signs.
unit_binary=$(printf '%s' "$binary" | sed -e 's/%/%%/g' -e 's/\$/$$/g')
unit_support=$(printf '%s' "$support_dir" | sed 's/%/%%/g')
cat > "$unit_staged" <<EOF
# X-Appa-Managed=true
[Unit]
Description=Appa background dictation
PartOf=graphical-session.target
After=graphical-session.target
StartLimitIntervalSec=60
StartLimitBurst=5

[Service]
Type=notify
NotifyAccess=main
ExecStart="$unit_binary" service
Environment="APPA_APPLICATION_SUPPORT_DIR=$unit_support"
EnvironmentFile=-$unit_support/session.env
Restart=on-failure
RestartSec=3
TimeoutStopSec=30
UMask=0077

[Install]
WantedBy=graphical-session.target
EOF
chmod 644 "$unit_staged"

version_staged="$version_dir/.appa.install.$$"
current_staged="$support_dir/.current.next"
binary_staged="$install_dir/.appa.next"
install -m755 "$artifact_path" "$version_staged"
sync -f "$version_staged"
mv -Tf "$version_staged" "$version_dir/appa"
version_staged=
# Earlier installs marked source builds and wrote an update receipt.
rm -f "$version_dir/source-build" "$support_dir/install.json"
sync -f "$version_dir"
rm -f "$current_staged" "$binary_staged"
ln -s "versions/$version" "$current_staged"
mv -Tf "$current_staged" "$support_dir/current"
current_staged=
sync -f "$support_dir"
ln -s "$support_dir/current/appa" "$binary_staged"
mv -Tf "$binary_staged" "$binary"
binary_staged=
sync -f "$install_dir"
mv -Tf "$application_staged" "$application_entry"
application_staged=
mv -Tf "$autostart_staged" "$autostart_entry"
autostart_staged=
# Earlier installs named both entries appa.desktop.
for desktop in "$applications/appa.desktop" "$autostart/appa.desktop"; do
  if [ -f "$desktop" ] && [ ! -L "$desktop" ] && grep -Fxq 'X-Appa-Managed=true' "$desktop"; then
    rm -f "$desktop"
  fi
done
mv -Tf "$unit_staged" "$unit"
unit_staged=
sync -f "$applications"
sync -f "$autostart"
sync -f "$units"
if command -v systemctl >/dev/null 2>&1; then
  systemctl --user daemon-reload >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$applications" >/dev/null 2>&1 || true
fi

printf 'Installed Appa %s to %s\n' "$version" "$binary"
# Wayland paste runs wl-copy, from the wl-clipboard package this installer
# does not bring. Say so now, not after the first dictation fails.
if ! command -v wl-copy >/dev/null 2>&1; then
  printf '\nWayland paste needs wl-copy from the wl-clipboard package, and wtype on wlroots compositors and niri:\n'
  printf '  Debian/Ubuntu: sudo apt install wl-clipboard wtype\n'
  printf '  Fedora: sudo dnf install wl-clipboard wtype\n'
  printf '  Arch: sudo pacman -S --needed wl-clipboard wtype\n'
  printf '\n'
fi
printf 'Install a model: %s model install\n' "$binary"
printf 'Launch Appa: %s\n' "$binary"
printf 'Start in the background: %s start (quit with %s quit)\n' "$binary" "$binary"
printf 'Uninstall: scripts/install-linux.sh uninstall (from the Appa checkout)\n'
