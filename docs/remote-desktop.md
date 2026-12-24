# Remote desktop

Both VNC and RDP require **Ultimate**. Check **Settings → Account** before connecting. The desktop app checks access in Rust before resolving a saved password or opening the connection. It rechecks during the session and closes desktops on sign-out. A failed entitlement refresh can disconnect a session.

## Connect

1. Add **RDP · Remote desktop** or **VNC · Screen sharing** directly on a machine in **Hosts** (alongside any SSH connections on the same host), or open a one-off quick connection from **Sessions → + → Remote desktop**.
2. Direct connections use the host or overridden address. To reach a loopback service, bind the desktop connection's **Route** to a specific SSH connection ID. If that SSH account is not connected yet, AnyTerm offers to connect it first or cancel — an unavailable SSH route never falls back to a direct connection.
3. Enter a password at connection time or select a password keychain. On a quick connection, choose **Save to Hosts** to store the connection in local SQLite (passwords entered manually are never saved).
4. Select **Connect**. For TLS, compare the complete SHA-256 fingerprint with one obtained from the administrator through a trusted channel. Only choose **Trust and connect** if they match.

| Protocol | Default port | Server requirements |
| --- | --- | --- |
| VNC | 5900 | RFB 3.3, 3.7 or 3.8 with None or VNC Authentication. Direct connections default to VeNCrypt 0.2 with X509None or X509Vnc. A blank password requests None. Classic VNC passwords are limited to eight bytes. Select RSA-AES for servers that require RSA authentication. |
| RDP | 3389 | TLS and Network Level Authentication using CredSSP with password credentials. Use a username or `DOMAIN\user` and choose a starting resolution. Legacy RDP security, TLS-only login, external Kerberos services and automatic broker redirection are disabled. |

### Server identity

AnyTerm verifies possession of the certificate key during TLS, then checks the SHA-256 fingerprint of the exact leaf certificate before sending credentials. The trust decision is local and explicit, independent of public CA trust. Pins are scoped to protocol, route, endpoint and port. A changed or missing certificate blocks access to a pinned endpoint. For planned rotation, verify the replacement separately, open **Certificates**, remove the old pin and verify the new fingerprint on reconnect. Deleting a profile preserves its pin.

For RSA-AES, verify the SHA-256 fingerprint of the RFB public key with the administrator. It covers the wire key length, modulus and exponent. The client checks the server proof and pin before sending a password. The default RSA-AES choice requires encryption throughout the session. Supported methods are RA2, RA2r and their 256-bit variants, with 2048–4096 bit RSA keys. A server may ask for a username and password or only a password. Each field accepts up to 255 UTF-8 bytes. **RSA-AES · Sign-in only** supports RA2ne and RA2ne_256 exclusively through SSH. These modes use SSH to protect the session after login. Other proprietary security types may require server reconfiguration.

Classic VNC provides no verifiable server certificate and no transport encryption. Use it through SSH or on an isolated network. The SSH route uses a separate channel on the selected authenticated connection to reach `127.0.0.1` on the SSH host. It opens no local listening port. SSH verifies the host identity. Enable VeNCrypt as well to pin the VNC service itself.

## Work with a desktop

