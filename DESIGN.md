# AnyTerm design

AnyTerm uses **Hosts** as the landing page for saved machines (with independent SSH, RDP, and VNC connections) and Keychains, and **Sessions** for active mixed workspaces. **Hosts**, **Sessions**, **Monitoring**, **Agents**, and **Settings** are direct destinations in the app shell.

## App shell and Hosts

- Keep every main destination reachable in expanded and icon-only navigation inside the full-height left navigation rail (`--chrome`), alongside the `40 px` unified `AppMainBar` (`<header role="banner">`) and optional full-height right utility column (`Keychains` on Hosts, `Session tools / Assistant dock` on Sessions).
- Keep the sidebar toggle at the leading edge of the 40 px title bar. On windowed macOS, reserve the first 84 px for traffic lights. On other desktops, center the toggle above the navigation icons. Keep the target fixed as the rail narrows and leave space before the page title. Start navigation 8 px below the bar. Keep in-app window controls on Windows and Linux and edge resize handles on Linux.
- In compact desktop windows, place navigation above the view. Use a top-panel icon to show or hide labels, center the remaining icons in their targets, and keep the view height steady.
- Put page actions and primary shell utilities (`Local terminal` and `Command palette`) inside the single `40 px` `AppMainBar` (`Hosts`: title, host search, **+** host menu, filter menu, Keychains icon button when closed, plus Local terminal and Command palette; `Sessions`: title, unified SSH/RDP/VNC/Files/Local tabs, **+** searchable session & quick-connect menu, SSH tools, plus Local terminal and Command palette; `Monitoring`: interval and Start/Pause; `Agents`: Activity/Client access switcher; `Settings`: title). Let the Hosts search field flex with available space, and show the Keychains icon button with a tooltip and count indicator when Keychains is collapsed.
- Render **one row per logical host** with host name, address, optional environment and repair badges, and direct, labeled protocol actions (`SSH`, `SSH (2)`, `RDP`, `VNC`). Clicking the host name opens details without connecting. For a single configuration and at most one running instance, clicking the protocol connects or focuses it; for multiple configurations or multiple running instances, open a keyboard-accessible picker showing label, account, port, route, saved count vs running count, and **New session**.
- Begin the host inventory directly below the toolbar without redundant column header bars or horizontal row rules; when no hosts are saved, present a focused, minimal empty landing state with **Add host** and **Import hosts**. Keep host search scoped across host names, addresses, groups, tags, accounts, protocols, and connection labels while returning one row per host.
- Keep reusable credentials in a distinct Keychains panel on Hosts. Place it beside Hosts at desktop widths and below the host list in compact windows. When Keychains is open, place the key icon before the panel title and host **+ Add keychain** and an **X** close icon button with tooltips in its own panel header; when closed, let Hosts take the full width and reveal Keychains via the toolbar icon button. Remember its open state and keep the toggle reachable when revealing the panel below a long host list.
- Use the Hosts **+** menu for **Add host**, **Import hosts**, and **Export hosts**, and Keychains's header **+** button for **Add keychain**. Use the same server and key icons for their Add and Edit dialog titles. Keep the localized title text and hide the decorative icon from assistive technology.

- Start with the display name and host address. Keep group, tags, environment, icon and color together in a disclosure. Use one **+ Add connection** menu from the first connection onward when multiple protocols are available. Explain that one host can use multiple protocols. Show each available protocol and its purpose inside the menu. Only list connections the user has added. Allow more than one account per protocol.
- Keep one connection expanded at a time. Identify each connection by protocol, account and destination. Leave the destination out until an address is available. Keep per-connection names, custom addresses, desktop routing, displays and certificates in secondary settings. Keep **Save** and **Cancel** available while the fields scroll. Preserve undo, address impact previews, dependency checks and stable IDs when moving connections.
- Use a single labeled **Credential type** selector in Add keychain and Edit keychain. Display the current value in the closed control, mark it in the menu and show only the fields for that type below. Keep fields and actions within the visible page width on phones.
- Group named hosts in the inventory and make group names and tags searchable. Keep tag labels on each host row, and use host markers for identification alongside a separate per-protocol session status. Keep the host header visible as the user scrolls a virtualized inventory.
- Start Add host and Edit host with the name and default address fields. Keep import actions in **Import hosts**. Read the local SSH configuration only when the user selects that source and requests a preview.
- Start import previews with no hosts selected. Show each host's name and endpoint, the selected count and a mixed state for partial selection. Select all applies to the current search results. Require explicit selection of any jump hosts needed by a route. Keep credentials in Keychains and use the native file picker for imports and exports. Show whether an import added hosts and whether an export completed.

