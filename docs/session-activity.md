# Shell integration and session recovery

In an SSH terminal, open **Command palette → Session activity**. The Commands view follows the selected pane. **Agent jobs** follows the same terminal. Open [Agents](agent-activity.md) for tasks across hosts, review deadlines and takeover controls.

## Choose how the host reports commands

**Session activity → Settings → Shell on this host** defaults to **Automatic · detect shell**. Open a new regular SSH tab or split to apply a change.

- **Automatic** checks the interpreter on a separate SSH channel with a 1.5-second timeout. It recognizes Bash 4.4+, Zsh 5+, Fish 3+ and standard PowerShell 7 installations. Temporary hooks report the user and directory at the prompt. If detection fails or the server rejects the launch request, AnyTerm requests an ordinary shell. Bash reads login profiles in order, but programs that check for a login shell may behave differently. Zsh and Fish start in login mode.
- **Existing markers only** keeps the ordinary login shell and reads OSC 7, 133 and 633 markers that the host already emits. Choose this for custom startup environments. A host that reports only its directory enables directory following without command timing.
- **Bash**, **Zsh**, **Fish** and **PowerShell** explicitly request an installed interactive shell using SSH exec. These modes can omit login-only settings. The hooks leave startup files unchanged. Zsh uses a temporary startup directory. PowerShell keeps the profile prompt and uses PSReadLine when available. Its exit marker records success or failure. Windows paths are display-only.
- **Off** disables marker processing, suggestions and path links. Ordinary terminal input works without markers. tmux discovery has a separate switch.

## Use shell reports

- **Commands** keeps up to 100 blocks per open pane, with elapsed time, exit code when reported, and a bounded excerpt of recent visible output. Full-screen programs and multiplexers may suppress markers. Some edited, hidden or multiline commands have no title.
- **Review with AI** prepares a redacted excerpt for a failed command. Inspect it, remove any remaining sensitive data and send it when ready. The Assistant keeps an existing draft. Nothing is sent automatically.
- **History suggestions** use recent and frequent commands from this saved host. With command history enabled, type at least two visibly echoed characters at an integrated prompt. Use Alt + Right (Option + Right on macOS) or click the suggestion to insert its suffix. Escape dismisses it. Older history without a host ID stays available in the command library.
- **Files** follows the reported directory on the same SSH session. A click on a recognized Unix path such as `/tmp/build.log` or `./src/main.rs:21` opens the remote editor. Relative paths require a known directory. An open editor keeps its current file. Click once to focus an inactive split, then click a path to open it. Leaving Files cancels a pending open request. Turn off directory following independently if you prefer to browse manually.

## Read the target before acting

The login endpoint identifies the SSH connection. Open **Connection details** in the terminal header to see its full address, environment and the focused pane’s reported user and working directory. The shell can report a different user after a switch. A reported root account or UID zero is highlighted. If a report is missing, the details omit that field and point to shell settings. **Unverified** indicates a possible jump such as `ssh`, `sudo -i` or `docker exec`. A command may fail, use an alias or enter a shell that sends no markers. Verify the current context before sensitive actions.

Reports from a remote terminal are advisory. They cannot grant access, transfer an agent approval or change the underlying SSH or SFTP target. Check the actual file target in Files. A conflicting or uncertain target pauses directory following and requires confirmation before writes.

## Configure the display

Under **Settings → Terminal settings**, choose a font installed on this device. Use a patched monospace font for Nerd Font or Powerline symbols. The preview shows the font, spacing and size. Changes apply to open panes without reconnecting. Set minimum contrast to 1 for original colors. Imported palettes remain available for each app theme.

New terminals use Unicode 15 grapheme clusters. If an older program uses different cell widths, choose Unicode 15 without clustering or Unicode 6 and open a new pane. Existing buffers keep their original cell mapping.

Turn on **Highlight commands as I type** under **Session activity → Settings** to color plain echoed input on that host. It needs a recognized prompt. Existing shell colors take priority. Highlighting stops when echo, cursor placement or screen mode makes the input ambiguous.

## Interactive programs and AI CLIs

Type directly into Terminal Mode on desktop and iPad. If the application enables bracketed paste, use **Shift+Enter** or **⇧↵** on the touch row for a line break. This sends one bracketed newline to that pane only. Apps choose how to interpret it. With bracketed paste off, normal terminal bindings apply and the touch key disappears. For longer drafts use Command Mode, review the text and choose Insert. Never use a live approval prompt to experiment with key bindings.