- Click the display to capture keys. **Ctrl + Alt + G** releases the keyboard. Use the keyboard button to send **Ctrl + Alt + Delete**.
- **Fit** follows the available viewport. **1:1** shows the desktop at its original pixel dimensions. Select the hand tool to drag the viewport, then deselect it to send pointer events again.
- Choose a display from **All displays** to work on one monitor. If a server supplies no layout, choose **Select area…** and drag across the desktop. Press Escape to cancel. Select **All displays** to return. The selection resets if the server changes the layout or size.
- Press **Ctrl + Alt + Enter** to enter or exit full screen. The arrow at the top right pins the controls. Leaving the tab or disconnecting restores the app window.
- **Share text** sends the current clipboard to the remote desktop and enables two-way text sync. Check the clipboard first. Sharing pauses when the tab or app becomes inactive and resets on disconnect. Text is limited to 1 MiB, with Latin-1 for classic VNC and Unicode for RDP. Server clipboard policy still applies.
- **View only** can be enabled before connecting or toggled live from the desktop toolbar. View-only is enforced natively at the Rust session boundary across all attached windows: remote keys, pointer events, wheel, Ctrl+Alt+Delete, clipboard sharing, microphone capture, and file transfers are blocked, and active sharing stops immediately when switching to view-only. The restriction persists across window moves and reconnects.
- **Window modes & multi-display**: Use the window menu to open a compact always-on-top **Mini window**, **Move to window** (independent native window), open a **Separate display window** per monitor when layout data is available, **Return to workspace**, or **Recover off-screen windows** if an external display disconnects — all without dropping the desktop session.
- **Diagnostics & same-host shortcuts**: The footer displays measured latency, transfer rate, and frame rate (or explicitly marks them **Unavailable**). Saved hosts expose **SSH** (or **Add SSH** in place), **Files**, and **Monitoring** shortcuts directly on the toolbar without interrupting the running desktop.
- **Safe termination & takeover**: AnyTerm distinguishes transient network loss from `localTakeover` (another person signed in locally), `serverEnded`, `tunnelLost`, `permissionRevoked`, and `entitlementExpired`. On local takeover, the local user keeps control and AnyTerm requires a deliberate reconnect action.
- Disconnect to return to the same form. A manual password must be reentered. Closing the desktop leaves the SSH terminal running. Before closing a shared SSH session, AnyTerm lists affected tunneled desktops, port forwards, Files panes, and MCP shares. Ending the SSH connection interrupts only its dependent tunneled desktops.

## RDP devices and displays

Open **Displays, audio and folders** before connecting. The server or operating system can restrict each feature.

| Setting | Effect | Saved in a profile |
| --- | --- | --- |
| **Play remote audio here** | Plays remote audio through the local output device. | Yes |
| **Use all local monitors in full screen** | Requests the local extended display layout at connection time. Enter full screen with **All displays** selected to span the monitors. | Yes |
| **Share microphone** | Allows remote apps to request the default input. The microphone button mutes or resumes input. Tab changes and window blur suspend capture. | No |
| **Choose folder** | Makes one local folder available at `\\tsclient\Shared` with read, write and delete access until disconnect. Select a dedicated folder and use only a trusted server. | No |

Multiple monitors require an extended desktop with two or more non-overlapping displays within the size limits below. The server can choose a different layout. Window managers and macOS Spaces can restrict spanning. If the layout is unavailable, turn off multi-monitor mode and choose a single resolution.

## Transfer with the RDP clipboard

- **Send to the remote desktop.** Copy files, a folder or an image locally, then choose **Transfer → Send clipboard**. Alternatively use **Choose files…**. Paste in the remote application. **Stop sharing** withdraws the offer. A new remote copy, five minutes of inactivity or disconnect also ends it.
- **Receive from the remote desktop.** Copy files on the remote computer, choose **Files available → Receive files** and wait for completion. AnyTerm creates a separate `AnyTerm-` folder in Downloads. It places the completed files on the local clipboard if the tab is active and clipboard access succeeds. Otherwise open the folder directly. Cancelling a transfer removes the partial download.
- Each offer supports up to 512 entries and 8 GiB total. Ordinary files and folders are supported. Symbolic links, unsafe names, and relative paths exceeding 259 UTF-16 code units are excluded. Images can be sent up to 16,777,216 pixels. File transfer depends on the server's clipboard policy.
- Transfer actions turn off automatic text sharing. Select **Share text** again when ready. Treat remote files as untrusted. Check the source before opening them.

## Implementation decision

