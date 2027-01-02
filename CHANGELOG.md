# Changelog

All notable changes to AnyTerm are recorded here.

## [Unreleased]

### Changed

- Desktop builds check for signed updates at startup. Review and install updates in Settings → About.

## [0.1.0] - 2026-12-31

### Added

- Manage SSH, RDP and VNC connections for one host and switch between terminals, files and desktops in tabs or split panes. (#70)
- Protect saved credentials with a local encrypted vault and choose automatic or password-based unlock. (#45)
- Check for signed desktop updates from Settings when you opt in. (#43)
- Meet a redesigned AnyTerm built around saved hosts and live sessions, with a frameless three-column layout and fluid motion. (#42, #59)
- Run real interactive SSH terminals with search, per-pane command drafts and configurable keyboard shortcuts. (#32, #51, #57)
- Open local terminal shells, including Windows WSL distributions, beside remote sessions. (#55)
- Sign in to hosts with SSH keys, ssh-agent or one-time passwords as well as passwords. (#46)
- Set up SSH port-forwarding rules and reach hosts through jump hosts. (#47)
- Work with remote files in a full SFTP workspace and transfer files straight from the terminal. (#52)
- Track CPU, memory and network usage per host and keep a watchlist of favorites. (#56)
- Set up the vault with recovery keys, import selected hosts and control keychain access per protocol. (#65)
- Get help from a built-in AI assistant that proposes terminal actions for your approval before they run. (#44, #61)
- Configure multiple AI providers with reasoning controls; provider API keys stay in the local vault. (#60, #49)
- Review, trace and take over AI agent actions on the original connection. (#73)
- Open VNC and RDP desktop sessions in tabs, optionally tunneled through SSH. (#62)
- Use the shared SSH workspace, vault and account controls on iOS and Android. (#64)
- Run AnyTerm on HarmonyOS phones, tablets and PCs. (#76)
- Organize saved hosts into groups and move them between machines with import and export. (#50)
- Show detected operating systems, tags and live connection state on host cards. (#881f3ba)

### Fixed

- Stay signed in on Android and iOS when the app checks account access. (#77)
- Fix saved password logins picking the wrong keychain entry across SSH, RDP and VNC. (#47a1df4)
- Keep RDP and VNC input responsive across view-only handoffs and captured drags. (#3ee516e, #af21863, #0568c60)
- Keep live terminal prompts visible after revealing or resizing a pane. (#61c6a37)
- Show master-password requirements before typing and validate new passwords with character guidance. (#3c3956a, #0e85dbf)
- Restore keyboard focus after dialogs, palettes and SSH prompts. (#db25cb7, #cd56a2c, #7e102bc)
- Keep input, tunnels and pending closes bound to the intended session. (#62cd98e)
- Keep touch input, tablet keys and status rows steady across phones and tablets. (#f305037, #ce74a18, #1db8b7e)
- Fix resource monitoring on Linux hosts running legacy awk. (#17b02a1)
- Explain why a host is unreachable on macOS. (#b0d667c)

### Changed

- Workspace features now work without signing in or a subscription. (#9db912d)
- Sharper Unicode rendering and dependable interactive CLI input across terminals. (#310bbbc, #496f4c7)

### Security

- Harden the local assistant bridge with strict host validation, constant-time token checks and private discovery files. (#53)
