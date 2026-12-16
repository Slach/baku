## Alert fatigue and status communication

1. **Fleeting toasts hide consequential failures** (apps: Slack, mobile dashboards)
   - Evidence: NN/G: a user waited five minutes for content because she missed an error toast that faded after five seconds. — https://www.nngroup.com/articles/indicators-validations-notifications/
   - Agent-first verdict: KEEP — transient feedback is unsafe for render, lint, and revision events the director must act on.
   - Rule for Baku: Never toast render failure, stalled jobs, blocking lint or revision commits; only "Context copied" may toast (1800 ms, bottom-left, max one). Others persist in Farm/Retakes until resolved or acknowledged.

2. **Stacking banners turns warnings into wallpaper** (apps: SaaS dashboards, e-commerce admin)
   - Evidence: Baymard: "Show one banner at a time. Stacking multiple banners overwhelms users and dilutes the urgency of each." — https://baymard.com/blog/banner-ui
   - Agent-first verdict: KEEP — repeated top-of-screen warnings train dismissal.
   - Rule for Baku: Allow at most one 36 px global banner; queue lower-severity items into Farm/Retakes. Critical banners lack a close button until resolved; informational messages never use the global slot.

3. **Expected success states shout as loud as failures** (apps: Vercel, Grafana, Datadog)
   - Evidence: Vercel user: "Successful deployment is an expected result that does not require any additional actions." — https://github.com/vercel/community/discussions/2728
   - Agent-first verdict: KEEP — routine commits flood the console if framed as alerts.
   - Rule for Baku: Revision r26→r27 updates header text ("Latest r27 · 2s ago") and a 2 px timeline tick only — no toast, sound, banner or badge. Red=blocked, amber=needs human, blue=running, grey=done/idle.

4. **Transient blips raise durable alerts** (apps: Grafana, Datadog, render farms)
   - Evidence: Grafana docs: "Alerting on transient failures creates noise and leads responders to ignore them. Require issues to persist before alerting." — https://grafana.com/docs/grafana-cloud/observe-and-act/alert-and-measure-reliability/alerting/guides/best-practices/
   - Agent-first verdict: KEEP — farm retries and frame-time spikes self-resolve constantly.
   - Rule for Baku: Surface a job/lint condition only after it fails two consecutive 10 s polls. Single-poll blips animate the shot block only; recovery appends to Activity with no badge or banner.

5. **One severity ladder handles every event** (apps: Grafana, Datadog, on-call tools)
   - Evidence: Grafana docs: infrastructure alerts fit "lower-severity channels such as dashboards, alert lists, or non-paging destinations" instead of pages. — https://grafana.com/docs/grafana-cloud/observe-and-act/alert-and-measure-reliability/alerting/guides/best-practices/
   - Agent-first verdict: ADAPT — one director is watching, not a 24/7 on-call rotation.
   - Rule for Baku: P0 (render failed/stalled, agent stopped) = persistent banner + Farm badge + optional OS alert; P1 (new take, lint, retake note) = Retakes/Farm row + count badge, no modal; P2 (take done, revision committed) = timeline tick + Activity log. Acknowledge clears badge, not state.

6. **Colour alone carries status meaning** (apps: Grafana, Datadog, BI tools)
   - Evidence: Data School: "treat color as supporting context, not the primary carrier of meaning." — https://www.thedataschool.com/vivek-patel/untitled-245/
   - Agent-first verdict: KEEP — dense dark UI plus red/green dots is ambiguous and inaccessible.
   - Rule for Baku: Every status is icon + 1–2-word label + colour ("Failed", "Rendering", "Needs review", "Done"). Reserve red for blocking, amber for needs-human, blue for running, grey for done/idle; never fill entire rows or shot blocks.

7. **Unbounded warnings train users to ignore all** (apps: Xcode, Swift toolchain, linters)
   - Evidence: Swift Forums: without suppression, "the signal-to-noise ratio will become very bad and in the end, people will just ignore all warnings." — https://forums.swift.org/t/swift-should-allow-for-suppression-of-warnings-especially-those-that-come-from-objective-c/19216
   - Agent-first verdict: KEEP — .blend lint advisories will otherwise pile up invisibly.
   - Rule for Baku: Lint shows severity counts ("2 blocking · 11 advisory"); cap visible advisory rows at 5 then "Show all". Each finding names shot, object and one action ("Ask agent to fix", "Mute on this shot"); no dismiss-all.

8. **Alerts fire for actions the user just took** (apps: Linear, Slack)
   - Evidence: Linear: "We do not send notifications for actions you have taken yourself." — https://linear.app/docs/notifications
   - Agent-first verdict: KEEP — echoing the director's own clicks is pure noise.
   - Rule for Baku: Suppress notifications for current-session actions (cancel job, pin note, copy context) and mark a shot/stem read when its inspector opens. Group remaining alerts one row per revision+shot+take; unread badges clear on tab focus.

9. **Grouping alerts hides frame-level context** (apps: Datadog, Grafana)
   - Evidence: Datadog: service-level grouping "reduces the noise to a minimum by alerting once when the service meets the threshold." — https://www.datadoghq.com/blog/best-practices-to-prevent-alert-fatigue/
   - Agent-first verdict: ADAPT — collapse duplicate alerts, but never hide the exact frame or stem.
   - Rule for Baku: One alert row per revision+shot+take, max three lines, always showing frame, stem and "Copy context"; expanding reveals child lint/farm events.

### Discarded as legacy NLE clutter
- On-call paging machinery (escalation policies, repeat intervals, mute timings, PagerDuty routing): built for 24/7 rotations; Baku has one director — use per-job states and optional OS alerts.
- Infrastructure thresholds (host CPU, SLO burn, pod restarts): irrelevant at 1440×900; surface only job/shot outcomes (rendering, failed, stalled, needs review).
- Toast "Undo delete" and action-required save modals: agent commits are versioned (r26→r27), so rollback lives in revision history, not transient undo prompts.
- Promotional banners, changelog toasts and email digests: growth/async channels outside a pro review surface; keep a static "What's new" link in Help.
