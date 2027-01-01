# AnyTerm on HarmonyOS

The ARM64 app hosts the shared Vue workspace and Rust SSH, RDP and VNC backends in ArkWeb.
HarmonyOS PCs use the desktop keyboard and pointer layout. Phones and tablets
use the touch workspace. All three device types use the system document
picker, Asset Store and system window controls.

## Build

Install Node.js, Rust, CMake and DevEco Studio with the HarmonyOS API 26 SDK.
The build looks for DevEco Studio in the standard macOS application directory.
To override it, set `OHOS_HOME` or `DEVECO_SDK_HOME` to the SDK root. For a
separate native SDK, set `OHOS_NDK_HOME` to the directory containing
`native/llvm` and `native/sysroot`. Put `hdc` from the SDK toolchains on PATH.

Run these commands at the repository root.

```sh
npm ci
rustup target add aarch64-unknown-linux-ohos
npm run ohos
npm run ohos -- hap
```

- `npm run ohos` checks the Rust backend against the OHOS SDK.
- `npm run ohos -- build` builds the frontend and links the ARM64 release
  library. The linker rejects missing symbols before the emulator loads it.
- `npm run ohos -- hap` also stages the library and icon, installs the ArkTS
  dependencies and assembles the debug HAP.
- `npm run ohos -- app` assembles the release package. See the
  [AppGallery checklist](../../docs/harmony/appgallery.md) before distributing it.
- `npm run ohos -- lock` refreshes the separate Cargo lockfile. Review the
  selected Git revisions and rebuild after changing dependencies.

[The build script](../../scripts/ohos.mjs) derives the local manifest from
the shared package, dependencies and features, then adds [the OHOS runtime](runtime.toml).
The platform-specific Tauri revision and the [Stronghold](nix-compat/src/lib.rs) and
[RDP drive](nix-fs/src/lib.rs) compatibility crates
stay out of desktop and mobile dependency resolution. The SDK supplies the
archiver and linker for native dependencies, including libsodium.

Use a numeric `X.Y.Z` version for HAP and APP builds. The package code is
`(X * 10000 + Y * 100 + Z) * 100 + build`, where `build` is taken from
`ANYTERM_OHOS_BUILD` (default `1`, integer `1..99`), so each of the last two
version components must fit in two digits. Increment `ANYTERM_OHOS_BUILD`
for HarmonyOS resubmissions without bumping `package.json`. The build and
package checker reject prerelease suffixes to avoid assigning the same code
to a prerelease and its final release.

Open [app](app) in DevEco Studio after the first build. The entry module
enables DOM storage, child windows and file drops in the local copy of the
pinned ArkWeb component. When updating it, review the original WebBuilder
before updating the digest in [hvigorfile.ts](app/entry/hvigorfile.ts).
Recheck cold-start preferences, detached desktops and file drops. Regenerate
assets with the npm command after Vue, Rust or metadata changes.

## Emulator checks

Start an ARM64 HarmonyOS emulator in Device Manager. Use the address from
`hdc list targets` for each command, especially with multiple devices connected.
The following example uses an emulator that accepts unsigned debug builds.

```sh
hdc list targets
target=127.0.0.1:5555
hap=src-tauri/ohos/app/entry/build/default/outputs/default/entry-default-unsigned.hap
hdc -t "$target" install -r "$hap"
hdc -t "$target" shell aa start -a EntryAbility -b club.geekfun.anyterm
```

For an isolated SSH test server listening on the development machine's
loopback interface, forward its test port to the emulator.

```sh
hdc -t "$target" rport tcp:22458 tcp:22458
# Connect to 127.0.0.1 port 22458 in AnyTerm.
hdc -t "$target" fport rm tcp:22458 tcp:22458
```

1. Create a disposable vault. Save a recovery key through the picker.
   Save a test credential and host. Change theme and language, close and reopen
   the app and check the saved state. Check both Standard and manual unlock.
2. Compare the server fingerprint with the test server. Connect, type a command,
   disconnect and reconnect. Edit the port and confirm that the previous
   fingerprint disappears. Cancel the edit and check the original identity.
3. Open Files alongside SSH. List, upload and download a sample file. On PC,
   drag a document from the system file manager over Files. Drop it outside
   the pane first and check that no transfer is queued. Repeat inside Files.
   Check the contents, picker cancellation and transfer history. Background the app
   during a session and check the configured vault lock on return.
4. On PC, try Ctrl+Shift+V, cancel, paste again and confirm the intended
   terminal receives the text. On touch devices, test the soft keyboard,
   command draft and direct input. Back should dismiss an overlay first,
   then leave a terminal without disconnecting it.
   On a PC, check that only the workspace bar and native window buttons
   appear across the top. Maximize, restore and resize in both themes.
   Open and close Keychains and the session dock. The rightmost actions
   must remain usable without hitting minimize or close.
5. Repeat on the signed build and physical devices. Run
   `npm run test:ui -- ohos.pw.ts` for browser regressions with mocked IPC.
6. On a landscape tablet, open the host editor, type an address and move
   between the account and port fields while the keyboard stays open. Verify
   the values after dismissing the keyboard. Open both desktop window sizes,
   check the title and return button clear the system bars and return to the tab.
7. Start a Quick connect SSH session without saving it. Use Open SFTP to
   transfer a disposable log and verify its contents on the server. Check that
   closing the Files pane clears its bookmarks and restarting the app drops
   the one-off transfer history. Repeat with a saved SSH connection to check
   that its history persists. Monitoring and forwarding rules use saved hosts.

