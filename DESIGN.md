# AnyTerm design

AnyTerm uses Home as the landing page for saved SSH hosts and credentials. Home, Terminal, Monitoring, Agents, and Settings are direct destinations in the app shell.

## App shell and Home

- Keep every main destination reachable in expanded and icon-only navigation inside the full-height left navigation rail (`--chrome`), alongside the `40 px` unified `AppMainBar` (`<header role="banner">`) and optional full-height right utility column (`Keychains` on Home, `Terminal dock` on Terminal).
- Keep the sidebar toggle at the leading edge of the 40 px title bar. On windowed macOS, reserve the first 84 px for traffic lights. On other desktops, center the toggle above the navigation icons. Keep the target fixed as the rail narrows and leave space before the page title. Start navigation 8 px below the bar. Keep in-app window controls on Windows and Linux and edge resize handles on Linux.
- In compact desktop windows, place navigation above the view. Use a top-panel icon to show or hide labels, center the remaining icons in their targets, and keep the view height steady.
- Put page actions and primary shell utilities (`Local terminal` and `Command palette`) inside the single `40 px` `AppMainBar` (`Home`: title, host search, **+** host menu, Keychains icon button when closed, plus Local terminal and Command palette; `Terminal`: title, session, file and remote desktop tabs, **+**, SSH tools, plus Local terminal and Command palette; `Monitoring`: interval and Start/Pause; `Agents`: Activity/Client access switcher; `Settings`: title). Let the Home search field flex with available space, and show the Keychains icon button with a tooltip and count indicator when Keychains is collapsed.
- Begin the host inventory directly below the toolbar without redundant column header bars or horizontal row rules; when no hosts are saved, present a focused, minimal empty landing state with **Add host** and **Import hosts**. Keep host search scoped to the inventory (showing the match count while filtering). Opening a host takes the user to its terminal session.
- Keep reusable credentials in a distinct Keychains panel on Home. Place it beside Hosts at desktop widths and below the host list in compact windows. When Keychains is open, place the key icon before the panel title and host **+ Add keychain** and an **X** close icon button with tooltips in its own panel header; when closed, let Hosts take the full width and reveal Keychains via the toolbar icon button. Remember its open state and keep the toggle reachable when revealing the panel below a long host list.
- Use the Home **+** menu for **Add host**, **Import hosts**, and **Export hosts**, and Keychains's header **+** button for **Add keychain**. Use the same server and key icons for their Add and Edit dialog titles. Keep the localized title text and hide the decorative icon from assistive technology.

- Use a single labeled **Credential type** selector in Add keychain and Edit keychain. Display the current value in the closed control, mark it in the menu and show only the fields for that type below. Keep the form within the dialog width on phones.
- Group named hosts in the inventory and make group names and tags searchable. Keep tag labels on each host row, and use host markers for identification alongside a separate session status. Keep the host header visible as the user scrolls a virtualized inventory.
- Start Add host and Edit host with the name and connection fields. Keep import actions in **Import hosts**. Read the local SSH configuration only when the user selects that source and requests a preview.
- Start import previews with no hosts selected. Show each host's name and endpoint, the selected count and a mixed state for partial selection. Select all applies to the current search results. Require explicit selection of any jump hosts needed by a route. Keep credentials in Keychains and use the native file picker for imports and exports. Show whether an import added hosts and whether an export completed.

## Touch layouts

- Reuse the same host editor, keychains, SSH session tabs, file browser, Assistant and settings on all sizes. Keep the sidebar on tablets. Use the same five destinations along the bottom on compact screens.
- In an active session on a phone, replace the bottom navigation with the terminal input area. Use one Home icon beside the session tabs to browse hosts without closing a connection. Keep the active close target in view as tabs scroll.
- Use the session menu for file browsing, port forwarding and monitoring when the toolbar is crowded. Keep transfer progress, the Assistant and the command palette accessible. Show touch feedback on press and keep actions accessible without hover.
- Keep the remote target and state visible. At very short heights, keep the connected indicator on the active tab and give the extra space to xterm. Keep disconnect and reconnect controls visible on failure.
- Keep the draft separate from live input. A long press starts selection, a drag extends it, and a swipe scrolls the buffer. Preview multiline live pastes before sending. Never resend input on reconnect.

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

## Remote desktop

- Open a desktop from Terminal, the new session menu or the command palette. Keep the originating PTY and other tabs mounted. Desktop tabs own their setup, errors, certificate decisions and reconnect state.
- Show the protocol, endpoint, connection protection and dimensions alongside the displayed desktop. Keep disconnect, fit, 1:1, pan, text sharing and the secure attention shortcut reachable by keyboard. Keep the keyboard release shortcut visible while the canvas captures keys.
- Release held keys and pointer buttons when focus leaves the desktop. Pause clipboard exchange on window blur or a tab change. Start every connection with sharing off.
- Show the Ultimate requirement and a route to Account beside the connection controls. Display the certificate fingerprint and endpoint together before asking for trust. Require a separate, confirmed action to forget a pin.
- Keep desktop display choices and area selection next to scaling. Never forward the selection drag to the remote machine. Keep full-screen controls accessible by pointer and keyboard and restore the previous window when leaving the tab.
- Save sound and display preferences only. Ask again for microphone and folder access on each connection, show their state during the session and release the microphone when the tab or app loses focus. Make file and image clipboard actions explicit and keep progress, cancellation and failure feedback in that desktop tab.

## SSH routes and forwarding

- Keep connection and authentication fields, ordered jump hosts, and saved forwarding rules on separate tabs in the host editor. Keep group, tag, icon, and color fields on the Organization tab. Make jump order visible in the route preview and support both drag and keyboard-accessible move buttons.
- Show the host key fingerprint next to connection details. Ask the user to confirm clearing a fingerprint and identify the host and key in the confirmation.
- Show each host's active forwarding rules in every terminal tab for that host. Indicate which tab owns a running rule and keep the switch and move actions beside its status.
