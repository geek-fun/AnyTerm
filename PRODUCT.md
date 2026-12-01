# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

AnyTerm is a desktop app for macOS, Windows, and Linux. Tauri v2 hosts the Vue interface in the system webview.

## Users

- People who connect to SSH hosts to inspect systems, troubleshoot issues, and make changes. They need a responsive terminal and can use the built-in assistant when they choose.
- Developers who use external AI agents with MCP to work with authorized hosts or sessions. They need predictable access, clear request outcomes, and a way to hand an issue to a human operator.

The first redesigned release serves both workflows as primary use cases.

## Product Purpose

AnyTerm brings manual SSH work and authorized agent-assisted work into one desktop app. People can find saved hosts and credentials, open a terminal, monitor hosts, and see which session an assistant or external agent is using.

## Capabilities and Constraints

- The app already provides saved connections, named credentials, and tabbed interactive SSH terminals. The modernization plan adds host organization, a secure credential vault, SFTP, forwarding, a built-in assistant, and MCP access.
- SSH remains usable without a configured AI provider. Hosts and credentials are managed locally. Sending terminal context to a configured model provider is an explicit user action.
- External agents receive scoped access to approved resources. The user can review requests, see outcomes, and revoke access from the app.
- Support the existing light and dark themes and English and Simplified Chinese interfaces. The modernization epic covers the desktop app.

## Navigation

Home is the landing view for saved hosts and keychains. Terminal holds active SSH sessions, Monitoring shows host health, and Agents provides access management and request review. The first redesign uses this persistent navigation without a workspace layer.

See the [modernization epic](https://github.com/geek-fun/AnyTerm/issues/30) and [assistant and MCP workstream](https://github.com/geek-fun/AnyTerm/issues/28).