AnyTerm runs both protocol clients inside the native app. RDP uses IronRDP over the same direct TCP or existing SSH transport as VNC. This keeps password resolution, certificate checks and desktop traffic on the client and avoids deploying an additional gateway. The tradeoff is that the app owns protocol updates, memory limits and native interoperability testing. Environments requiring a gateway or Kerberos-only authentication need additional support.

Rust decodes VNC Raw, CopyRect, Hextile, ZRLE and server size changes. RDP uses a software framebuffer and handles session reactivation. Both send ordered binary updates to a canvas with acknowledgement-based flow control. The maximum surface is 8,192 pixels per side and 16,777,216 pixels total. The RDP client uses native sound, microphone, drive and clipboard channels. File contents move in bounded chunks. The webview receives transfer state and progress. Local file paths and image bytes stay in the native app.

## Verification

Run `npm run test:ui` for the workspace and `cargo test --manifest-path src-tauri/Cargo.toml --locked desktop::` for the protocol tests. Live tests run separately against isolated fixtures. Use `cargo test --manifest-path src-tauri/Cargo.toml --locked TEST_NAME -- --ignored` with one of these test names.

| Test | Local fixture |
| --- | --- |
| `real_tigervnc` | A nonempty TigerVNC display on loopback at `ANYTERM_TEST_VNC_PORT`. Set `ANYTERM_TEST_VNC_PASSWORD` for VNC Authentication and `ANYTERM_TEST_VNC_CERT` for VeNCrypt. Fingerprints use uppercase SHA-256 hex without separators. |
| `real_loopback_desktop_shares_a_live_shell` | Set `ANYTERM_TEST_SSH_PORT` and `ANYTERM_TEST_SSH_PASSWORD` for the local fixture user `anytermtest`. Set the VNC port and password for its loopback-only display. The test verifies shell output while the desktop channel remains open. |
| `real_desktop_interaction` | Use a disposable 1280 × 800 display with None authentication and an input-only text collector at (75, 75). The test types `abc` and Return. Have the fixture verify that text, the pointer position and clipboard value `from-client`, set the clipboard to `from-server`, then resize to 1024 × 768. Never run against a working desktop. |
| `real_rdp_session` | Local TLS + NLA test server on port 43389 with the synthetic account in the test fixture and `ANYTERM_TEST_RDP_CERT` set to the server fingerprint. Checks negotiation, input submission, graphics and clipboard channel availability. Set `ANYTERM_TEST_RDP_CLIPBOARD=1` for a fixture that fetches `from-client-中文` and offers `from-server-中文` as Unicode text. |
| `real_rsa_aes` | Loopback RFB fixture at `ANYTERM_TEST_RA_PORT` with `ANYTERM_TEST_RA_PIN` and synthetic credentials from the test. Return a 1280 × 800 framebuffer. Set `ANYTERM_TEST_RA_LOGIN_ONLY=1` for a login-only fixture. |

For the extended RDP fixture, set `ANYTERM_TEST_RDP_MEDIA=1`. The server must request the offered `test-upload.txt`, verify its seven bytes, offer `received.txt` containing `server bytes`, then request the DIB image and offer the Unicode response. Downloads stay inside a temporary test folder. Set `ANYTERM_TEST_RDP_SOUND=1` with a server that sends silent PCM frames to exercise audio negotiation.

### Release checks

The local RDP server exercises protocol integration. Windows interoperability remains a release check. Use an authorized Windows desktop and Windows Server with NLA enabled to verify local and domain sign-in, invalid credentials, certificate rotation, graphics after lock and unlock, keyboard layouts, clipboard policy, direct and SSH connections, reconnect and long-running sessions. Repeat native input, scaling and focus checks in packaged macOS, Windows and Linux builds. Verify with an active Ultimate account, a signed-out account and an expired subscription.

Confirm the RSA-AES security methods with deployed VNC server versions. Exercise two dissimilar physical monitors, microphone permission denial and restart, audio quality, read/write/delete inside an isolated shared folder, file clipboard policies in both directions, and recovery after a network interruption. Check that the remote computer loses microphone and drive access on disconnect.
