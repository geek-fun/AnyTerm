# AnyTerm for AppGallery

## Package and signing

1. Follow the [HarmonyOS build guide](../../src-tauri/ohos/README.md) to
   produce a debug HAP. Check that the intended AppGallery record matches
   the bundle name in the generated `AppScope/app.json5`. The build reads
   `club.geekfun.anyterm` from the Tauri configuration and the version name
   from `package.json`. The version code is
   `(major * 10000 + minor * 100 + patch) * 100 + build`, where `build`
   comes from `ANYTERM_OHOS_BUILD` (default `1`, `1..99`). Increment
   `ANYTERM_OHOS_BUILD` for HarmonyOS resubmissions without bumping
   `package.json`, and compare the code with the last submitted build before
   an update.
2. Open `src-tauri/ohos/app` in DevEco Studio. Configure the default product
   with the AnyTerm release certificate, profile and keystore. The first build
   copies the template to the ignored `build-profile.json5`. Subsequent builds
   preserve local signing settings. Keep signing files and credentials outside
   the repository.
3. Run `npm run ohos -- app` at the repository root. Inspect the output from
   this run in `src-tauri/ohos/app/build/outputs/default/`. Without a signing
   configuration, the output is `app-default-unsigned.app`. This artifact is
   for package inspection only. Verify the signature and identity of the
   signed release before submission.
4. Inspect `pack.info` and the entry HAP. Check the bundle, version, ARM64
   library, release mode, entry ability, target API 26, minimum API 20 and
   device list (`2in1`, `phone`, `tablet`). Repeat the emulator checks on
   the signed build on each device family selected for distribution.
5. Verify upgrade and clean install, physical keyboard and touch input,
   network loss, foreground recovery, file access, notification denial and
   host identity changes. Test the oldest supported system before publishing.

## Listing draft

**AnyTerm** connects to SSH, RDP and VNC hosts on HarmonyOS. Save hosts and credentials,
check the server fingerprint and open remote terminals in tabs. Browse files
over SFTP alongside the terminal. Open a remote desktop directly or through
an SSH session. Verify the certificate before connecting. On a phone, compose a command in the draft
field and review it before sending it. On a PC, use keyboard shortcuts to
switch sessions, search output and paste into the selected terminal.

Use the [1024 × 1024 icon](../../app-icon.png). Capture screenshots from
the release build using disposable hosts and synthetic files. Show the host
library, a terminal session, an SFTP transfer and a remote desktop. Exclude recovery keys,
personal addresses, command history and credentials.

## Permissions and scope

- The entry module requests `ohos.permission.INTERNET` for remote connections
  and user-configured services. Document selection uses the system picker.
  The optional `ohos.permission.MICROPHONE` grant is requested when connecting
  to an RDP session with input redirection selected. Test permission denial,
  mute, view-only mode and backgrounding. Never use real audio in a screenshot.
  Asset Store holds the device wrapping key for Standard mode. Test manual
  unlock and recovery independently of device unlock.
- Notifications require user approval. Terminal paste accepts user-supplied
  text through ArkWeb. The app does not request privileged clipboard reads.
- **Settings → About** opens the shared GEEKFUN [privacy policy](https://console.geekfun.club/legal/privacy)
  and [terms](https://console.geekfun.club/legal/terms). Before submission,
  confirm that the published documents explicitly cover AnyTerm on HarmonyOS,
  including credential storage, recordings, transfers, optional assistant
  providers and data sent with user approval. If product-specific URLs are
  needed, update the native link targets and the listing together.
- SSH, SFTP, remote desktops, the local vault, optional AI providers you
  configure and local MCP work without a GEEKFUN login. Platform accounts,
  browser sign-in and in-app purchases are disabled in current builds. No
  `anyterm://auth` callback skill is registered, and the package checker
  verifies that the callback is absent.
- Review the [feature checks](../../src-tauri/ohos/README.md#feature-checks)
  with the target hardware. Describe the shell as sandboxed, the SSH agent as
  in-memory and MCP as local Streamable HTTP. Verify subwindow behavior and
  display layouts on each advertised device type. Updates use AppGallery.

## Archive inspection

Hvigor writes both entry variants to the same HAP path. Build the APP first,
then build the debug HAP from the same checkout. This leaves the emulator
package in place alongside the release archive. Run the following from the
repository root and adjust the filenames for a signed build.

```sh
ANYTERM_OHOS_BUILD=1 npm run ohos -- app
ANYTERM_OHOS_BUILD=1 npm run ohos -- hap
host=src-tauri/ohos/app
python3 scripts/check-ohos-package.py "$host/build/outputs/default/app-default-unsigned.app" \
  --debug "$host/entry/build/default/outputs/default/entry-default-unsigned.hap" \
  --build 1
```

The check reads the nested HAP, validates the bundle, version, API levels,
device families, permissions and absence of any `anyterm://` callback skill,
then compares the ARM64 library with the emulator build. Verify the release
signature separately.
