## Agent status, review and steering failures in AI coding agents

1. **“Waiting for approval” with no approval control** (apps: Cursor)
   - Evidence: “status at the bottom displays ‘Waiting for approval’ but I don’t see any tool in the agent that I can interact with.” — https://forum.cursor.com/t/waiting-for-approval-bug/149305
   - Agent-first verdict: KEEP — a blocked state without the blocking object leaves the director with nothing to act on.
   - Rule for Baku: every “Waiting on you” state links to the exact pending item (revision, shot, take, frame) in one click; never show the label alone.

2. **Blocked sub-agents hidden behind a “working” badge** (apps: Cursor)
   - Evidence: “The main conversation only shows ‘Waiting for subagent’ … The agents badge shows ‘N working’.” — https://forum.cursor.com/t/subagent-waiting-for-user-action-is-hidden/169164
   - Agent-first verdict: KEEP — render-farm jobs and inspectors run in parallel and will block the same way.
   - Rule for Baku: one persistent “Needs attention” roll-up listing job, shot, and what it wants; “N working” must never include a blocked job.

3. **Ambiguous status vocabulary, “done” while awaiting review** (apps: Cursor, GitHub Copilot)
   - Evidence: “The status for an agent waiting for plan approval shows up as a complete status instead of needs attention.” — https://forum.cursor.com/t/agent-window-statuses-broken/157310
   - Agent-first verdict: ADAPT — film jobs have more stages, so the enum must be stricter, not looser.
   - Rule for Baku: one fixed state set per job (Queued, Rendering, Needs review, Blocked, Failed, Approved); “Done” is illegal until a revision is explicitly approved.

4. **Silent hangs indistinguishable from thinking** (apps: Copilot, Replit, Claude Code)
   - Evidence: “The user cannot tell whether the agent is computing, waiting on a tool result, or simply stalled.” — https://github.com/microsoft/vscode/issues/327886
   - Agent-first verdict: KEEP — long renders are exactly where “thinking” and “dead” blur.
   - Rule for Baku: each job shows last activity timestamp and current step; after 90s without output, switch to a distinct amber “Stalled — last event 90s ago” state with a cancel button.

5. **Edits streaming invisibly or collapsing to a summary** (apps: Claude Code)
   - Evidence: “I only see problems after the edit is complete … Claude completing a file with errors I could have caught mid-edit.” — https://github.com/anthropics/claude-code/issues/21762
   - Agent-first verdict: KEEP — a director should watch shots land, not read a recap.
   - Rule for Baku: every render job streams per-shot, per-take updates into the timeline live; never replace progress with a count like “ran N jobs”.

6. **Review state lost per unit of change** (apps: VS Code Copilot, Windsurf)
   - Evidence: “individual diff blocks have no Accept, Undo, or Reviewed state … insufficient when an agent changes many unrelated locations” — https://github.com/microsoft/vscode/issues/337279
   - Agent-first verdict: ADAPT — unit is shot/take, not source hunk.
   - Rule for Baku: Reviewed flags attach to (revision, shot, take); a new revision r28 clears only flags for shots it changed, with an explicit “changed since review” mark.

7. **Overloaded interrupt keys trigger destructive actions** (apps: Claude Code)
   - Evidence: “pressing ESC causes two unintended actions: Closes the diff modal (intended) … Interrupts the running Claude agent” — https://github.com/anthropics/claude-code/issues/10910
   - Agent-first verdict: KEEP — accidental cancellation of a 40-minute render is costly.
   - Rule for Baku: Esc closes the topmost overlay only; Cancel job is a distinct, labelled button with confirmation, never bound to a multi-press shortcut.

8. **No mid-run steering, only stop-and-restart** (apps: Claude Code, Replit, Cursor)
   - Evidence: “I either have to interrupt and potentially derail the current work, or try to remember it until Claude finishes.” — https://github.com/anthropics/claude-code/issues/50246
   - Agent-first verdict: KEEP — directors think of notes while watching, not after a job ends.
   - Rule for Baku: retake note composer offers two explicit buttons — “Queue for next pass” (with visible pending count) and “Steer now” (delivered to running job, confirmed by a state change) — plus a separate Cancel job.

9. **Loops consume budget while ignoring feedback** (apps: Devin, Cursor, Replit)
   - Evidence: “stuck in a loop where it was trying to resolve linter errors but cycling between changes that it had made previously” — https://frontierai.substack.com/p/one-month-of-using-devin
   - Agent-first verdict: ADAPT — loop detection becomes repeated failed takes or re-renders on one shot.
   - Rule for Baku: when the same shot fails the same lint check twice, freeze auto-retry and raise a Needs attention card naming the check and prior attempts.

### Discarded as legacy NLE clutter
- Per-hunk diff editors with line-level accept/reject (VS Code, Windsurf) — Baku directors judge rendered takes, not code or parameter diffs; the review unit is the shot/take.
- Terminal scroll-redraw, copy-paste and permission-prompt frequency complaints (https://hackerfriction.org/products/claude-code.html) — terminal I/O quirks, not agent-state design.
- Worktree merge-back conflicts and git staging workarounds (https://github.com/microsoft/vscode/issues/316336) — repository mechanics with no analogue in a render console.
- Plan-file naming and raw shell-command log verbosity — implementation detail; only the surfaced current step matters on screen.
