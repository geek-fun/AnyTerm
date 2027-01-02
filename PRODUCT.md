# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

AnyTerm is a desktop and mobile remote workspace for macOS, Windows, Linux, iOS, and Android. Tauri v2 hosts the Vue interface in the system webview.

## Users

- Developers who work across multiple remote machines and move between SSH terminals, SFTP files, monitoring, and remote desktops (RDP/VNC) with clear account and route visibility.
- Operators who manage mixed Linux servers and graphical workstations and need safe recovery, view-only desktop protection, and clear takeover boundaries.
- Developers who delegate bounded tasks to the built-in assistant or external MCP agents while staying in control of approvals, sharing scope, and revocation.

## Product Purpose

**AnyTerm is the remote workspace for developers and AI agents.** Save each logical machine once in **Hosts** with independent SSH, RDP, and VNC connections, and switch between terminals, SFTP files and remote desktops from the app bar without losing the active target or connection.

## Capabilities and Constraints

- **Host cards** show each machine on a single card with its saved system, tags and current session status. Each host can have zero or more independent SSH, RDP and VNC connections, including multiple accounts per protocol. Schema v14 preserves stable IDs through transactional migration.
- **No implicit dependencies**: Ordinary SSH, vault setup, master passwords, Recovery Keys, local recovery, and access revocation remain usable without account sign-in, hosted services, or an AI provider. Adding or editing a host never reads `~/.ssh/config` automatically.
- **Operator control and target visibility**: Every terminal, file browser, monitor, forwarding view, desktop, and agent approval identifies the effective account, environment, endpoint, and route. Shell-reported host/path hints never retarget SFTP or grant tool access.
- All supported features, including RDP, VNC, Assistant and local MCP, work without a GEEKFUN account or subscription. Sign-in is optional. Remote authentication, provider configuration, local access grants and operator approvals still apply.
- **Cross-platform polish**: Supports light and dark themes, English and Simplified Chinese, compact layouts, keyboard and pointer navigation, and reduced motion.

## Navigation

**Hosts** is the landing view for saved machines, protocol actions, and Keychains. Workspace tabs group SSH, RDP, VNC, Files, local terminals and mixed splits. Sessions stay open across page changes and are reachable from the command palette. Closing the last tab returns to **Hosts**. **Monitoring** keeps sampling selected SSH connections in the background. **Agents** opens chat and its history, with separate views for activity, approvals, the audit log and available client access controls. **Settings** manages language, theme, terminal, assistant and vault preferences. Account controls depend on platform availability.

See [Phase 1 — Unified workspace](https://github.com/geek-fun/AnyTerm/issues/66), the [modernization epic](https://github.com/geek-fun/AnyTerm/issues/30), and the [assistant and MCP workstream](https://github.com/geek-fun/AnyTerm/issues/28).
