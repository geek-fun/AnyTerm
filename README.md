<div align="center">

<img src="app-icon.png" width="120" alt="AnyTerm Logo"/>

# AnyTerm

**Native remote workspace for developers and AI agents on macOS, Windows, and Linux: SSH, SFTP, RDP, VNC, monitoring, and scoped agent access in one app.**

Open source under Apache 2.0. Your connections and credentials stay on your machine.

[![Release](https://img.shields.io/github/v/release/geek-fun/AnyTerm?color=orange&label=release&logo=github)](https://github.com/geek-fun/AnyTerm/releases)
[![Downloads](https://img.shields.io/github/downloads/geek-fun/AnyTerm/total?color=orange&logo=docusign)](https://github.com/geek-fun/AnyTerm/releases)
[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg&logo=apache)](LICENSE)
[![Stars](https://img.shields.io/github/stars/geek-fun/AnyTerm&logo=github)](https://github.com/geek-fun/AnyTerm/stargazers)
[![CI](https://github.com/geek-fun/AnyTerm/actions/workflows/node.yml/badge.svg)](https://github.com/geek-fun/AnyTerm/actions/workflows/node.yml)

<p>
  <img src="https://img.shields.io/badge/macOS-000000?logo=apple&logoColor=white"/>
  <img src="https://img.shields.io/badge/Windows-0078D6&logo=windows&logoColor=white"/>
  <img src="https://img.shields.io/badge/Linux-FCC624?logo=linux&logoColor=black"/>
  <img src="https://img.shields.io/badge/Tauri-FFC131&logo=tauri&logoColor=black"/>
  <img src="https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white"/>
</p>

[Download](https://github.com/geek-fun/AnyTerm/releases) · [Website](https://www.geekfun.club) · [Issues](https://github.com/geek-fun/AnyTerm/issues)

English · [简体中文](README_zh.md)

</div>

---

AnyTerm keeps your SSH, SFTP, RDP, and VNC connections in one place so a terminal or remote desktop is one click away. Save a host and its credentials once, then open it in a tab whenever you need it without retyping addresses, users, or passwords. Built with Tauri and Rust, it uses the system webview and ships as a small native package with no bundled Chromium.

## Installation

<a href="https://github.com/geek-fun/AnyTerm/releases">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/Download-macOS_|_Windows_|_Linux-orange?logo=download&logoColor=white">
    <img src="https://img.shields.io/badge/Download-macOS_|_Windows_|_Linux-orange?logo=download&logoColor=white" alt="Download">
  </picture>
</a>
&nbsp;
<a href="https://github.com/geek-fun/AnyTerm/releases">
  <img src="https://img.shields.io/badge/Releases-GitHub-lightgrey&logo=github" alt="Releases">
</a>
&nbsp;
<a href="https://www.geekfun.club">
  <img src="https://img.shields.io/badge/Website-geekfun.club-blue&logo=google-chrome&logoColor=white" alt="Website">
</a>

Grab the installer for your platform from the latest release: a `.dmg` on macOS, an `.exe` or `.msi` on Windows, and an `.AppImage`, `.deb`, or `.rpm` on Linux.

## Key Features

All supported features are available without signing in to GEEKFUN or purchasing a subscription. Platform accounts, subscriptions, and cloud sync are not enabled in current releases. Your remote hosts and optional AI model providers may require their own credentials.

### Hosts & Connections

- Save each logical host once in **Hosts**, then add independent **SSH · Terminal**, **RDP · Remote desktop**, and **VNC · Screen sharing** connections (including multiple SSH accounts per host).
- **Host cards** show the address, operating system, environment, tags and current session status. AnyTerm detects the system and available version on successful SSH connections and tests using a separate channel for read-only queries. RDP can report the platform during sign-in. VNC shares the host’s existing system information. The system logo replaces the fallback icon when recognized. Search finds hosts by system and tags, including labels hidden behind a count.
- **Direct protocol actions** open SSH, RDP or VNC from each card. Choose between accounts or open sessions when a protocol has several. Click the host name to inspect details without connecting.
- Work across SSH, local shells, SFTP Files, RDP, and VNC in a shared tab strip and resizable split trees (`SSH + RDP`, `SSH + Files`, `Desktop + Files`). You can swap panes, move them between tabs, maximize them, or detach them without disconnecting.

Select **Import hosts** on an empty Hosts page or use **Hosts → + → Import hosts** to preview an AnyTerm JSON file (v1 or unified v2), named OpenSSH aliases, saved PuTTY sessions from the Windows Registry, or a PuTTY `.reg` export. Select individual hosts or use **Select all**. When filtering a long list, **Select all matches** keeps your other selections. Include any jump hosts required by the selected routes.

Adding or editing a host leaves `~/.ssh/config` untouched. To read it, choose **OpenSSH · ~/.ssh/config** in **Import hosts** and click **Preview**. Keep passwords and private keys in AnyTerm Keychains. OpenSSH imports the address, user, port, first usable identity path, and supported keepalive interval. Static includes in the configuration directory are read, and unsupported directives are kept as text. Inline commands and environment assignments are skipped because they can contain credentials.

**Export hosts** writes an AnyTerm unified JSON file with host and connection settings, operating system labels, groups, tags, markers, and jump routes. Keychains and private key material stay on the original machine. After importing on another machine, link the appropriate keychains and update any local file paths.

### Sessions & Terminal

- Use the **Command palette** to start a local shell, connect over SSH, open a remote desktop or find keyboard shortcuts. Outside the terminal, the palette lists your open tabs first. Select a tab to resume it or choose **Open another session** for a separate connection.
- Every xterm.js terminal and SFTP pane identifies its active account, environment, endpoint, and route. SFTP Files always displays its actual file destination and warns on shell gateway or container mismatches before writes.

Open **Command palette → Session activity** in an SSH pane to review command output, attach to a remote tmux session or track an approved background job. **Settings** in this panel lets you choose shell hooks, directory following and tmux discovery per host. See [Shell integration and session recovery](docs/session-activity.md) for setup and recovery limits.

### Monitoring

Open **Monitoring → Add hosts** to search saved SSH connections, choose accounts and start sampling. You can also choose **Monitor** on a host card. Select a row to inspect CPU, memory, root disk usage, network traffic, uptime and SSH latency. Collection requires Linux system metrics and permission to run read-only commands over SSH.

Sampling continues across pages and while the desktop window is minimized. Use **Pause** for one connection or the entire watchlist. A locked vault, system sleep or mobile app suspension can interrupt collection. AnyTerm keeps up to 720 samples per connection in memory for charts covering the last hour. The watchlist survives a restart. Choose **Start monitoring** to resume.

Open **Monitor** in a terminal for a live view of that SSH connection. Closing the panel leaves any running watchlist entry active.

### Remote desktop

Add RDP or VNC directly to any host in **Hosts**, or open a quick connection from **Command palette → Remote desktop**. Connect directly or bind to a saved SSH connection to reach loopback desktops without falling back to direct connections. Features include native **View only** enforcement, **Mini window** (always-on-top), independent **Move to window**, **Separate display windows**, monitor recovery, lightweight diagnostics (`Latency`, `Transfer`, `FPS`), and same-host shortcuts (`SSH`, `Files`, `Monitoring`) without interrupting the live desktop. See [remote desktop setup and security](docs/remote-desktop.md) for certificate verification, clipboard sharing, safe local-takeover handling, and supported authentication methods.

### Assistant and MCP

- Configure a model in **Settings → Assistant**. Open the Assistant in the top right or go to **Agents → Chat**. Both views share conversations, tools and approvals. Search chat history by title or connection. You can read past chats after closing a terminal.
- Select a terminal by the message box to run commands or work with files. The sidebar picks up the current terminal, the SSH session behind Files or a single matching session in Monitoring. Without a terminal you can ask questions, get command suggestions and approve a request to list available connections.
- Preview redacted terminal output before attaching it. You can copy a proposed command or insert it into a shell with bracketed paste. Review past decisions in **Agents → Audit log**.
- **Compact context** summarizes earlier messages for the model. The token count in the assistant panel shows the current context usage.
- Add blocked command patterns in **Settings → Assistant → Command safety**. They apply to assistant suggestions and MCP command requests.
- Enable the bridge in **Agents → Client access** and grant specific capabilities per saved host. Grant terminal output access to individual tabs. Approve or deny requests to open a terminal or run a command in **Agents → Activity**.
- On HarmonyOS, enable **Agents → Client access** and configure a local client with the [Streamable HTTP endpoint](src-tauri/ohos/README.md#local-mcp-clients).
- On desktop, a local MCP client can launch the AnyTerm executable with the `mcp-serve` argument. Data Studio MCP builds with AnyTerm support discover the same bridge while the desktop app is running.

### SSH authentication

Choose an authentication method when adding or editing a host. New hosts default to password authentication.

- **Saved SSH key** uses a private key in Keychains. **Private key file** reads an OpenSSH or PEM identity from its existing location. AnyTerm prompts for an encrypted key's passphrase unless a saved passphrase unlocks it.
- **SSH agent** uses the system agent or a configured socket or named pipe. List its public identities to select one, or let AnyTerm try available keys. The agent signs without exporting the private key.
- **Keyboard-interactive** displays all questions in each server round together. To use a saved one-time code, add a Base32 setup key to a password keychain or create a one-time code keychain. Select it on the host, then choose **Use saved code** next to the server's code field. AnyTerm supports six-digit SHA-1 codes, with a 30-second period for TOTP and a configurable starting counter for HOTP.

### Secrets

Keep SSH keys, passwords, key passphrases, and one-time code seeds as named entries in Keychains. Connections reference a secret instead of copying it, so updating it in one place applies everywhere.

### Themes & Languages

Switch between light, dark, or system appearance, and use English, 简体中文, or your system language.

### Lightweight & Cross-Platform

Built with Tauri and Rust using the system webview, with no Electron or bundled Chromium. Desktop installers are available for macOS (`.dmg`), Windows (`.exe`, `.msi`), and Linux (`.AppImage`, `.deb`, `.rpm`).

### Privacy & Security

AnyTerm collects no telemetry. Your connections and encrypted credentials stay on your machine, and sessions connect directly to the remote hosts and optional AI model providers you configure. See the FAQ below for how credentials are stored on disk.

## Development

AnyTerm is built with [Tauri v2](https://v2.tauri.org/) (Rust), Vue 3 + TypeScript, [shadcn-vue](https://www.shadcn-vue.com/) / [Radix Vue](https://www.radix-vue.com/), [UnoCSS](https://unocss.dev/), [xterm.js](https://xtermjs.org/) and Pinia.

### Prerequisites

- Node.js >= 24
- NPM >= 10
- Rust toolchain (for Tauri)

**Linux (Ubuntu/Debian):**

```bash
sudo apt-get install -y libgtk-3-dev libwebkit2gtk-4.1-dev librsvg2-dev patchelf
```

**macOS:**

```bash
xcode-select --install
```

**Windows:** Install [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)

### Setup

```bash
git clone https://github.com/geek-fun/AnyTerm.git
cd AnyTerm
npm install
npm run tauri dev
```

### Build

```bash
npm run tauri build   # current platform
```

For macOS LAN testing, use an Apple Development identity from `security find-identity -v -p codesigning`. [macOS tracks local network access by code signature](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy). An ad hoc build can report “No route to host” even when Terminal reaches the same address. Check **System Settings → Privacy & Security → Local Network** and test the signed app directly.

```bash
APPLE_SIGNING_IDENTITY="<Apple Development identity>" npm run tauri build -- --debug --bundles app
open src-tauri/target/debug/bundle/macos/AnyTerm.app
```

For HarmonyOS on ARM64 PCs, phones and tablets, follow the
[DevEco setup and emulator checks](src-tauri/ohos/README.md).

### Scripts

| Command | Description |
|---------|-------------|
| `npm run dev` | Start Vite dev server |
| `npm run build` | Build frontend for production |
| `npm run lint:check` | Run ESLint |
| `npm run lint:fix` | Auto-fix lint issues |
| `npm test` | Run frontend tests |
| `npm run tauri dev` | Start Tauri development |
| `npm run tauri build` | Build Tauri application |
| `npm run ohos -- hap` | Assemble the HarmonyOS debug HAP |
| `npm run ohos -- app` | Assemble the HarmonyOS release application |

## Tech Stack

| Layer | Technology |
|-------|------------|
| Framework | [Tauri v2](https://v2.tauri.org/) (Rust) |
| Frontend | [Vue 3](https://vuejs.org/) + [TypeScript](https://www.typescriptlang.org/) |
| UI | [shadcn-vue](https://www.shadcn-vue.com/) / [Radix Vue](https://www.radix-vue.com/) + [UnoCSS](https://unocss.dev/) |
| Terminal | [xterm.js](https://xtermjs.org/) |
| State | [Pinia](https://pinia.vuejs.org/) |
| i18n | [vue-i18n](https://vue-i18n.intlify.dev/) |

## FAQ

<details>
<summary><strong>Is AnyTerm free?</strong></summary>

Yes. AnyTerm is free and open source under the Apache 2.0 license.
</details>

<details>
<summary><strong>Does AnyTerm phone home?</strong></summary>

No. AnyTerm collects no telemetry. Desktop update checks are off by default and run only if you enable them in **Settings → About**. It connects only to the remote hosts and optional AI model providers you configure, and your connections and credentials stay on your machine.
</details>

<details>
<summary><strong>How are credentials stored?</strong></summary>

AnyTerm stores saved SSH credentials in a local encrypted Stronghold vault. SQLite stores host details and references to credentials. Choose your own master password or save the one AnyTerm generates during setup. **Standard mode** unlocks automatically with the system keychain. **Hardened mode** asks for the master password at startup. Both modes support a Recovery Key without a subscription.

Open **Settings → Credential vault** to check your current mode, change your master password or verify a Recovery Key. The key can unlock an existing vault. It contains no saved credentials and cannot replace lost vault data. See [Vault setup and recovery](docs/credential-vault.md).
</details>

<details>
<summary><strong>Does AnyTerm support SSH key authentication?</strong></summary>

Yes. See [SSH authentication](#ssh-authentication) for key files, saved keys, and agent setup.
</details>

<details>
<summary><strong>Is the terminal a full interactive shell?</strong></summary>

Yes. Each tab runs a real PTY-based SSH session, so interactive and full-screen programs (vim, htop, less), Ctrl+C/Ctrl+D, tab completion and colors all work. Host keys are verified on first connect (TOFU) and a changed key is rejected.
</details>

<details>
<summary><strong>Why was a connection refused with HOST_KEY_CHANGED?</strong></summary>

AnyTerm records each server's host key in a `known_hosts` file inside its data directory on first connect, and refuses to connect when that key later changes. This usually means the server was reinstalled or its key was rotated, but it can also be a man-in-the-middle, so confirm the new key with the server's administrator first. If it is legitimate, delete that host's line from the file (the error names the exact path) and connect again. The data directory is `~/Library/Application Support/club.geekfun.anyterm/` on macOS, `%APPDATA%\club.geekfun.anyterm\` on Windows and `~/.local/share/club.geekfun.anyterm/` on Linux.
</details>

<details>
<summary><strong>How do I report a bug or request a feature?</strong></summary>

Open an issue on <a href="https://github.com/geek-fun/AnyTerm/issues">GitHub Issues</a>.
</details>

## Community

<p align="center">
  <img src="docs/images/wechat_official.png" width="300" alt="WeChat Official Account">
</p>

<p align="center">
  <a href="https://x.com/geekfun_club"><img src="https://img.shields.io/badge/X-Follow-000000?logo=x&logoColor=white" alt="X / Twitter" /></a>
  &nbsp;&nbsp;&nbsp;
  <a href="https://www.youtube.com/@geekfun-club"><img src="https://img.shields.io/badge/YouTube-Subscribe-FF0000?logo=youtube&logoColor=white" alt="YouTube" /></a>
  &nbsp;&nbsp;&nbsp;
  <a href="https://github.com/geek-fun"><img src="https://img.shields.io/badge/GitHub-Follow-181717?logo=github&logoColor=white" alt="GitHub" /></a>
</p>

## Sponsor

<p align="center">
  <img src="docs/images/wechat_ponsor.jpg" width="140" alt="WeChat Sponsor QR">
  &nbsp;&nbsp;&nbsp;&nbsp;&nbsp;
  <a href="https://github.com/sponsors/geek-fun"><img src="https://img.shields.io/badge/GitHub_Sponsors-%E2%9D%A4_Support-EA4AAA?logo=githubsponsors&logoColor=white" alt="GitHub Sponsors" /></a>
</p>

## Contributing

Issues and PRs welcome. Fork the repository, create a branch such as `feat/your-branch` or `fix/your-branch`, and make sure `npm run lint:check` and `npm test` pass before opening a pull request.

## License

[Apache 2.0](LICENSE) © GEEKFUN
