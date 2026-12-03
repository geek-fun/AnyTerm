# AnyTerm releases

The [release workflow](../.github/workflows/release.yml) follows the draft, build, and publish
flow used by DocKit and SQLKit. It runs on pushes to `master` and on manual dispatches from
`master`. The first job compares the version in `package.json` with the newest stable tag
and skips packaging when the version has not advanced. Pull requests run app CI.

For a new version, Tauri Action builds and uploads universal macOS, Windows x64, and Linux
x64 packages to the draft and generates `latest.json`. The build jobs run one at a time
because each updates the same manifest. Before publication, AnyTerm verifies the uploaded
manifest and the installer signatures and signed versions.

## Publishing

1. Use `npm version <version> --no-git-tag-version` to bump the version in `package.json` and
   `package-lock.json`. Tauri reads the version from `package.json`. Open a pull request and
   verify the app CI checks.
2. Merge the version bump to `master`. The workflow creates a draft for that commit with
   GitHub-generated release notes, builds and uploads the packages, verifies them, and publishes
   the draft. If a build or upload fails, rerun the workflow for that commit to reuse the draft.
3. Download the first updater-enabled release from GitHub Releases and install it manually.
   Older AnyTerm releases have no in-app updater.

On macOS, releases use ad-hoc signing until the repository has a Developer ID Application
certificate and notarization credentials.
For Developer ID signing, set `APPLE_DEVELOPER_ID_CERTIFICATE` (base64-encoded PKCS#12),
`APPLE_DEVELOPER_ID_CERTIFICATE_PASSWORD`, and `APPLE_DEVELOPER_ID_SIGNING_IDENTITY`.
Set the matching `APPLE_NOTARIZATION_ID`, `APPLE_NOTARIZATION_PASSWORD`, and
`APPLE_NOTARIZATION_TEAM_ID` for notarization. These Apple credentials are separate from the
Tauri updater signing key. Gatekeeper can require manual approval for ad-hoc-signed downloads.

## Updater signing and rotation

Generate an AnyTerm-specific key pair with `npm run tauri -- signer generate --write-keys <path>`
in a protected directory outside the checkout. Store the `.pub` file as
`TAURI_SIGNING_PUBLIC_KEY`, the private key file as `TAURI_SIGNING_PRIVATE_KEY`, and its password
as `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` in GitHub Actions secrets. CI embeds the verification
key into the packaged builds. To exercise the updater from source, build with a Tauri config
overlay that supplies `plugins.updater.pubkey`.

Keep the old Actions secrets in place until the bridge has shipped. Stage the new pair
separately during rotation.

For a planned rotation, build a bridge release with the **new** public key embedded and sign
its updater artifacts with the **old** private key. The normal workflow deliberately rejects a
key mismatch. Stage and verify this one bridge release in an isolated workflow that verifies
against the old public key. Confirm an installed old-key build accepts it. Switch CI to the new
key pair only after the bridge is available. Once the stable feed points to a new-key release,
clients that missed the bridge must manually download and install a current package. If the old
private key is lost or compromised, distribute a manually installed release with a new public
key and retire the affected key.

## Installed update check

Use two consecutive updater-enabled releases with the same signing key. On macOS first,
install v(N) from the DMG and open Settings → About. Confirm update checks are off by default.
Enable diagnostics and update checks, verify the changelog for v(N+1), and install it.
Quit and reopen if the app asks to restart, then confirm the version and check that the
local `updates.log` contains the GitHub Releases request. Repeat after publishing v(N+1)
for both Windows installer types and Linux AppImage, deb, and RPM. System packages may
ask for administrator approval.

The updater checks the stable AnyTerm GitHub Releases feed over HTTPS. GitHub may redirect
requests to its release asset CDN. Release notes appear as text and the installer is verified
against the embedded key and the advertised version before installation.
