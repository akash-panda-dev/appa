# macOS Release

`.github/workflows/release-macos.yml` builds `Appa.app` for Apple silicon on a
GitHub macOS runner and wraps it in `appa-<version>-macos-arm64.dmg`.

- Push a tag `v<version>` (the version in `Cargo.toml`) to publish the DMG to
  that tag's GitHub release.
- Or run **Actions › Release macOS › Run workflow**: the DMG is attached to the
  run as the `appa-macos-arm64` artifact, and published too when "publish" is
  checked.
- Every pull request builds an unsigned DMG artifact.

## Signed and notarized builds

Add these repository secrets (Settings › Secrets and variables › Actions) to
sign with your Developer ID and notarize, so the app opens with no warning:

| Secret | What |
| --- | --- |
| `APPLE_TEAM_ID` | your 10-character Apple Developer team ID |
| `APPLE_SIGNING_CERTIFICATE` | your **Developer ID Application** certificate with its private key, exported from Keychain Access as `.p12`, then `base64 -i cert.p12 \| pbcopy` |
| `APPLE_SIGNING_CERTIFICATE_PASSWORD` | the password you gave the `.p12` (leave unset if none) |
| `APPLE_NOTARY_KEY` | an App Store Connect API key (`.p8`, Users and Access › Integrations › Team Keys, Developer access), pasted as is |
| `APPLE_NOTARY_KEY_ID` | that key's ID |
| `APPLE_NOTARY_ISSUER_ID` | the issuer ID shown above the keys |

The Appa Microphone driver is signed with the same identity, and the app is
built to install only a driver signed by that team: `scripts/build-app.sh`
compiles `app/driver-requirement.txt` in with the signing team in place of the
team the file names, and checks the bundled driver against it.

## Unsigned builds

Without all of those secrets the workflow builds an ad-hoc signed app
(`APPA_RELEASE_UNSIGNED=1`). It is a normal release build, not a local one, but
macOS Gatekeeper blocks its first launch. After dragging Appa to
Applications, either open it, then allow it in System Settings › Privacy &
Security › Open Anyway, or run:

```sh
xattr -dr com.apple.quarantine /Applications/Appa.app
```

An unsigned build has no team to pin, so it installs its bundled Appa
Microphone driver when the driver's identifier matches
(`io.github.akashpandadev.appa.microphone.driver`), and still never installs one
from outside the app bundle.
