#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
. "$root/scripts/macos-signing.sh"
# APPA_TEST_BUILD=1 builds the CI test app: ad-hoc signed, under its own
# name and bundle ID so it installs beside the released Appa and never
# touches its permissions.
# APPA_LOCAL_BUILD=1 marks a build made from a checkout for its owner's own
# machine (Developer ID signed as usual): it shows "Local build" with its
# commit.
# APPA_RELEASE_UNSIGNED=1 builds the release app (Appa, io.github.akashpandadev.appa) ad-hoc
# signed, without signing credentials.
if [ "${APPA_RELEASE_UNSIGNED:-}" = 1 ]; then
  team_id=
  identity=-
  app_name=Appa
  bundle_id=io.github.akashpandadev.appa
elif [ "${APPA_TEST_BUILD:-}" = 1 ]; then
  team_id=
  identity=-
  app_name="Appa Test"
  bundle_id=io.github.akashpandadev.appa.test
else
  team_id=${APPA_TEAM_ID:?Set APPA_TEAM_ID to the Apple Developer signing team}
  identity=$(appa_codesign_identity "$team_id")
  app_name=Appa
  bundle_id=io.github.akashpandadev.appa
fi
# The requirement Appa checks its bundled Appa Microphone driver against
# before installing it (src/audio/appa_microphone.rs), compiled in: the
# requirement in app/driver-requirement.txt with the team this build signs
# with, or for an unsigned release, which has no team, the driver's
# identifier alone. A test build is local and checks nothing.
driver_id=io.github.akashpandadev.appa.microphone.driver
if [ -z "${APPA_DRIVER_REQUIREMENT:-}" ] && [ "${APPA_TEST_BUILD:-}" != 1 ]; then
  if [ -n "$team_id" ]; then
    printf '%s\n' "$team_id" | grep -Eq '^[A-Z0-9]{10}$' || {
      echo "APPA_TEAM_ID must be a 10-character Apple team ID, not $team_id" >&2
      exit 1
    }
    APPA_DRIVER_REQUIREMENT=$(sed "s/leaf\[subject\.OU\] = \"[A-Z0-9]*\"/leaf[subject.OU] = \"$team_id\"/" \
      "$root/app/driver-requirement.txt" | tr -d '\n')
    case "$APPA_DRIVER_REQUIREMENT" in
      *"leaf[subject.OU] = \"$team_id\""*) ;;
      *) echo "app/driver-requirement.txt does not pin a team (leaf[subject.OU])" >&2; exit 1 ;;
    esac
  else
    APPA_DRIVER_REQUIREMENT="identifier \"$driver_id\""
  fi
fi
# Every build carries the `capture` experiment (dormant until enabled), with
# Scrawl's `scrawl-helper` beside `appa`, where the engine looks for it.
# crates/capture/build.rs compiles the helper from crates/capture/helper into
# target/release.
icon_output="$root/target/AppIcon.assets"
icon_info="$root/target/AppIcon-info.plist"
version=$(appa_version "$root")
build_number=$(appa_build_number "$version")
bundle_name="$app_name.app"
executable_name=appa

bundle="$root/target/app/$bundle_name"
executable="$bundle/Contents/MacOS/$executable_name"

sign() {
  if [ "$identity" = - ]; then
    codesign --force --sign - "$@"
  else
    codesign --force --timestamp --options runtime --sign "$identity" "$@"
  fi
}

export MACOSX_DEPLOYMENT_TARGET=15.0
# Cargo may run through a wrapper that does not forward the environment (Kit's
# HiveMind-backed cargo), so build-time variables also travel as --config.
env_args=()
if [ "${APPA_LOCAL_BUILD:-}" = 1 ]; then
  APPA_COMMIT=$(git -C "$root" rev-parse HEAD 2>/dev/null || printf '%s' "${APPA_COMMIT:-}")
elif [ -z "${APPA_COMMIT:-}" ] && [ "${APPA_TEST_BUILD:-}" = 1 ]; then
  APPA_COMMIT=$(git -C "$root" rev-parse --short=7 HEAD 2>/dev/null || true)
