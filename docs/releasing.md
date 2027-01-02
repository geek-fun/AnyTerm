# AnyTerm desktop releases

HarmonyOS uses the separate [AppGallery build and signing process](harmony/appgallery.md).

The [release workflow](../.github/workflows/release.yml) runs on pushes to `master` and
manual dispatches from `master`. Pull requests run the application checks. A release
requires a stable version in `package.json` newer than the latest stable tag.

## Publishing

1. Review the [changelog](../CHANGELOG.md). Move the changes for this release under
   `## [X.Y.Z] - YYYY-MM-DD` and keep `## [Unreleased]` for the next cycle. Bump
   `package.json` and `package-lock.json` with `npm version X.Y.Z --no-git-tag-version`.
   Tauri reads the app version from `package.json`.
2. Run `bash scripts/build-release-notes.sh` in a checkout with tags and history.
   Review `release-notes.md` before merging the version change. The script includes the
   matching section, links to pull requests, contributor credits for multiple authors,
   recent commits, platform downloads and an optional `.github/release-notes-footer.md`.
   A missing version entry produces a warning and a history-based fallback.
3. Open a pull request for the version change. Before merging, test a fresh install,
   reopening the saved workspace and vault recovery on the selected platforms.
   Historical data migration is outside the MVP scope.
4. Merge the version change once release checks pass. The workflow creates a draft for
   the exact commit, builds macOS Universal, Windows x64 and Linux x64 packages, then
   publishes the draft automatically when all builds succeed. The builds update the
   same `latest.json` in sequence. Rerun the same commit to resume a failed draft.
5. Verify the published downloads and updater metadata against the tag. Repeat the
   clean install and relaunch checks using the published artifacts.

## macOS signing and notarization

Use the following GitHub Actions secrets for the macOS runner.

| Secret | Purpose |
| --- | --- |
| `APPLE_CERTIFICATE` | Base64-encoded Developer ID Application PKCS#12 export with its private key |
| `APPLE_CERTIFICATE_PASSWORD` | Export password |
| `APPLE_ID` | Apple account for notarization |
| `APPLE_ID_PASSWORD` | App-specific password for notarization |
| `APPLE_TEAM_ID` | Developer team that owns the signing identity |

The runner resolves the Developer ID Application identity for the configured team
in a temporary keychain. Tauri signs and notarizes the app. Missing credentials or
an ambiguous identity stop the release. Updater signing uses a separate key pair.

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
its updater artifacts with the **old** private key. Test the bridge in an isolated release and
confirm an installed old-key build accepts it. Switch CI to the new
key pair only after the bridge is available. Once the stable feed points to a new-key release,
clients that missed the bridge must manually download and install a current package. If the old
private key is lost or compromised, distribute a manually installed release with a new public
key and retire the affected key.

## Installed update check

Use two consecutive updater-enabled releases with the same signing key. On macOS first,
install v(N) from the DMG and launch it. Confirm the main window checks for updates
automatically. Opening a detached desktop window must not trigger another check.
Use **View update** to review the changelog for v(N+1) in **Settings → About**. Confirm
the app waits for **Install update** before downloading the installer. Restart if prompted,
then verify the installed version and use **Check for updates** to confirm it is current.
Repeat after publishing v(N+1)
for both Windows installer types and Linux AppImage, deb, and RPM. System packages may
ask for administrator approval.

The updater checks the stable AnyTerm GitHub Releases feed over HTTPS. GitHub may redirect
requests to its release asset CDN. Release notes appear as text and the installer is verified
against the embedded key and the advertised version before installation.
