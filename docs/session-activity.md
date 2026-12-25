# Shell integration and session recovery

Open **Session activity** beside Find in an SSH terminal. The Commands view follows the selected pane. Agent jobs shows tasks from all SSH hosts in this app.

## Choose how the host reports commands

**Settings → Shell on this host** starts in **Automatic**. AnyTerm keeps the host's login shell and reads existing OSC 7, 133 and 633 markers. Ordinary terminal input works without markers. A host that reports only its working directory enables directory following without command timing.

If the Commands view stays empty, select **Bash 4.4+**, **Zsh** or **Fish** and open a new regular SSH tab or split. The server must allow SSH exec requests and have the selected shell installed. These modes start interactive, non-login shells with temporary hooks. Login-only settings such as PATH changes in `.bash_profile`, `.zprofile` or Fish `status is-login` blocks may be missing. Choose Automatic to keep the normal login environment. The hooks leave startup files unchanged. Zsh uses a private temporary startup directory with cleanup on exit or hangup. Choose **Off** to stop processing markers, suggestions and path links for this host. Open a new session to return to the normal login shell. tmux discovery has a separate switch.

- **Commands** keeps up to 100 blocks per open pane, with elapsed time, exit code when reported, and a bounded excerpt of recent visible output. Full-screen programs and multiplexers may suppress markers. Some edited, hidden or multiline commands have no title.
- **Review with AI** prepares a redacted excerpt for a failed command. Inspect it, remove any remaining sensitive data and send it when ready. The Assistant keeps an existing draft. Nothing is sent automatically.
- **History suggestions** use recent and frequent commands from this saved host. With command history enabled, type at least two visibly echoed characters at an integrated prompt. Use Alt + Right (Option + Right on macOS) or click the suggestion to insert its suffix. Escape dismisses it. Older history without a host ID stays available in the command library.
- **Files** follows the reported directory on the same SSH session. A click on a recognized Unix path such as `/tmp/build.log` or `./src/main.rs:21` opens the remote editor. Relative paths require a known directory. An open editor keeps its current file. Click once to focus an inactive split, then click a path to open it. Leaving Files cancels a pending open request. Turn off directory following independently if you prefer to browse manually.

## Keep interactive work alive

For a remote coding agent or build that should survive a dropped connection, install tmux on the host and use **tmux → New tmux session** before starting work. The session opens in a new tab. **Attach** also opens an existing session without detaching its other clients. Discovery queries the default tmux server on connect unless disabled. Use **Refresh** to query it manually.

Use Ctrl+B then D with the standard tmux bindings to detach. **Reconnect** checks the server PID, session ID and creation time before attaching. An unexpected disconnect triggers one automatic retry for a tmux tab. Changing the saved endpoint, credentials or route prevents automatic retry. A missing session can be retried or replaced with a regular shell. A server reboot can terminate tmux and its processes.

On the next app launch, choose **Restore and connect** on **Hosts** or **Sessions** to reopen the previous tabs, mixed split trees (SSH, local terminals, RDP, VNC, and Files), split ratios, and focus. Ordinary shells start fresh (offering an optional **Return to directory** button when a verified working directory was saved, without ever executing arbitrary shell text from a layout), while verified tmux sessions reattach. Desktops paused by a server-side local takeover (`localTakeover`), `serverEnded`, or `permissionRevoked` are never auto-reconnected. If shell discovery fails, retry with the saved layout intact. AnyTerm skips unavailable or repair-flagged targets with a clear notice, never replays commands, and leaves broadcast, clipboard sharing, microphone, folder sharing, and per-session MCP sharing off. The versioned v2 local layout snapshot holds safe identifiers and geometry only — secrets, unsaved endpoints, clipboard, desktop frames, scrollback, commands, file contents, and active permissions are excluded. **Discard** forgets this snapshot. Turn off the startup offer in **Session activity → Settings** to disable saving layouts.

## Run a noninteractive Agent job

Ask the Assistant to run a command in the background. For MCP clients, request `anyterm__run_command` with `background: true` and the existing connection, session and command arguments. Host permissions, session sharing, command policies and approval checks still apply. Background execution always requests an explicit review.

On approval the tool returns a job ID. Use **Agent jobs** to watch elapsed time, bytes received, recent redacted output and exit status, or request cancellation. A client can call `anyterm__command_job` with the same connection and session, the returned `job_id` and an `action` of `status` or `cancel`. The original conversation or MCP client session owns the job. Direct HTTP clients must supply the same nonempty `X-Data-Studio-Client` and `X-Data-Studio-Session` headers on every job request. The stdio bridge supplies these automatically.

These commands use a separate SSH execution channel. Use explicit working directories and keep the SSH connection open. The app allows six concurrent jobs, a 24-hour limit per job and up to 32 in-memory entries. Disconnecting, closing the app or losing access interrupts tracking. Cancellation requests TERM and closes the channel. Detached descendants or servers that ignore the signal may keep running. Verify remote state before repeating a command with side effects. Existing Assistant history and audit settings still apply.

Agent job completion and integrated commands lasting at least ten seconds trigger in-app notices. Cancelled and disconnected jobs stay in the list without a completion notice. Enabling desktop notifications requests system permission. Notifications use generic text and delivery depends on system settings.
