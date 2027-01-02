# Agent activity and operator control

Open **Agents → Chat** for conversations and chat history. Use **Agents → Audit log** for recorded decisions.

Open **Agents → Activity** to review requests and find work across connections. Use **Needs attention** for decisions, requests for input, expired reviews, failures and uncertain outcomes. Search by host, environment, route, capability, caller or request ID. Expand a row for its timeline, expiry, original target and controls. **Related actions** groups a background job with status and cancellation requests from its owner. **Mute jobs 30 min** silences job completion notices locally. Reviews remain visible.

In an SSH pane, open **Command palette → Session activity → Agent jobs** to see just that terminal. **Go to session** activates the original pane. When it has ended, inspect the saved target and reconnect manually if needed. A new tab with the same address has a different runtime identity.

## What the operator controls

| Workflow | Scope |
| --- | --- |
| Assistant | An individual conversation on the reviewed connection. Inspect staged terminal context before sending it. Inserting a proposal creates an editable draft. Running it is a separate decision. |
| MCP | An authenticated local client session. Enable the necessary host capabilities under **Client access**. Terminal output, file operations and resource checks also require sharing the intended terminal. |
| Fixed resource check | Approve one Linux sample or allow the requesting MCP session five minutes on this exact target. End the grant from the task. Changing the target, ending sharing, locking the vault or clearing finished tasks invalidates that scope. |
| Command | The remote account can read or change anything its permissions allow. A read-only policy cannot run a shell, even for a command such as `pwd`. Ask mode reviews commands individually. An explicit Assistant Auto policy can authorize elevated foreground operations. Background commands, destructive actions and file replacements require individual review. |
| File | Check the path, expected revision and proposed text. A matching redacted read can supply a comparison. Otherwise review the full proposed replacement. A changed revision requires another read and decision. Redaction can miss sensitive data. |
| CLI running in an ordinary terminal | Use the prompt, connection state, last terminal output and optional shell integration. A program can print arbitrary text. Only calls routed through AnyTerm's native tools generate authoritative requests. |
| Manual SSH, RDP and VNC | Manual work stays available independently of the Assistant. Agent permissions confer no desktop screen, keyboard, pointer or clipboard access. |

**Take over** stops new actions from the caller in the affected terminal, retires pending decisions and returns to the original pane. Running background jobs have separate cancellation controls. **Revoke caller** stops further access by that conversation or authenticated MCP client session. Session restrictions are local to this app process. A display name is not a durable identity. To prevent a new client session from using saved permissions, disable the relevant client grants or use **Revoke all access**.

The global stop survives app restart. **Resume agent access** allows future requests under configured policies. It cannot replay a command, reopen shared terminals or revive an old decision. An agent request cannot unlock a locked vault. External programs launched outside these tools remain under the operator's control.

After cancellation or a lost channel, check the remote process, file revision or expected service state before trying again. Closing an SSH execution channel cannot prove that a process and its descendants exited. An unconfirmed result stays **Outcome unknown**. A failed action may still have changed remote state.

## Review and export the audit log

Open **Agents → Audit log** to review completed operations. Filter by risk and, where available, by actor. The first 100 matching records are shown initially. Load more to inspect earlier records. Export includes all loaded matches, up to the most recent 2,000 records, even when only the first page is visible. This limit applies to export and display, independently of storage retention.

Choose **Export JSON** for structured data or **Export CSV** for a spreadsheet. The file picker saves a snapshot of the filtered records. Cancel leaves the destination unchanged. On a failed refresh, retry before exporting. CSV escapes fields that a spreadsheet might interpret as formulas. JSON preserves their original text.

## Local event contract v1

The native execution endpoint owns the ledger. `agent_activity` returns a full snapshot. Time fields are Unix milliseconds for display. Deadlines are enforced on the endpoint's monotonic clock.

| Field | Meaning |
| --- | --- |
| `version`, `generatedAt`, `entries` | Schema version 1, snapshot time and newest requests first. Apply only the latest outstanding refresh. |
| `paused`, `blocked`, `taken`, `restricted`, `temporary` | Global stop, blocked caller IDs, operation IDs affected by takeover, caller IDs with restrictions and diagnostic expiry by operation ID. |
| `taskId`, `id`, `requestId`, `attemptId`, `jobId` | Related work, operation, one-use decision, optional dispatch attempt and optional background job. Separate operations may have identical arguments. |
| `source`, `callerId`, `caller`, `capability` | Access channel, opaque local owner reference, display label and exact operation. Raw authentication material stays native. |
| `target` | Saved host ID, connection ID, runtime session ID, environment, reviewed account and endpoint label, ordered route and revision vector. Opening a terminal binds its runtime ID during the connection attempt. Local and list operations have no saved remote route. |
| `startedAt`, `expiresAt`, `phase`, `events[]` | Request creation, optional review deadline, current state and the complete retained timeline. Each event has `sequence`, `phase`, `at` and a bounded `cause`. |

Events start at sequence 1 for each operation. Treat the pair of operation ID and sequence as the event key. Ignore duplicate deliveries. A gap, unknown schema or inconsistent final event requires a fresh snapshot before acting. Never reconstruct missing events from terminal output.

1. A request starts as `requested`. A required decision enters `waitingApproval`. Rejection, expiry or revocation retires that request. A policy or operator approval records `approved`.
2. Only one transition to `dispatched` can allocate an attempt. `waitingInput` covers terminal setup. `running` records local execution acceptance. `outputAvailable` denotes a response or observed job output. Neither event proves remote success.
3. `cancelRequested` records intent. Terminal states are `succeeded`, `failed`, `cancelled`, `rejected`, `expired`, `revoked` and `unknown`. A command requires a verified successful exit to succeed. Late events cannot overwrite a terminal outcome.

The native review record binds the authenticated origin, capability, original payload, target and deadline. Assistant callbacks also match the conversation and provider call ID. Direct runs use a one-use confirmation token. MCP decisions resolve the existing pending request and approved session. Execution rechecks the grant and destination. Access is checked again before returning results. Output and verdicts from another client cannot confer approval.

### Future device handoff

A future authenticated device can request a redacted snapshot, then submit a decision with the version, execution endpoint ID, task and request IDs, last observed sequence, target revision, decision ID, verdict and requested scope. The endpoint must authenticate the operator, match the original request and payload, check freshness and atomically claim the decision. Its receipt must identify the same request and decision, accepted or rejected state, server time and sequence, and attempt ID if dispatched. On stale state, missing acknowledgement or timeout, refresh the original endpoint. Never resubmit a side effect based on a device notification. Version 1 runs locally and exposes no remote approval transport.

### Retention and boundaries

The app keeps at most 128 operation receipts in memory and evicts finished entries first. It refuses new work when all slots are live. Terminal events contain no command bodies, file text, raw output or authentication tokens. The preview cache holds up to eight redacted reads of at most 64 KiB each for comparison within five minutes. Clearing finished tasks drops those baselines and temporary diagnostics. Caller restrictions remain enforceable after clearing. Chat deletion also removes the corresponding completed Assistant activity. The existing audit tables retain attribution and outcome metadata separately from chat history. Clearing the task list does not delete immutable audit records.

The MCP bridge authenticates local requests with a bearer credential. Its stdio adapter supplies a per-process session ID. Direct bridge callers must send one nonempty client and session header each. Protect the local OS account and discovery credentials. A process with access to the same bearer material and client identifiers is inside this trust boundary. These controls do not sandbox other software running as the user.
