# AnyTerm mobile development

The iOS target serves iPhone and iPad. Android uses the same Vue workspace and Rust SSH, SFTP, RDP and VNC backends. See [touch layouts](../DESIGN.md#touch-layouts) for interaction rules.

## Build a local debug package

Install the frontend dependencies with `npm ci`. Use the Tauri CLI from this project. The generated Xcode and Android projects are ignored. Keep durable changes in the Tauri configuration, capabilities, Rust sources and native plugin.

On a Mac with Xcode and the iOS platform installed, run the following commands for an unsigned device build. A trusted development signature is required to install it on a device.

```sh
npm run tauri -- ios init --ci
npm run tauri -- ios build --debug --no-sign --ci --target aarch64
```

If you generated an iOS project before the microphone permission moved to macOS, remove the stale `NSMicrophoneUsageDescription` entry from the generated iOS plist and check the archived app. Keep `NSLocalNetworkUsageDescription` for local SSH connections.

For Android, set `JAVA_HOME`, `ANDROID_HOME` and `NDK_HOME` to the JDK, SDK and installed NDK. Install Android SDK Platform 36 for the account plugin (`compileSdk = 36`) and the SDK platform selected by the generated app. Use the wrapper so native dependencies use the NDK archive tools even when the build host provides tools of the same name.

```sh
npm run android -- init --ci
npm run android -- build --debug --apk --target aarch64 --ci
```

Use a distinct application identifier and a test host for temporary device checks. Keep signing keys and provisioning profiles outside version control. Platform accounts, OAuth sign-in, cloud sync and in-app purchases are disabled in current builds; all supported local workspace features work without signing in.

## Verify the workspace

Run `npm run test:ci`, `npm run test:ui` and `cargo test --manifest-path src-tauri/Cargo.toml --locked`. The mobile browser tests use a mocked native bridge. Verify these paths separately on devices.

- Compare the first host key against an independent fingerprint. Cancel once. Accept the correct key, reconnect and verify a changed key blocks authentication. Check each jump host separately.
- Import a host configured for an SSH agent or a desktop key file. Check that the editor asks for a supported method before testing or saving, including for jump hosts.
- On iPad, type into a new SSH session without switching modes. Check that each key reaches only the active terminal. Switch one session to Command Mode and verify that a second session starts in Terminal Mode. Check both modes in Split View. iPhone and Android start in Command Mode.
- Exercise password and encrypted key authentication, an incorrect passphrase, vault lock, backgrounding and network loss. Confirm that switching sessions preserves drafts and a reconnect never sends a draft automatically.
- With auto-lock enabled, lock the device immediately after connecting. Verify the first foreground screen hides terminal output until unlock. Repeat after a long background suspension, then change networks and test a lost transport while the vault is locked. Record the SSH channel and remote process separately.
- Terminate the app with a saved SSH shell and a tmux tab open. Relaunch and verify no connection starts before **Restore and connect** on Hosts. With a locked vault, check that SSH waits for unlock. Confirm the regular shell starts fresh and the tmux tab reattaches to the original process without replaying input.
- Check the on-screen keyboard, a hardware keyboard, IME composition, long-press selection, multiline paste cancellation, landscape rotation, split view and terminal resizing. Verify each remote PTY receives the new dimensions.
- Choose files through the system picker. Verify transfers, retry and export with local and cloud providers. Document grants stay native. After a restart a paused transfer may prompt for a document again. Terminal protocols that normally save into a directory prompt for each incoming file.
- Confirm SSH works without an Assistant provider. Verify scoped Assistant actions, denial, revocation and audit history with a configured test provider.
- Verify direct and SSH-tunneled RDP and VNC connections on devices, including certificate or RSA-AES key verification, touch and hardware keyboard input, view-only mode and reconnect.
- Confirm that no platform account UI, automatic sign-in request or device activation runs on cold launch, in Settings or on foreground resume, and that **Settings → About** opens the Privacy Policy and Terms of Service links.

On iOS and Android, local shells, the local MCP server, the desktop updater, multi-monitor spanning, RDP audio/microphone redirection, shared local folders and RDP file clipboard transfers are not available (see [HarmonyOS](../src-tauri/ohos/README.md) for HarmonyOS-specific capabilities). A debug build does not establish store readiness.