## Account-independent access

- Make every supported workspace feature available without signing in to GEEKFUN or buying a plan. Keep optional sign-in and plan information in **Settings → Account**. Omit paid badges, upgrade messages and sign-in links from connection and tool workflows.
- Start and restore the workspace without an account lookup. An unavailable account service, a plan change or signing out must leave local sessions and permission decisions intact. Always honor configured jump hosts and proxies.
- Explain the actual prerequisite when a feature needs setup. Point the Assistant to provider settings, keep MCP off until explicitly enabled and require host grants, session sharing and operation approvals as applicable. Preserve vault locks, host verification and per-session device consent.

## Touch layouts

- Reuse the same host editor, keychains, SSH session tabs, file browser, Assistant and settings on all sizes. Keep the sidebar on tablets. Use the same five destinations along the bottom on compact screens.
- In an active session on a phone, replace the bottom navigation with the terminal input area. Use one Home icon beside the session tabs to browse hosts without closing a connection. Keep the active close target in view as tabs scroll.
- Use the session menu for file browsing, port forwarding and monitoring when the toolbar is crowded. Keep transfer progress, the Assistant and the command palette accessible. Show touch feedback on press and keep actions accessible without hover.
- Keep the remote target and state visible. At very short heights, keep the connected indicator on the active tab and give the extra space to xterm. Keep disconnect and reconnect controls visible on failure.
- Keep the draft separate from live input. A long press starts selection, a drag extends it, and a swipe scrolls the buffer. Preview multiline live pastes before sending. Never resend input on reconnect.

### Choosing a mobile surface

Apply the compact layout on iOS and Android at widths up to 790 px or heights up to 520 px, including landscape and split view. Keep the regular dialogs and anchored menus on larger tablets. A narrow desktop window retains desktop interactions.

| Surface | When to use it | AnyTerm examples |
| --- | --- | --- |
| Full page | The user edits a record, moves through steps, or needs room to read, search or compare. | Hosts, connection details, keychains, import preview, moving a connection, port forwarding, remote file editing, account and security, vault setup and recovery, AI providers and prompts, command palette, shortcuts, certificates and session activity |
| Bottom sheet | The user chooses a value or completes one short step in context. | Add and action menus, protocol and account choices, credential types, saved keychains, Quick Connect, SSH passwords and verification codes, file naming, transfer controls and command suggestions |
| Centered confirmation | The user must understand a consequence or verify a target before acting. | Host fingerprint trust, replacing a recovery key, deleting or overwriting files, discarding changes, disconnecting dependent sessions and sending a multiline paste |