### Terminal release checks

- Use disposable SSH accounts with Bash, Zsh, Fish and PowerShell. Check a colored and a plain prompt, a failing command, a directory change and an identity switch. Check two tabs and two splits. Returning to a pane must restore its own state. Confirm the login target stays fixed.
- In Vim, Neovim and tmux, edit mixed Chinese and emoji, move by cell, exit and verify normal screen restoration. Page through less and man. Resize htop and btop. Submit an expression in Python and Node, interrupt, then exit.
- Run Codex CLI, Claude Code and Gemini CLI with test data. Check multiline prompts, streamed prose and code, menu redraw, scrolling, Escape, interrupt and cancellation of a synthetic approval. Use a local test provider for deterministic replies. Record separately which authenticated flows were exercised.
- On iPad, rotate with the keyboard open, insert a newline, switch tabs while output streams, reopen the menu and verify the received bytes on the server. Verify that search, selection, paste review, a vault lock and a reconnect never replay input. Check high-volume output and an idle session separately.

## Keep interactive work alive

For a remote coding agent or build that should survive a dropped connection, install tmux on the host and use **tmux → New tmux session** before starting work. The session opens in a new tab. **Attach** also opens an existing session without detaching its other clients. Discovery queries the default tmux server on connect unless disabled. Use **Refresh** to query it manually.

Use Ctrl+B then D with the standard tmux bindings to detach. **Reconnect** checks the server PID, session ID and creation time before attaching. An unexpected disconnect triggers one automatic retry for a tmux tab. Changing the saved endpoint, credentials or route prevents automatic retry. A missing session can be retried or replaced with a regular shell. A server reboot can terminate tmux and its processes.

On mobile, returning to the app checks the vault before revealing the terminal. If the check fails, use **Retry**. Unlocking keeps live connections in place and discards keystrokes still waiting to be sent when the workspace locked. A pending tmux retry waits for the vault to unlock and the device to report a network connection. If the host remains unreachable, select **Reconnect** once the route is available.

On the next app launch, choose **Restore and connect** on **Hosts** to reopen the previous tabs, mixed split trees (SSH, local terminals, RDP, VNC, and Files), split ratios, and focus. Ordinary shells start fresh (offering an optional **Return to directory** button when a verified working directory was saved, without ever executing arbitrary shell text from a layout), while verified tmux sessions reattach. Desktops paused by a server-side local takeover (`localTakeover`), `serverEnded`, or `permissionRevoked` are never auto-reconnected. If shell discovery fails, retry with the saved layout intact. AnyTerm skips unavailable or repair-flagged targets with a clear notice, never replays commands, and leaves broadcast, clipboard sharing, microphone, folder sharing, and per-session MCP sharing off. The versioned v2 local layout snapshot holds safe identifiers and geometry only — secrets, unsaved endpoints, clipboard, desktop frames, scrollback, commands, file contents, and active permissions are excluded. **Discard** forgets this snapshot. Turn off the startup offer in **Session activity → Settings** to disable saving layouts.

## Run a noninteractive Agent job

Ask the Assistant to run a command in the background. For MCP clients, request `anyterm__run_command` with `background: true` and the existing connection, session and command arguments. Host permissions, session sharing, command policies and approval checks still apply. Background execution always requests an explicit review.

On approval the tool returns a job ID. Use **Agent jobs** to watch elapsed time, bytes received, recent redacted output and exit status, or request cancellation. A client can call `anyterm__command_job` with the same connection and session, the returned `job_id` and an `action` of `status` or `cancel`. The original conversation or MCP client session owns the job. Direct HTTP clients must supply the same nonempty `X-Data-Studio-Client` and `X-Data-Studio-Session` headers on every job request. The stdio bridge supplies these automatically.

These commands use a separate SSH execution channel. Use explicit working directories and keep the SSH connection open. The app allows six concurrent jobs, a 24-hour limit per job and up to 32 in-memory entries. Disconnecting, closing the app or losing access interrupts tracking. Cancellation requests TERM and closes the channel. Detached descendants or servers that ignore the signal may keep running. Verify remote state before repeating a command with side effects. Existing Assistant history and audit settings still apply.

Agent job completion and integrated commands lasting at least ten seconds trigger in-app notices. Cancelled and disconnected jobs stay in the list without a completion notice. Enabling desktop notifications requests system permission. Notifications use generic text and delivery depends on system settings.