## Feature checks

Use disposable loopback servers and reverse only the ports used by the test.
Remove each forwarding rule afterwards. Verify trust prompts against the
fixture's host key or certificate outside AnyTerm. Never include keys,
tokens, passwords or real host details in screenshots or logs.

| Area | Acceptance checks |
| --- | --- |
| SSH | Test password, encrypted OpenSSH and PEM keys, both a keychain import and a one-time system picker selection. Test a bad passphrase, cancel, retry, save, cold start and reconnect. A path in an imported profile must never grant file access. |
| Local terminal | Run `pwd`, `echo $COLUMNS $LINES`, a pipeline, and `exit`. Resize a split between commands and verify recording and replay. |
| SSH agent | Load an encrypted key, retry a wrong passphrase, and verify the selected fingerprint. Test, save and reconnect. Clear the agent, lock the vault and background the app in separate runs. Confirm a new login requires a fresh key. |
| Local MCP | Reject invalid bearer, host, origin, version and session headers. Check denied, unshared, approved and revoked requests, cross-client job isolation and audit redaction. |
| Challenges | Use a keyboard-interactive server. Check password and code prompts, saved TOTP and consecutive HOTP codes. Reject an unexpected host key and verify the saved fingerprint remains intact. |
| Vault | Verify a matching recovery file, reject an unrelated file, test recovery, change the master password and switch modes. Check auto-lock while remote sessions are open. |
| Desktop | Check direct and SSH-tunneled VNC and RDP. Exercise VeNCrypt X.509, RSA-AES and RDP TLS/NLA. Reject a changed pin. Check frames, touch and hardware input, Unicode, view-only mode, reconnect and closing the parent SSH session. |
| Display and input | Keep the IME open across Send text and Enter. Back dismisses the keyboard or overlay before exiting full screen. Verify the lock screen covers full-screen sessions. Check clipboard opt-in and explicit text sends. |
| RDP resources | Test playback, microphone permission denial and mute. Send files through the document picker. Confirm each received file's destination. On a PC test folder selection, drive access and release on disconnect. |
| SSH workspace | Check jump hosts, forwarding, session splits, snippets, search, recording, file transfer, monitoring and foreground recovery against a Linux fixture. |
| Assistant and privacy | Test provider settings and approval, denial and cancellation of an operation on the selected host. Check audit export and redaction. Confirm Settings shows no platform account section and **Settings → About** opens Privacy Policy and Terms of Service. |

HarmonyOS uses a document grant for each private key file login. Import a key
into the encrypted vault for unattended reconnects. The native bridge keeps
key contents out of ArkWeb. Clipboard reads require explicit paste. RDP file
transfer uses selected files in place of reading a desktop clipboard file list. Choose
a PNG to paste it as a bitmap on the remote desktop.

## Local tools and windows

- **Local terminal** uses an SDK pseudoterminal and `/system/bin/sh -i` when
  permitted. If the application cannot open a PTY or execute the system shell,
  [Bashkit](https://docs.rs/bashkit/0.25.0/bashkit/terminal/) runs inside the app.
  Its built-in commands support shell variables, pipes, redirects and `vi`.
  The embedded shell maps the private `files/terminal` directory to `/workspace`.
  Other virtual directories are session-local. It cannot run arbitrary system
  executables or access the HDC environment. In either mode, local assistant
  commands run separately from the user's interactive terminal.
- **SSH agent** runs in the app over a private in-memory stream. Load a key
  through the system picker. Only the selected fingerprint is needed for the
  profile. An identity expires after one hour. Clearing the agent, locking
  the vault or backgrounding the app revokes all identities. External agent
  socket paths imported from another platform are ignored.
- **Remote desktops** use the native immersive window on a PC and the
  workspace canvas on touch devices. On a PC or
  tablet, the desktop controls can move the viewport to an ArkWeb subwindow.
  Return to the workspace or close the window to use the original tab. Check
  focus, key release, disconnect, and vault lock from both windows. RDP reads
  the primary and extended display rectangles from ArkUI when spanning is
  selected. The workspace restores its bounds when leaving a spanned desktop.
  If the window manager constrains the requested size, the app reports a layout
  error. Verify monitor selection and scaling with two physical displays.
- **SFTP** accepts files through the document picker. Native file drops pass a
  single-use identifier to the active Files pane. A drop expires after 30
  seconds or when the app enters the background. Paths supplied directly by
  web content are rejected.
- **Updates** are distributed through the store.

## Local MCP clients

Open **Agents → Client access** and enable local MCP clients. Configure
a Streamable HTTP client on the same device with the displayed loopback
URL and a bearer token copied using the button in AnyTerm. The URL normally
uses port 9122. Use the port shown in the app if that port was occupied.
The token stays in memory until copied. The HarmonyOS bridge does not write
a discovery file. The token changes after restart or disabling and re-enabling access. Clear
the clipboard after configuring the trusted client.

The endpoint accepts JSON responses over HTTP POST. Keep the
`Mcp-Session-Id` returned by `initialize` for later requests. Terminate the
session with HTTP DELETE when finished. Host grants, terminal sharing,
command approvals and the audit log use the same policy as desktop clients.
The app rejects browser-origin requests. No desktop CLI installation or
access to the application's private files is required.