- Give a page a localized title, a leading **Back** action and a trailing **Save** or **Done** action for record editors. Keep the bar visible during scrolling. Place step-specific actions beside their explanation in setup and security flows. Hide bottom navigation while the page covers the workspace. Preserve live sessions and each parent page behind it.
- Follow **Hosts → Host → SSH connection → Add keychain**. When only SSH is supported, use **+ Add SSH** directly. Back or Done in connection details returns to the same host draft. Save the host only from its parent page. After saving a keychain, select the returned ID when compatible. Cancel preserves the previous selection. Keep drafts in memory and credentials out of routes, browser history and navigation state.
- Back, Android system Back, Escape and a leading-edge swipe on a page dismiss one layer at a time. Close an open picker first. Restore focus to its trigger. Confirm before abandoning unsaved edits, prevent dismissal during a blocking save and keep mandatory setup steps in place. Offer an explicit way to cancel authentication. Cancellation sends no credentials and grants no trust.
- Anchor sheets above the keyboard, respect all safe-area insets and scroll long choices inside the sheet. Mark the current choice. Keep focused fields and actions reachable through rotation, keyboard changes and resizing. Provide touch targets of at least 44 × 44 CSS px for primary controls and omit hover-only hints on phones.
- Use the shared adaptive page and sheet controls so validation, pending states and error recovery stay consistent across layouts. Keep visible focus and press feedback with reduced motion enabled. Check both languages and themes, including a short landscape viewport, nested Back, failed saves, focus restoration and a compact desktop window.

## Color and typography

- Use the unified neutral chrome (`--chrome`), workspace canvas (`--background`), card (`--card`), and recessed (`--surface`) tokens from the [shared stylesheet](src/assets/styles/index.css) with explicit `1 px` workspace dividers (`--workspace-divider`). Derive hovered rows/tabs from `--list-hover-bg`, active tabs/pills from `--tabs-pill-bg` / `--selection`, and active selections from `--list-active-bg` / `--selection` rather than conflating hover and selection.
- Reserve blue for links, focus rings, active list/tab selection, the liquid navigation marker, and the primary chart series. Pair status colors with text. Green means successful or active, amber means attention, and red means an error.
- Use system text for controls and headings. Use monospace for terminal output and tabular numerals for resource metrics.
- Use thin dividers between list rows and panels. Reserve a filled button for the primary action in a view or dialog.

## Views and interactions

- Terminal keeps active PTYs and scrollback alive while the user visits other views. Status and recovery actions belong next to the host identity. The session tools panel links to Agents.
- Default to Terminal Mode on desktop. Use it for interactive programs and password prompts. On a mobile keyboard, start in Command Mode and keep the mode switch above the keyboard. Provide Esc, Tab, arrows, one-shot Ctrl and Alt, and a separate Ctrl+C in Terminal Mode.
- Keep each Command Mode draft in memory in its own pane. Stage pasted text, snippets, history and validated assistant suggestions for review. Enter edits the draft. Insert sends text only and returns to Terminal Mode. Run or Ctrl/Command + Enter requires a confirmed empty shell prompt. Review multiline text before sending and require bracketed paste for tabs and line breaks.
- Do not submit while an input method is composing or when focus changes. Never broadcast a draft. Keep terminal protocol replies active in both modes.
- Keep Session activity beside terminal search. Scope command blocks, file links and shell settings to the initiating pane. Show the command, elapsed time and exit status together. Stage failed commands for review and preserve an existing Assistant draft.
- Accept a visible history suggestion with Alt + Right or a click. Insert the suffix in one pane and leave execution to the operator. Keep alternate-screen and broadcast input independent of suggestions.
- Offer workspace recovery on Home before opening connections. Recreate the split tree with fresh terminal IDs and broadcast off. Distinguish a tmux attachment from a new shell in its tab and keep both recovery actions available after a failed attachment.
- Label background execution before approval. Show the target, elapsed time, output volume and cancellation state in Agent jobs. Keep command text and output out of system notifications.
- Terminal's Monitor panel follows the active SSH shell. Keep the terminal mounted as the panel opens and closes, and stop polling when the panel or terminal is hidden.
- Monitoring shows saved watched hosts, including hosts without terminal tabs. Start and Pause control collection. Keep rows and numeric columns steady, show the last successful sample time, and let each host update independently. Open terminal focuses or connects the host.
- Agents provides Activity for reviewing requests and their outcomes, and Client access for managing host permissions and sharing terminal output.
- Settings has a section list beside its detail panel. General contains language, Appearance contains theme, and About contains app details. Use selectable previews of AnyTerm for System, Light, and Dark, with both palettes visible in the System preview. Apply the selected theme immediately and remember the preference.
- Give every new vault a master password. When the field is empty, show a generated password once during setup and require explicit confirmation that the user saved it before creating the vault. Keep the Recovery Key in a separate step.
- Keep the active vault mode and lock state visible together. Give the master password, auto-lock and Recovery Key explicit text states even while locked. Mark the current mode separately from an unconfirmed choice. Report a download only after a successful save on this device. Show a configured key without a local download record as **Configured**. Keep verification separate from replacement. Explain that the Recovery Key unlocks an existing vault and cannot restore missing data. Keep host configuration export on Home separate from vault recovery.

