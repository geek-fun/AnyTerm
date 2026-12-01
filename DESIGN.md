# AnyTerm desktop design

AnyTerm opens on Home with the host inventory and keychains in adjacent columns. Terminal, Monitoring, Agents, and Settings are always available in the main navigation. The sidebar toggle keeps every destination available as an icon and remembers the chosen width. At smaller widths navigation moves above the active view and two-column pages stack.

## Color and typography

- Use the neutral sidebar, background, and surface tokens for structure. Use the foreground color for filled buttons and the accent surface for hovered or selected controls.
- Reserve blue for links, focus rings, the active navigation marker, and the primary chart series. Pair status colors with text. Green means successful or active, amber means attention, and red means an error.
- Use system text for controls and headings. Use monospace for terminal output and tabular numerals for resource metrics.
- Use thin dividers between list rows and panels. Reserve a filled button for the primary action in a view or dialog.

## Views and interactions

- Home manages saved SSH hosts and linked credentials through a shared add menu. Opening a host takes the user to its terminal session.
- Terminal keeps active PTYs and scrollback alive while the user visits other views. Status and recovery actions belong next to the host identity. The session tools panel links to Agents.
- Monitoring samples connected Linux hosts while the view is active. The selected host has a CPU history and current memory, root disk, latency, and uptime details. The host table switches the selection, and Open terminal returns to the associated session.
- Agents provides Activity and Client access surfaces. Their empty and unavailable states reflect the current vault and agent bridge availability.
- Settings has a section list beside its detail panel. General contains language, Appearance previews the System, Light, and Dark themes, and About contains app details.
