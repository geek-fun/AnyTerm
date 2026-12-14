# AnyTerm desktop design

AnyTerm uses Home as the landing page for saved SSH hosts and credentials. Home, Terminal, Monitoring, Agents, and Settings are direct destinations in the app shell.

## App shell and Home

- Keep every main destination reachable in expanded and icon-only navigation. Anchor the sidebar toggle and destination icons, and remember whether the user expanded the sidebar. At compact widths, move navigation above the view and keep its height steady when labels appear or disappear.
- Give Home one toolbar. Put the title, host search, Keychains toggle, and **+** menu on the same row. Let the search field flex with the available space. At narrow widths, show a key icon and count for Keychains and retain its localized accessible name.
- Begin the host inventory directly below the toolbar. Show the saved count alongside the host column label. Keep host search scoped to the inventory. Opening a host takes the user to its terminal session.
- Keep reusable credentials in a distinct Keychains panel on Home. Place it beside Hosts at desktop widths and below the host list in compact windows. Remember its open state and let Hosts take the full width when it is closed. Keep the toggle reachable when revealing the panel below a long host list.
- Use one **+** menu for **Add host**, **Add keychain**, **Import hosts**, and **Export hosts**. Use the same server and key icons for their Add and Edit dialog titles. Keep the localized title text and hide the decorative icon from assistive technology.

- Group named hosts in the inventory and make group names and tags searchable. Keep tag labels on each host row, and use host markers for identification alongside a separate session status. Keep the host header visible as the user scrolls a virtualized inventory.
- Preview host imports before writing them. Keep credentials in Keychains and use the native file picker for imports and exports. Show whether an import added hosts and whether an export completed.

## Color and typography

- Use the neutral sidebar, background, and surface tokens from the [shared stylesheet](src/assets/styles/index.css). Use the foreground color for filled buttons and the accent surface for hovered or selected controls.
- Reserve blue for links, focus rings, the active navigation marker, and the primary chart series. Pair status colors with text. Green means successful or active, amber means attention, and red means an error.
- Use system text for controls and headings. Use monospace for terminal output and tabular numerals for resource metrics.
- Use thin dividers between list rows and panels. Reserve a filled button for the primary action in a view or dialog.

## Views and interactions

- Terminal keeps active PTYs and scrollback alive while the user visits other views. Status and recovery actions belong next to the host identity. The session tools panel links to Agents.
- Terminal's Monitor panel follows the active SSH shell. Keep the terminal mounted as the panel opens and closes, and stop polling when the panel or terminal is hidden.
- Monitoring shows saved watched hosts, including hosts without terminal tabs. Start and Pause control collection. Keep rows and numeric columns steady, show the last successful sample time, and let each host update independently. Open terminal focuses or connects the host.
- Agents provides Activity for reviewing requests and their outcomes, and Client access for managing host permissions and sharing terminal output.
- Settings has a section list beside its detail panel. General contains language, Appearance contains theme, and About contains app details. Use selectable previews of AnyTerm for System, Light, and Dark, with both palettes visible in the System preview. Apply the selected theme immediately and remember the preference.

## Interaction feedback and motion

| Interaction                               | Immediate feedback                                                                                                              | While the operation or transition continues                                                                                   |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| Buttons, icon actions, and clickable rows | Show a pointer cursor on hover and a pressed surface on pointer-down. Preserve native keyboard activation and give hover, focus, and selection distinct cues. | Keep the hit area and control bounds fixed. Preserve native cancellation when the pointer is released outside an action.      |
| Fields and select triggers                | Show a single 2 px focus stroke at the edge. Apply the error color to that stroke when an invalid field is focused.             | Keep the labels and values readable. Associate an error message with its field and focus the first invalid field on submit.   |
| Toggles, tabs, and theme choices          | Update the visual and accessible selected or expanded state as soon as the action is accepted.                                  | Keep the activator anchored. Use a fill or checkmark for selection so a focused selection uses one outline.                   |
| Loading and async actions                 | Show local pending text as soon as the request begins. Show determinate progress when the operation supplies it.                | Reserve space for labels and indicators. Prevent duplicate work and keep errors, input, and retry actions with the operation. |

### Motion

- Use 120–200 ms for ordinary transitions. Keep the initial response independent of the animation and network timing. Animate specific properties such as opacity, color, or an indicator transform. Use a grid transition when the interaction resizes a panel.
- **Main destinations.** Keep link and icon positions fixed, including in compact windows. Show the active marker immediately and let it settle with the incoming page's 150 ms fade. Swap the page as soon as navigation commits and allow another destination to interrupt the fade from its current state. Apply in-page changes such as host filtering, Monitoring selection, and Settings sections immediately.
- **Sidebar.** Ease desktop width changes over 190 ms when expanding and 150 ms when collapsing. Fade labels while their icons stay anchored. Keep the page position steady when compact navigation changes between labels and icons.
- **Keychains.** Ease the desktop panel width and opacity over 200 ms. Scroll the compact panel into view when needed while keeping the Home toolbar available.
- Fit the terminal once its viewport settles. Preserve active sessions, scrollback, and selection through shell changes.
- Honor `prefers-reduced-motion`. Apply the final layout, selection, and scroll position immediately. Keep press, focus, progress text, and errors understandable with movement disabled and sound and haptics off.

## Verify interactions

- Exercise mouse or trackpad and keyboard paths in the running app. Check pointer-down, release outside, focus and return focus, selected and disabled states, and opening or closing an overlay. Check light and dark themes and normal and compact widths. Verify English and Simplified Chinese when labels change.
- Hold a request open to inspect the first pending frame, action sizes, and duplicate-request prevention. Fail it once to verify error placement and recovery.
- Observe the intermediate frames of navigation and panel transitions. Reverse a transition partway through and check that focus, the compact toolbar, and terminal content remain steady. Repeat with Reduced Motion enabled.
- Run `npm run test:ui` for production-frontend interaction regressions. Verify platform-specific input and window behavior in the relevant native Tauri build.

## SSH routes and forwarding

- Keep connection and authentication fields, ordered jump hosts, and saved forwarding rules on separate tabs in the host editor. Keep group, tag, icon, and color fields on the Organization tab. Make jump order visible in the route preview and support both drag and keyboard-accessible move buttons.
- Show the host key fingerprint next to connection details. Ask the user to confirm clearing a fingerprint and identify the host and key in the confirmation.
- Show each host's active forwarding rules in every terminal tab for that host. Indicate which tab owns a running rule and keep the switch and move actions beside its status.