## Interaction feedback and motion

| Interaction                               | Immediate feedback                                                                                                              | While the operation or transition continues                                                                                   |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| Buttons, icon actions, and clickable rows | Show a pointer cursor on hover and a pressed surface on pointer-down. Preserve native keyboard activation and give hover, focus, and selection distinct cues. | Keep the hit area and control bounds fixed. Preserve native cancellation when the pointer is released outside an action.      |
| Fields and select triggers                | Show a single 2 px focus stroke at the edge. Apply the error color to that stroke when an invalid field is focused.             | Keep the labels and values readable. Associate an error message with its field and focus the first invalid field on submit.   |
| Toggles, tabs, and theme choices          | Update the visual and accessible selected or expanded state as soon as the action is accepted.                                  | Keep the activator anchored. Use a fill or checkmark for selection so a focused selection uses one outline.                   |
| Loading and async actions                 | Show local pending text as soon as the request begins. Show determinate progress when the operation supplies it.                | Reserve space for labels and indicators. Prevent duplicate work and keep errors, input, and retry actions with the operation. |

### Motion

- Use 100–240 ms for ordinary transitions via shared `--motion-*` tokens. Keep the initial response independent of animation and network timing. Drive active pill and bar indicators across navigation links, Settings sections, session tabs, `TabsList`, and `SegmentedControl` with the interruptible jelly liquid spring (`useLiquidIndicator`), switching the compact horizontal navigation bar to a bottom bar. Use `grid-template-columns` transitions when resizing or toggling panels.
- **Main destinations.** Keep link and icon positions fixed with constant font weight, including in compact windows. Show the active selection immediately, glide the liquid pill/marker smoothly, and fade the incoming `<main>` view over 150 ms. Allow another destination to interrupt mid-flight from its current state. Apply Settings section changes immediately without fading `<main>`.
- **Sidebar.** Ease desktop width changes over 190 ms when expanding and 150 ms when collapsing. Fade labels while their icons stay anchored. Keep the page position steady when compact navigation changes between labels and icons.
- **Keychains.** Ease the desktop panel width and opacity over 200 ms. Scroll the compact panel into view when needed while keeping the Home toolbar available.
- Fit the terminal once its viewport settles. Preserve active sessions, scrollback, and selection through shell changes.
- Honor `prefers-reduced-motion`. Apply the final layout, selection, and scroll position immediately. Keep press, focus, progress text, and errors understandable with movement disabled and sound and haptics off.

## Verify interactions

- Exercise mouse or trackpad and keyboard paths in the running app. Check pointer-down, release outside, focus and return focus, selected and disabled states, and opening or closing an overlay. Check light and dark themes and normal and compact widths. Verify English and Simplified Chinese when labels change.
- Hold a request open to inspect the first pending frame, action sizes, and duplicate-request prevention. Fail it once to verify error placement and recovery.
- Observe the intermediate frames of navigation and panel transitions. Reverse a transition partway through and check that focus, the compact toolbar, and terminal content remain steady. Repeat with Reduced Motion enabled.
- Run `npm run test:ui` for production-frontend interaction regressions. Verify platform-specific input and window behavior in the relevant native Tauri build.

## Remote desktop and mixed workspaces

