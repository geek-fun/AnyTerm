# AnyTerm Agent Guidelines

AnyTerm is a cross-platform SSH client built with Tauri 2 and Rust, Vue 3 and TypeScript, Pinia, xterm.js, and shadcn-vue/Radix Vue with UnoCSS.

## Code style

- Prefer `const` arrow functions and small, focused functions. Use a class when a library API or a real lifecycle requires one.
- Use `map`, `filter`, `find`, `some`, and other collection methods when they express the operation clearly. Use a loop when it makes ordered effects, early exit, or async control flow clearer.
- Keep data transforms pure where practical. Prefer returning new arrays or objects for derived data. Keep reactive updates inside the owning Pinia action and isolate persistence, Tauri calls, and terminal effects at their boundaries.
- Prefer `type` for frontend data shapes and unions. Use interfaces where extension or declaration merging is part of the contract. Keep shared request and response types aligned with the Rust command boundary.
- Import shared components and utilities through their existing public entry points, such as `@/components/ui/button`. Keep feature-private imports local and export only symbols with external callers.
- Reuse existing paths for shared behavior. When changing SSH connection logic, trace saved-host connect, connection test, and reconnect through their frontend callers and Tauri commands before editing. Preserve caller contracts and saved data compatibility.
- Use names and types to explain behavior. Comment on invariants or constraints that the code alone cannot show.
- Follow [.prettierrc](.prettierrc) and [eslint.config.js](eslint.config.js). Use single quotes, 2-space indentation, semicolons, a 100-column print width, and omit parentheses on a single untyped arrow parameter. Format Rust with `cargo fmt` and propagate recoverable errors through `Result`.

## Desktop UI

Read [DESIGN.md](DESIGN.md) before changing UI. Reuse the shared primitives in `src/components/ui`, the theme tokens in `src/assets/styles/index.css`, and their UnoCSS mappings in `uno.config.ts`.

- Give icon buttons localized accessible names and visible keyboard focus. Keep frequent actions reachable without hover and restore focus when closing menus or dialogs. Preserve xterm.js key handling and use platform-aware shortcut labels.
- Keep loading, success, and error states in the affected view, with text or accessible state alongside color and motion. For SSH operations, keep feedback tied to the host and session that initiated the request.
- Verify changed interactions with keyboard and pointer in light and dark themes at normal and compact sizes. Check both English and Simplified Chinese when labels change. Verify platform-specific input and window behavior in the relevant native Tauri build.

## Interaction acceptance

- Apply the [interaction feedback and motion rules](DESIGN.md#interaction-feedback-and-motion) at the shared control when possible. Use the shared Button for button actions, `ui-pressable` for custom actions, and `ui-field` for text fields and selectors. Preserve native input and keyboard semantics.
- Hold the pointer down during verification and confirm the press is visible before release. Then test keyboard focus, activation, and return focus. Compare hover, pressed, selected, disabled, and pending states wherever the control uses them.
- Hold a request open with a deferred response in tests. Verify the first pending render, stable button and panel geometry, duplicate-request prevention, and recovery after failure. Test a fast reversal for collapsible surfaces and check that compact layout and terminal output stay steady.
- Gate nonessential motion with `motion-safe:` or `@media (prefers-reduced-motion: no-preference)`. Verify computed behavior with reduced motion enabled along with progress, focus, dismissal, and errors. A build and a static screenshot cover structure. Verify feedback by interacting with the running app.

## Validation

Run the checks relevant to the change from the repository root.

```sh
npm ci
npm run lint:check
npm test
npm run build
cargo check --manifest-path src-tauri/Cargo.toml --locked
npm run tauri dev
```

Build the frontend before checking Rust when Tauri needs the frontend assets. Use mocked Tauri calls for frontend tests and a native build to verify native behavior.

For interaction changes, install the browser once with `npx playwright install chromium` and run `npm run test:ui`. Add a focused browser regression when a behavior would pass a build and static checks. Include native input or window behavior in the release review when it changes.