fi
for name in APPA_LOCAL_BUILD APPA_TEST_BUILD APPA_COMMIT APPA_BUILD_CHANNEL APPA_DRIVER_REQUIREMENT; do
  value=${!name:-}
  if [ -n "$value" ]; then
    case "$value" in
      *\'*) echo "$name must not contain a single quote" >&2; exit 1 ;;
    esac
    env_args+=(--config "env.$name='$value'")
  fi
done
# The helper's embedded Info.plist names Appa, not Scrawl.
SCRAWL_HELPER_PLIST="$root/packaging/macos/scrawl-helper-Info.plist" \
  cargo build --locked --release ${env_args[@]+"${env_args[@]}"} --manifest-path "$root/Cargo.toml" >&2
rm -rf "$bundle"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources" "$bundle/Contents/Library"
cp "$root/target/release/appa" "$executable"
cp "$root/target/release/scrawl-helper" "$bundle/Contents/MacOS/scrawl-helper"
cp "$root/app/Info.plist" "$bundle/Contents/Info.plist"
cp "$root/LICENSE" "$root/THIRD_PARTY_NOTICES.md" "$bundle/Contents/Resources/"
APPA_VERSION="$version" APPA_BUILD_NUMBER="$build_number" APPA_TEAM_ID="$team_id" APPA_CODESIGN_IDENTITY="${identity#-}" APPA_SKIP_INSTALL_SCRIPT=1 \
  "$root/scripts/build-appa-microphone-driver.sh" "$bundle/Contents/Library" >&2
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $version" "$bundle/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $build_number" "$bundle/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $bundle_id" "$bundle/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleExecutable $executable_name" "$bundle/Contents/Info.plist"
plutil -replace CFBundleName -string "$app_name" "$bundle/Contents/Info.plist"
plutil -replace CFBundleDisplayName -string "$app_name" "$bundle/Contents/Info.plist"
# Links into the playground (src/rune_ui/story_link.rs); a test build's own
# scheme never opens the installed Appa.
url_scheme=appa
[ "${APPA_TEST_BUILD:-}" = 1 ] && url_scheme=appa-test
/usr/libexec/PlistBuddy -c "Set :CFBundleURLTypes:0:CFBundleURLName $bundle_id" "$bundle/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleURLTypes:0:CFBundleURLSchemes:0 $url_scheme" "$bundle/Contents/Info.plist"
# The helper mirrors a cabled iPhone as a camera; macOS asks on Appa's behalf.
plutil -replace NSCameraUsageDescription -string "Appa mirrors and records a cabled iPhone's screen for a capture." "$bundle/Contents/Info.plist"
rm -rf "$icon_output"
mkdir -p "$icon_output"
xcrun actool "$root/app/AppIcon.icon" \
  --compile "$icon_output" \
  --platform macosx \
  --minimum-deployment-target 15.0 \
  --app-icon AppIcon \
  --standalone-icon-behavior all \
  --output-partial-info-plist "$icon_info" \
  --output-format human-readable-text \
  --warnings \
  --notices >&2
cp "$icon_output/AppIcon.icns" "$icon_output/Assets.car" "$bundle/Contents/Resources/"

sign "$bundle/Contents/Library/AppaMicrophone.driver"
# The app refuses to install a driver that fails the requirement it was built
# with, so a build whose driver fails it must not ship.
if [ -n "${APPA_DRIVER_REQUIREMENT:-}" ]; then
  codesign --verify --deep --strict -R="$APPA_DRIVER_REQUIREMENT" "$bundle/Contents/Library/AppaMicrophone.driver" >&2
fi
# Appa runs it only to decode the capture's movie, which needs no
# entitlement; anything it touches is attributed to Appa, its responsible
# process.
sign --identifier "$bundle_id.scrawl-helper" "$bundle/Contents/MacOS/scrawl-helper"
sign --entitlements "$root/.github/release/appa.entitlements" "$bundle"
codesign --verify --deep --strict --verbose=2 "$bundle"
echo "$bundle"