- Open saved RDP and VNC connections directly from **Hosts**, **Sessions → +**, the command palette, or beside an active SSH pane. Keep the desktop, terminals, and SFTP file panes mounted inside one unified flat session grid so resizing, swapping, moving between tabs, maximizing, and returning to separate tabs preserve live connections without duplicating input handlers.
- Enforce **View only** natively at the session boundary across every window, paired with a persistent visible indicator and an explicit **Take control** / **Switch to view only** toggle. Entering view-only blocks remote key, pointer, wheel, special-key, clipboard, microphone, and file input and preserves the restriction across window moves and reconnects.
- Distinguish server termination causes (`localTakeover`, `serverEnded`, `tunnelLost`, `permissionRevoked`, transient network loss). When a local user takes over the console, keep them in control and require a deliberate reconnect action.
- Support **Mini window** (always-on-top compact window), **Move to window**, **Separate display windows** when layout data is available, **Return to workspace**, and **Recover off-screen windows** without disconnecting the live session.
- Put the remote image directly below the session tabs. Default to the narrow navigation rail without changing the user's preference elsewhere. Remove the desktop toolbar, empty activity panel and terminal actions from the connected view.
- Keep tabs short. Use a Windows mark for RDP, screen sharing for VNC, distinct terminal icons for SSH and local shells, and a folder for Files. Show the host name, **View only** when applicable, and Close. Activating **View only** takes control of that specific desktop. In a split, put the indicator in the corresponding pane header.
- Give each visible desktop its own single 24 px status bar. Place the protocol and effective address with port on the left and the measured latency, full screen and more actions on the right. Truncate long addresses before displacing controls. Show the full destination in connection details. Never resolve a name separately to fill an address label. Keep adjacent buttons stable as readings change. Full screen uses the entire viewport with compact overlay controls.
- Keep **Broadcast** opt-in and limited to eligible SSH and local terminal panes. Keep the Assistant dock bound to the active terminal. Restore its preference when returning from a desktop. Pause microphone and clipboard sharing outside the focused pane.
- Always show the **Actual file target** (`account@endpoint · route`) in SFTP Files and the Remote file editor. When shell hints indicate a gateway/container mismatch, pause directory auto-follow, offer to add a connection for the hinted host, and require explicit destination confirmation before writes. Surface uncertain transfer results and concurrent edits explicitly before retrying.
- Select the latency reading to inspect protocol, destination, protection, dimensions, transfer rate and FPS. Report missing measurements as **Unavailable**. Group display, input, sharing, same-host and window actions in the desktop menu. Keep disconnect available there and close the session with the tab close button. Ctrl+Alt+G releases remote input and focuses the menu trigger. Ctrl+Alt+Enter toggles full screen.
- Release held keys and pointer buttons when focus leaves the desktop. Pause clipboard exchange on window blur or a tab change. Start every connection with sharing off.
- Display the certificate fingerprint and endpoint together before asking for trust. Require a separate, confirmed action to forget a pin.
- Keep desktop display choices and area selection next to scaling. Never forward the selection drag to the remote machine. Keep full-screen controls accessible by pointer and keyboard and restore the previous window when leaving the tab.
- Save sound, display, and default view-only preferences only. Ask again for microphone and folder access on each connection, show their state during the session and release the microphone when the tab or app loses focus. Make file and image clipboard actions explicit and keep progress, cancellation and failure feedback in that desktop tab.

## SSH routes and forwarding

- Keep login and ordered jump hosts on separate tabs in the SSH editor. Open forwarding rules on a child page on phones and a dedicated tab on wider layouts. Make jump order visible in the route preview and support both drag and keyboard-accessible move buttons.
- Show the host key fingerprint next to connection details. Ask the user to confirm clearing a fingerprint and identify the host and key in the confirmation.
- Show each host's active forwarding rules in every terminal tab for that host. Indicate which tab owns a running rule and keep the switch and move actions beside its status.
