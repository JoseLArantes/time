# The Anatomy of Time-Tracking Systems
### A Conceptual Reference on Manual and Automatic Time Capture across macOS, Windows, and Linux

**Nature of this document:** Pure reference and analysis. It describes mechanisms, models, tradeoffs, and failure modes. API and subsystem names appear as *conceptual anchors* — the vocabulary of the domain — not as implementation guidance. Nothing here is a recipe.

**Reading map:**
- **Part 1** — Foundations: what "time" means, the two data primitives, product taxonomy
- **Part 2** — Manual systems dissected
- **Part 3** — Automatic systems dissected: the sensing stack (answers *processes vs. active window* directly)
- **Part 4 / Session I** — macOS
- **Part 5 / Session II** — Windows
- **Part 6 / Session III** — Linux
- **Part 7** — Cross-platform synthesis
- **Part 8** — Measurement validity, failure modes, adversarial dynamics
- **Part 9** — Privacy, ethics, legal, and platform policy
- **Part 10** — Product landscape as case studies
- **Part 11** — Glossary

---

# Part 1 — Foundations: What Is Actually Being Measured

## 1.1 The four notions of "time"

Every time-tracking system implicitly chooses which of four quantities it measures. Conflating them is the most common conceptual error in the domain.

| Notion | Definition | Who needs it |
|---|---|---|
| **Wall-clock time** | Elapsed real time between two instants, regardless of activity | Attendance, shift work |
| **Active time** | Time during which the user is demonstrably present and engaged (input activity, unlocked session) | Productivity analytics |
| **Attentive time** | Time during which the user's attention is on a task — which may include reading without typing, watching, thinking, whiteboarding | The honest ideal; only partially observable |
| **Declared/billable time** | Time a human *asserts* belongs to a project, subject to rounding, policy, and intent | Billing, invoicing, compliance |

A stopwatch measures wall-clock time between human decisions. An automatic tracker measures a *proxy* for attentive time (foreground window + input recency). A timesheet records declared time. **No sensor measures billable intent** — billability is a human judgment layered on top of evidence. This is the conceptual ceiling of full automation and the reason the most sophisticated products are hybrids.

## 1.2 The two fundamental data primitives

All systems in this space reduce to one of two primitives, or a combination:

**The Interval (Entry).** A bounded span: `{start, end, description, project/task, tags, billability, user}`. Manual tools are interval-native. Intervals carry *intent* and are directly reportable. Their weakness: boundaries are human-asserted and therefore biased (rounding, forgetting, retroactive reconstruction).

**The Event (Heartbeat / Observation).** A point-in-time sample: `{timestamp, app identity, window title, url?, input-active?, session state}`. Automatic tools are event-native. Duration is *derived*, never stored directly — it emerges from coalescing adjacent compatible events (sessionization). Their weakness: events carry *evidence without intent*; a heartbeat saying "VS Code, file auth.ts" does not say which client it was for.

The architectural duality that defines modern hybrids (Timing, Memtime, Rize, ManicTime): an **evidence timeline** built from events, and a **declaration layer** of intervals built by human review, rules, or inference over that evidence. The two layers have different mutability, different privacy tiers, and different truth claims.

## 1.3 Clocks: the three-clock problem

Time-tracking sits on three distinct clocks that disagree:

1. **Wall clock** — subject to NTP slew, manual changes, timezone travel, DST transitions. Correct for *labeling* when something happened; wrong for *measuring* how long it lasted.
2. **Monotonic clock** — immune to wall adjustments, but on most platforms it pauses or behaves ambiguously across system sleep. Correct for durations within a wake period.
3. **Input-idle clock** — "seconds since last keyboard/mouse event," maintained by the OS itself (each platform exposes one). This is a *third* clock: it measures absence, not presence.

Every serious system anchors events to wall time (UTC) while computing durations from monotonic deltas, and treats sleep/resume and clock jumps as first-class timeline discontinuities rather than noise. DST creates real 23-hour and 25-hour days; a "hours per day" report that assumes 24 is subtly wrong twice a year.

## 1.4 Product taxonomy

| Class | Capture model | Examples |
|---|---|---|
| Stopwatch/timer | Human start/stop of intervals | Toggl Track, Clockify, Harvest, Kapow |
| Timesheet/retro-entry | Human reconstruction into grids | Kimai, Everhour, Harvest sheets |
| Embedded timers | Timers injected into third-party SaaS UIs via extensions | Everhour, TrackingTime, Clockify extension |
| Punch/kiosk/attendance | Identity + instant, often shared device or geofenced mobile | QuickBooks Time, Deputy, Jibble |
| Pomodoro/focus | Fixed-interval discipline + interruption logging | Focus To-Do, Session, Windows Clock Focus sessions |
| Tangible/hardware | Physical state switch maps to activity | Timeular (BLE octahedron) |
| Domain-instrumented | Heartbeats from inside a tool (editor, terminal) | WakaTime, Code Time |
| Calendar-derived | Events imported and treated as time facts | Reclaim, Clockwise, Viva Insights (server-side) |
| Automatic desktop | OS-level sensing of foreground activity | RescueTime, ActivityWatch, Timing, Qbserve, ManicTime, Memtime, Rize |
| Hybrid evidence→declaration | Automatic timeline + human review into entries | Timing, Memtime, Rize, ManicTime, Toggl suggestions |
| Surveillance/bossware | Same sensing plus screenshots, content capture, scoring | Hubstaff, Time Doctor, ActivTrak, Teramind, DeskTime |
| OS-native wellbeing | Vendor's own usage journaling | Apple Screen Time, Android Digital Wellbeing, Windows Recall (adjacent) |

The critical observation: **the bottom four rows share nearly identical sensing substrates.** The differentiator is not technology but data model, consent posture, retention, and who the data serves. This is a product-ethics decision disguised as an architecture decision.

---

# Part 2 — Manual Systems Dissected

## 2.1 The timer state machine

A manual timer is a small state machine: `idle → running → (paused) → stopped → entry`. Two deep design choices hide inside it:

- **Running state as derived vs. accumulated.** A robust timer stores only a start timestamp (plus accumulated pause spans); "elapsed" is derived against the clock at render time. A fragile timer ticks and accumulates. The derived model survives crashes, relaunches, and sleep — the running timer is *reconstructed*, not *resumed*. This is why mature timers restore correctly after a reboot and naive ones lose time.
- **Single vs. concurrent timers.** Single-timer systems enforce a mutual-exclusion invariant: starting B stops A. This makes overlap impossible by construction and matches the "one attention" model. Concurrent-timer systems allow overlapping intervals and push conflict resolution into reporting. Most billing tools choose single-timer; most attendance systems allow parallel cost codes.

**Overlap policy** is a data-model commitment: forbid, auto-split (starting B truncates A), merge, or allow-with-warning. Retroactive entry breaks any "no overlap" invariant that real-time start/stop enforced, so the invariant must live in the data layer, not the timer UI.

## 2.2 The entry schema and its billing semantics

Beyond start/end, the mature entry model carries: project → client hierarchy, task, tags (orthogonal facets), billable flag, hourly rate resolution (task rate > person rate > project rate > default — a cascade), rounding rules, lock/approval state, and audit provenance (who created/edited, from which device, manually or from suggestion).

**Rounding** is conceptually loaded: nearest/up/down to 5/6/10/15-minute increments, applied per-entry vs. per-day-total, produces materially different invoices and different legal exposure (US FLSA litigation history around rounding neutrality). Rounding is a *policy layer* over raw intervals, never a mutation of them — systems that round at capture time destroy evidence.

**Period locking and approval** turn entries into immutable financial records: submitted → approved → invoiced → locked, with edits requiring audit-trailed amendments. This is event-sourcing thinking applied to timesheets.

## 2.3 Friction, memory, and the manual capture problem

Manual tracking fails for cognitive reasons, not technical ones:

- **The tracking tax:** every start/stop is an interruption. Research on interrupted work (Gloria Mark et al.) puts the cost of a context switch at minutes to tens of minutes; a tool that demands 20 switches/day taxes the very resource it measures.
- **Retrospective reconstruction error:** end-of-day or end-of-week recall underestimates fragmented work, overestimates salient work, and smooths away interruptions. Recognition beats recall — humans identify a shown timeline far more accurately than they reconstruct a blank grid. This single fact is the entire premise of the evidence→declaration hybrids.
- **Compliance decay:** manual capture rates collapse without reminders, defaults, or embedded affordances (timer buttons inside Jira/GitHub/Asana — "context injection," where the host application supplies task identity at start time, eliminating the description-typing step).

Manual systems counter friction with: idle prompts ("you were away 14 min — keep or discard?"), calendar backfill, entry cloning/continue, global hotkeys, natural-language quick entry ("2h design review #proj"), Pomodoro cadence, and tangible switches (Timeular's flip-to-track: physical orientation *is* the state machine, exploiting proprioception instead of UI navigation).

## 2.4 Idle handling in manual tools

Even manual tools need the OS idle clock. The idle event forces a three-way decision — discard the gap, keep it billed to the running task, or retroactively reassign it — and the choice is usually surfaced as a prompt on return. The idle threshold (commonly 3–10 minutes) is a product judgment: reading and thinking produce no input, so aggressive thresholds systematically undercount contemplative work. This is the **input-absent attention problem**, and it recurs everywhere in Part 3.

---

# Part 3 — Automatic Systems Dissected: The Sensing Stack

## 3.1 The direct answer: processes or active window?

**Neither alone. Automatic trackers are built on a conjunction, and the foreground window — not the process list — is the primary signal.**

The canonical definition of "what the user is doing right now" in virtually every automatic tracker is:

> **(identity of the app owning the focused/foreground window) + (that window's title) + (recency of keyboard/mouse input) + (session unlocked and machine awake)**

Each conjunct does distinct work:

- **The process list alone is nearly useless for attention.** Hundreds of processes run; `chrome` running says nothing about whether the user is looking at it. Process *metadata* matters, but as **identity substrate**, not attention signal: executable path, bundle identifier, PID, signer — these make "which app is this?" stable across renames, windows, and instances.
- **The foreground/focused window** is the OS's own answer to "what is the user interacting with." It is a single, authoritative, cheap-to-query fact on all three platforms.
- **The window title** is the disambiguator that converts app-level time into task-level time. "VS Code" is an app; "auth.service.ts — payments-api — VS Code" is a project. "Chrome" is an app; "Q3 Budget — Google Sheets — Chrome" is a client engagement. Title parsing is where automatic tracking earns its value.
- **Input recency** gates *presence*. Foreground app + no input for 10 minutes = the user left with the app open. Without this conjunct, every tracker would bill overnight idle screens.
- **Session state** (locked, screensaver, sleep, fast-user-switch, remote disconnect) gates *validity*. A locked machine's foreground window is meaningless.

Background processes matter in exactly one niche: **machine time vs. human time** (compiles, renders, exports, downloads). A few domain tools account for it; attention trackers deliberately ignore it.

## 3.2 The full signal inventory

Beyond the canonical conjunction, the observable universe — ordered by ubiquity and inversely by invasiveness:

| # | Signal | What it resolves | Cost / permission |
|---|---|---|---|
| 1 | Foreground window → owning app | Primary attention target | Cheap; mostly permission-free |
| 2 | Window title | Document/tab/task context | macOS: gated; Win/Linux(X11): open |
| 3 | Process identity (path, bundle ID, AUMID, WM_CLASS, signer) | Stable app identity, instance disambiguation | Cheap; some elevation boundaries |
| 4 | Last-input time / input events | Presence, idle, activity% | Aggregate timing cheap; event taps gated |
| 5 | Session lock / screensaver / sleep / logon state | Timeline validity boundaries | Cheap, event-driven |
| 6 | Document association (represented file URL via accessibility) | File-centric attribution without title parsing | Accessibility permission |
| 7 | Browser URL | Site/page-level truth behind generic tab titles | Extension, accessibility tree, or scripting |
| 8 | Window geometry, z-order, visibility, multi-monitor | Split attention, PiP, visible-but-unfocused | Cheap; dead on Wayland |
| 9 | Media playback, mic/camera in use | Meeting detection, passive watching vs. idle | Platform-specific, some gated |
| 10 | Calendar/meeting state | "In a meeting" attribution without input | Cloud APIs or window heuristics |
| 11 | Editor/terminal heartbeats (file, language, project, git branch, cwd) | Deep work context | In-tool instrumentation |
| 12 | Accessibility tree (tab titles, field values, selected text) | Everything titles can't express | Heavy permission; performance cost |
| 13 | Screenshots (+OCR) | Ground truth; reconstructability | Most gated; most invasive |
| 14 | Keystroke *content*, clipboard, network/DNS | Surveillance-grade; not needed for time | Legally and ethically distinct class |

Signals 1–5 constitute the **standard stack** (ActivityWatch, RescueTime, Timing, ManicTime, Memtime all live here). Signals 6–11 are the **enrichment tier** that separates premium products. Signals 12–14 are the **surveillance tier** — technically continuous with the rest, ethically discontinuous.

## 3.3 Sampling vs. event-driven acquisition

Two acquisition philosophies, usually combined:

**Polling.** A loop queries the foreground window every *T* seconds (typical products: ~1s for window watchers, ~5s for idle watchers; RescueTime-class tools aggregate locally at second-scale). Properties:
- Boundary error up to *T* per transition; with *T*=1s and ~200 switches/day, worst-case error is minutes/day — acceptable.
- Short visits shorter than *T* are missed entirely (alt-tab flickers, notification toasts). This is a *feature*: sub-second visits are noise, not work.
- Robust: no missed-event pathology; the poll after resume re-establishes truth.
- Cost: wakeups, battery, the observer effect (Part 8).

**Event-driven.** The OS pushes focus changes: macOS `NSWorkspace` activation notifications and AX observers; Windows `SetWinEventHook` (`EVENT_SYSTEM_FOREGROUND`, `EVENT_OBJECT_NAMECHANGE` for titles); X11 `PropertyNotify` on `_NET_ACTIVE_WINDOW`. Properties:
- Exact transition timestamps; near-zero idle cost.
- **Incomplete coverage:** events are missed during sleep, hook death, elevation boundaries (Windows integrity levels), compositor restarts (Linux), and permission revocation. Event-only systems develop silent timeline holes.

**The mature pattern is hybrid:** events for precision, a slow heartbeat poll (5–60s) for reconciliation and hole-filling, plus explicit sleep/wake/lock/unlock events as timeline segment boundaries.

## 3.4 Sessionization: turning samples into durations

Raw samples are not time. The transformation pipeline:

1. **Normalization** — canonical app identity + cleaned title per sample (Part 3.5).
2. **Coalescing** — adjacent samples with identical identity merge into a session; the session's duration is the span, optionally extended by half the poll interval at each boundary (the midpoint convention) or by a fixed tail.
3. **Gap tolerance (hysteresis/debounce)** — a 2-second detour to a notification shouldn't split a 40-minute coding session. Systems apply a minimum-duration threshold (transient windows under ~1–3s are absorbed into the surrounding session) and a gap-merge window (same app returning within ~5–30s continues the session). Without hysteresis, timelines shimmer with thousands of micro-entries — the **flicker problem**, whose sources are cataloged per-OS in Parts 4–6.
4. **Idle gating** — samples with input-idle beyond threshold are marked AFK; AFK spans either terminate sessions, become explicit "idle" segments, or trigger return-prompts.
5. **Attribution** — rules/classifiers map sessions to projects/categories (Part 3.6).

**The heartbeat alternative (WakaTime model):** no polling at all. The instrumented tool emits a heartbeat on meaningful actions (keystroke, save, file switch), rate-limited (roughly one per entity per couple of minutes). Duration is inferred: consecutive heartbeats within a timeout (typically ~2 minutes) extend one session; a gap longer than the timeout ends it. This measures *engagement bursts*, not wall presence — reading documentation for 10 minutes without typing produces zero coding time, which is either a bug or the honest definition of "coding," depending on the product's philosophy. It is the cleanest illustration that **the duration model is a definitional choice, not a measurement given.**

## 3.5 Identity and normalization

The deceptively hard problem: "the same app" must mean the same thing across windows, instances, versions, and platforms.

- **Identity keys differ per OS:** macOS bundle ID (`com.microsoft.VSCode`) — the gold standard, stable and human-readable; Windows executable path + version-resource product name, plus AppUserModelID for Store/PWA apps; Linux `WM_CLASS`/Wayland `app_id` matched against `.desktop` file IDs (the `StartupWMClass` heuristic), with cgroup names as a modern fallback.
- **Host-process traps:** Windows UWP apps foreground an `ApplicationFrameHost.exe` window while the real app is a child; Electron apps are all Chromium internally but distinct products externally; browsers are one process tree hosting infinite unrelated activities. Identity must be resolved at the *window/document* level, not the process level — reinforcing §3.1.
- **Title grammar is app-specific:** separators (` — `, ` - `, ` • `), modified-markers (`●`, `*`), ordering (document-first vs. app-first), truncation, localization, emoji, RTL text. Rule engines are per-app adapters over this grammar. Titles are also *client-declared and untrusted* (a window can claim anything), and absent for custom-rendered UIs (games, some terminals).
- **The URL gap:** tab titles lie by omission — "Inbox (3)" doesn't say which mail system; "Document" doesn't say which client's doc. URL acquisition is the single biggest enrichment problem, solved three ways: browser extension (+ native messaging or localhost bridge), accessibility-tree reading of the address bar/web area, or per-app scripting (macOS). Each has a different permission and reliability profile per OS (Parts 4–6).
- **Categorization** layers on top: deterministic user-editable rules (regex on title/URL/app, specificity-ordered), category taxonomies with productivity weights (RescueTime's pulse-score model), and increasingly ML — from naive title classifiers to embedding/LLM-based task inference and clustering that *discovers* projects from title streams (the Rize/Memtime direction). A deep policy question: when rules change, is history **recomputed** (analytics view: yes) or **frozen** (billing view: yes)? Hybrid systems keep raw evidence immutable and re-derive only the interpretation layer.

## 3.6 Reconciliation: evidence meets declaration

The hybrid workflow, conceptually:

- The evidence timeline is complete, unjudged, local.
- Suggestions map evidence spans to projects via rules, similarity to past entries, calendar overlap, or classifiers — each with a **confidence** and **provenance** (auto-rule / user-drag / calendar / suggestion-accepted).
- Human review converts spans into entries (drag-to-entry, accept-suggestion, batch-assign). Corrections feed back into rule creation — a supervised learning loop with the user as labeler.
- The **untracked remainder** (offline, away-from-keyboard meetings, phone calls, whiteboards) is reconciled from calendar or manual entry. The "100% coverage" claim is a fallacy: desktop sensing observes desktop attention, not work.

**Allen's interval algebra** (before / meets / overlaps / during / starts / finishes / equals) is the natural formal vocabulary for every operation here: merging evidence with entries, calendar overlap, overlap validation, split-on-conflict. Systems that model intervals explicitly get these operations right; systems that model only "hours per day" cannot express them.

## 3.7 Storage, sync, and aggregation

- **Local-first append-only event store** (SQLite is the de facto substrate; ActivityWatch's per-watcher "buckets" with heartbeat-merge semantics are the canonical open design), with materialized sessions and rollups as derived, rebuildable views.
- **Retention/downsampling:** raw second-scale events age into minute-scale aggregates; titles (sensitive) may never leave the device while aggregates (shareable) sync — a **privacy-tiered replication** model.
- **Multi-device union:** one human, several machines. Overlapping activity across devices is unioned for presence but must not be double-summed for totals; per-device provenance is retained. Clock skew between devices makes wall-time merging approximate; monotonic clocks are device-local and cannot be compared across machines at all.
- **Sync conflict models:** server-authoritative last-write-wins (simple SaaS), event-sourced idempotent append (heartbeats dedupe naturally), or CRDTs (rare; intervals merge poorly). Deletion needs tombstones; offline needs idempotency keys.

---

# Part 4 / Session I — macOS

## 4.1 Architectural context

macOS presents a **layered, permission-gated, notification-rich** environment. The relevant stack: XNU kernel → `launchd` → per-user GUI session (Aqua) → **WindowServer** (compositor, owner of all window geometry and z-order) with the SkyLight/Quartz services beneath AppKit. Apps are bundles with stable identifiers registered in LaunchServices. Two facts shape everything:

1. **The GUI session is per-user.** A system daemon (`LaunchDaemon`) has no connection to WindowServer and cannot see windows at all; sensing agents live as per-user `LaunchAgents` or login items. Fast user switching creates parallel sessions with separate foreground truths.
2. **TCC (Transparency, Consent, Control)** is a hard, user-facing permission wall over exactly the signals trackers need. There is no programmatic grant; grants are bound to the app's code signature (identity changes on re-signing invalidate them — a real operational phenomenon for auto-updating trackers).

## 4.2 The permission tiers (the defining structure of macOS tracking)

| Tier | Signals | Gate |
|---|---|---|
| 0 | Frontmost app (bundle ID, name, PID), app launch/quit/activate events, display sleep, system sleep/wake, session active/resign | **None** |
| 1 | Window titles + geometry via window list | **Screen Recording** (since Catalina, titles are treated as screen content) |
| 1′ | Focused window title, document URL, UI element details | **Accessibility** |
| 2 | Browser tab URLs via app scripting | **Automation** (per target app, AppleEvents) |
| 3 | Global input event stream | **Input Monitoring / Accessibility** (event taps) |
| — | Aggregate idle time (`CGEventSourceSecondsSinceLastEventType`, IOKit `HIDIdleTime`) | **None** — timing, not content |
| 4 | Screenshots | **Screen Recording** (persistent) |
| — | Other apps' private data (e.g., Safari history DB, `knowledgeC.db`) | **Full Disk Access** |

This tiering is why macOS trackers have elaborate onboarding rituals, why their capability degrades gracefully (app-level tracking works with zero permissions; title-level needs one grant; URL-level needs another), and why **Mac App Store distribution is effectively closed** to automatic trackers: the App Sandbox forbids cross-app accessibility, event taps, and arbitrary AppleEvents. The category lives outside MAS (Developer ID + notarization + hardened runtime).

A recent structural shift: **Sequoia-era periodic re-consent** for persistent screen capture (monthly re-approval for legacy capture paths), turning a one-time grant into a recurring relationship — with obvious churn consequences for title-based trackers. ScreenCaptureKit's picker-based flows trade persistence for per-pick consent.

## 4.3 Focus and window sensing mechanisms

**App level (permission-free):** `NSWorkspace.frontmostApplication` and `NSRunningApplication` (bundle ID, localized name, executable URL, PID, activation policy). `NSWorkspace` notifications — `didActivateApplication`, `didLaunch`, `didTerminate` — give an exact, event-driven app-switch stream. This alone yields a complete app-level timeline with zero prompts, and is the floor every macOS tracker stands on.

**Window level:** `CGWindowListCopyWindowInfo` enumerates on-screen windows front-to-back with owner PID/name, bounds, layer, and — gated by Screen Recording — `kCGWindowName` (title). Nuances that matter conceptually:
- **Z-order ≠ focus.** The first layer-0 window is *usually* the focused one, but floating panels, utility windows, and app-with-no-windows states break the equivalence. The list is a rendering fact; focus is an input-routing fact.
- **Layer semantics** separate real windows (layer 0) from menubar, Dock, notification chrome — the flicker sources.
- **Spaces:** the on-screen list covers the *current* Space only; windows on other Spaces exist in the all-windows list but are off-screen. Fullscreen apps live in their own Spaces; Stage Manager adds further window-state ambiguity. A frontmost app can have *no* on-screen window (all minimized) — a legitimate edge state.

**Accessibility level:** the AX API (`AXUIElement`, system-wide element → `kAXFocusedApplication` → `kAXFocusedWindow` → `kAXTitle`) plus **AXObserver** subscriptions (`FocusedWindowChanged`, `TitleChanged`, `ApplicationActivated`, `MainWindowChanged`) give an event-driven, semantically rich stream: not just titles but **`kAXDocument`** — the represented file URL of a document window — which is file-centric attribution *without* title parsing. This is macOS's quiet superpower: document identity as a first-class attribute.

**ScreenCaptureKit** (modern era) enumerates shareable apps/windows (`SCShareableContent`, titles included under Screen Recording) and provides streams; it is the sanctioned successor to the aging `CGWindowListCreateImage`/`CGDisplayStream` capture path.

## 4.4 URLs and deep context on macOS

Three coexisting routes:
1. **AppleEvents/AppleScript** — Safari and Chrome expose scripting dictionaries (`URL of active tab of front window`); per-target Automation consent; elegant, but apps without dictionaries expose nothing, and MAS sandboxing kills it.
2. **Accessibility tree** — Chromium and Safari expose the web area's URL (`AXURL`) and tab structures to AX clients; one Accessibility grant covers all AX-cooperative apps, but reading trees is comparatively heavy and depends on each app's a11y implementation.
3. **Browser extension + native messaging/localhost bridge** — the cross-platform route, identical on all three OSes, and the only one that survives inside the browser's own permission model (profiles, incognito, containers).

Menu-bar-only apps (`activationPolicy .accessory`), Catalyst apps, and iOS apps running on Apple Silicon all bend the "frontmost app" semantics in small ways — the identity layer must understand activation policy, not just PID.

## 4.5 Presence: idle, lock, sleep

- **Idle:** `CGEventSourceSecondsSinceLastEventType` (HID system state, any-input type) — permission-free aggregate; IOKit's `HIDIdleTime` (nanoseconds) is the kernel-level equivalent. Event *content* (taps via `CGEventTap`, or `NSEvent` global monitors for keys) requires Input Monitoring/Accessibility — but presence detection never needs content, a distinction good trackers make explicitly.
- **Lock/unlock:** distributed notifications `com.apple.screenIsLocked` / `screenIsUnlocked`; screensaver start/stop; the lock screen belongs to `loginwindow`, not the user's apps.
- **Fast user switching:** `NSWorkspace.sessionDidResignActive` / `sessionDidBecomeActive` — the agent's session can be *backgrounded while another user is foreground*; naive trackers keep logging the wrong person's foreground.
- **Sleep/wake:** `NSWorkspace.willSleep/didWake`, IOKit power notifications, display sleep (`screensDidSleep`) distinct from system sleep. Clamshell mode (lid closed, external display active) is *not* sleep — display-count reasoning beats lid-state reasoning.
- **Throttling:** App Nap and timer coalescing degrade background pollers; `NSProcessInfo` activity declarations are the sanctioned counter-pressure. Low Power Mode and thermal state further stretch poll intervals — the sampling period on macOS is not a constant, it's a negotiation with the power manager.

## 4.6 Apple's own usage journal

macOS already tracks everything a tracker would: **`knowledgeC.db`** (CoreDuet/Knowledge) records `/app/inFocus` intervals, app usage, lock/unlock streams — the substrate of Screen Time. It is FDA-protected, privately schematized, and unstable across releases; there is **no public macOS Screen Time API** (FamilyControls/DeviceActivity/ManagedSettings are iOS-side). Conceptually this matters twice: it proves OS vendors consider usage journaling a native concern, and it defines a tempting-but-fragile shortcut that serious products avoid building on.

## 4.7 macOS failure-mode catalog

Focus theft by system agents (permission dialogs, Spotlight, Notification Center, software-update prompts) producing sub-second phantom sessions; frontmost-app/focused-window divergence during activation transitions; TCC grants silently invalidated by signature changes or revoked in System Settings (the tracker keeps running, now blind — capability *degradation without crash* is the signature macOS failure); monthly capture re-consent lapsed; other-Space windows invisible; title-less custom UIs; AX trees absent in non-cooperative apps (some Electron configurations, games).

## 4.8 Case studies

**Timing** — the maximalist: NSWorkspace + AX (titles, documents, URLs) + scripting + calendar, hierarchical rule engine, evidence→drag-to-entry workflow, local-first. **Qbserve** — AX-based, fully local, one-time purchase, automatic rules. **Memtime** — window-title timeline as pure "memory aid," explicitly no screenshots, offline-only, export into PM/billing tools. **Rize** — sensing + AI categorization + focus metrics, optional screenshots. **Klokki** — rule-triggered *automatic start/stop of manual-style timers* (a hybrid state machine: rules drive the timer, not just the labels). **ActivityWatch** — open reference implementation: app/window watcher + AFK watcher, heartbeat buckets.

---

# Part 5 / Session II — Windows

## 5.1 Architectural context

Windows offers **the richest raw sensing surface with the weakest permission model** — the inverse of macOS. Any ordinary desktop process can read the foreground window, its title, and last-input time with *no consent prompt whatsoever*. The constraints are structural instead: **sessions, desktops, and integrity levels**.

- **Sessions:** each logged-on user (and each RDP connection) is a session; **Session 0 isolation** means services see no interactive windows at all. A tracking service must spawn/communicate with a per-session agent; multi-session machines (RDS hosts) have *several simultaneous foreground truths*.
- **Window stations and desktops:** within a session, `WinSta0` hosts the Default desktop, the **secure desktop** (UAC prompts, Winlogon), and the screensaver desktop. A tracker on Default is *blind* whenever another desktop is active — UAC prompts and lock screen are literally in another world.
- **Integrity levels / UIPI:** a medium-integrity tracker cannot open elevated processes or receive their window events. Titles remain readable (the kernel caches window text — `GetWindowText` reads the cache, it does not message the target), but process paths of elevated apps are unavailable without elevation. **Elevation asymmetry is Windows' signature sensing gap.**

## 5.2 Focus and window sensing mechanisms

**Polling core:** `GetForegroundWindow` → `GetWindowThreadProcessId` → PID → `OpenProcess` (limited-information) → `QueryFullProcessImageName` for the executable path; `GetWindowText` for the title; version resources (FileDescription/ProductName) and Authenticode signer for friendly, stable identity. `GetGUIThreadInfo` reveals the focused control within the thread; `GetAncestor(GA_ROOT)` normalizes owned/pop-up windows to their root.

**Event core:** `SetWinEventHook` with `WINEVENT_OUTOFCONTEXT` — `EVENT_SYSTEM_FOREGROUND` (exact switch timestamps), `EVENT_OBJECT_NAMECHANGE` (title changes — how document switches *within* one app are caught), `EVENT_SYSTEM_MINIMIZESTART/END`, `EVENT_SYSTEM_MOVESIZESTART`, `EVENT_SYSTEM_DESKTOPSWITCH` (virtual desktops), `EVENT_OBJECT_FOCUS`. Out-of-context hooks are safe and AV-friendly; in-context hooks (DLL injection) are the surveillance-grade variant that EDR flags. Hooks are *best-effort*: they die, coalesce, miss elevated processes, and go silent across desktop switches — hence the universal hybrid pattern of hooks + slow verification poll.

**Identity traps unique to Windows:**
- **`ApplicationFrameHost.exe`** fronts UWP/Store apps: the foreground HWND belongs to the host; the real app is a `Windows.UI.Core.CoreWindow` child owned by a different process. Foreground→PID naively yields "ApplicationFrameHost" for every Store app.
- **Shell hosts** (`SearchHost`, `TextInputHost`, `ShellExperienceHost`) foreground transient system UI.
- **PWAs and Electron** appear as Chrome-framework windows; AppUserModelID and window-class disambiguation separate them.
- **PID reuse:** PIDs recycle quickly; process identity anchored on PID alone drifts — start-time is the standard disambiguator.
- **Custom-rendered UIs** (games, some terminals) never call `SetWindowText` meaningfully: title sensing depends on app *cooperation*, not permission.

## 5.3 URLs and deep context on Windows

Three routes, mirroring macOS but with different machinery:

1. **UI Automation (UIA):** the COM-based accessibility framework reads the browser's address bar via `ValuePattern` (Chrome/Edge expose the omnibox as an edit element; Firefox likewise). Two deep caveats: control *names are localized* (name-based selectors break across display languages), and attaching a UIA client **switches Chromium into full accessibility mode**, imposing real overhead on the browser — a textbook observer effect. UIA also inherits integrity-level blindness.
2. **Browser extension + native messaging** (registry-registered host manifest, stdio JSON framing) or localhost WebSocket — the ActivityWatch/Clockify pattern; the only route with clean per-profile/incognito semantics.
3. **History-file forensics:** Chrome `History` / Firefox `places.sqlite` are locked, WAL-mode SQLite files; reading them is copy-then-parse, lagging and lock-prone. A fallback, not a foundation. (Legacy DDE/BHO/COM routes exist historically; the DevTools debugging protocol is another conceptual channel, requiring a debug-enabled browser.)

## 5.4 Presence: idle, lock, power, session topology

- **Idle:** `GetLastInputInfo` (tick-based, session-scoped; tick wraparound at ~49.7 days is a classic latent bug). **Raw Input** (`WM_INPUT` with input-sink registration) delivers input *presence* even when unfocused, without content semantics; low-level hooks (`WH_KEYBOARD_LL`/`WH_MOUSE_LL`) are the content-capable variant — globally visible, message-loop-bound, and *removed by the OS if the handler is slow* (a reliability trap), plus the exact API pattern AV heuristics associate with keyloggers.
- **Session events:** `WTSRegisterSessionNotification` → `WM_WTSSESSION_CHANGE`: lock/unlock, logon/logoff, **remote connect/disconnect, console connect/disconnect** — the full session-topology stream. This is richer than macOS's equivalents and essential for the RDP ambiguity: when an RDP session is active, the console is locked; "who is at the machine" and "who is active" diverge.
- **Power:** `WM_POWERBROADCAST` (suspend/resume) plus `RegisterPowerSettingNotification` for **display state** (`GUID_CONSOLE_DISPLAY_STATE`, monitor power, session display status) — distinguishing *monitor off* from *user idle* from *system asleep*. **Modern Standby (S0ix)** blurs "asleep": the machine stays network-connected while the Desktop Activity Moderator throttles desktop apps — timelines show throttled gaps, not clean holes.
- **Secure desktop:** during UAC/lock, the tracker's desktop is inactive; foreground queries return stale or null facts. Well-behaved timelines mark these as explicit system segments.

## 5.5 Screenshots and Windows' own journals

Capture routes: GDI `BitBlt` (simple; black for layered/hardware-protected/DRM content), **DXGI Desktop Duplication** (per-output frames with dirty rects; blocked on secure desktop), **Windows.Graphics.Capture** (per-window/per-monitor WinRT capture; the yellow-border consent indicator concept), `PrintWindow` (per-window, cooperation-dependent). DRM paths deliberately black out — a sensing limit by design.

Windows-native usage substrates, conceptually instructive:
- **SRUM** (`SRUDB.dat`, an ESE database): per-app CPU/network/energy accounting — resource journaling, not attention, but a forensic-grade precedent.
- **Activity History/Timeline** (Win10 1803, later removed): an OS-level activity journal that failed on privacy reception — a cautionary landmark.
- **Recall** (Copilot+ era): periodic screenshots + OCR + on-device semantic index, opt-in, Hello-gated, encrypted, with app/site filters and DRM exclusion. Whatever its controversy, it normalizes "the OS keeps a searchable memory of your activity" and redefines the privacy baseline the whole category argues against.
- **Viva Insights** (M365): the *server-side* alternative — meeting/email/focus time inferred from the Microsoft Graph, no endpoint agent at all. Proof that "automatic time tracking" need not touch the desktop.
- **Focus sessions** (Clock app): OS-bundled Pomodoro with presence integration — manual discipline as a native feature.

## 5.6 Distribution, persistence, and the AV problem

No TCC means no onboarding wall — but also no *trust signal*. A tracker combining global hooks + screenshots + autostart matches the heuristic signature of spyware; Defender/SmartScreen reputation, EDR tamper policies, and enterprise allowlisting are the real gatekeepers. Persistence surfaces: Run keys, Startup folder, Task Scheduler logon triggers, services (with the Session-0 constraint). Timer resolution became per-process (Win10 2004+), and EcoQoS/power throttling stretches background poll periods — the same "sampling period is negotiated" reality as macOS, different machinery.

## 5.7 Windows failure-mode catalog

Elevated-app blindness (medium-IL tracker); AFH host-process misattribution; hook death/silence; secure-desktop gaps; RDP console/remote divergence; multi-session RDS ambiguity; localized UIA names; Chromium a11y-mode overhead; PID reuse; DRM blackouts; virtual-desktop switch events missed; AV quarantine of the sensing component itself; Modern Standby throttled gaps; title-less custom UIs.

## 5.8 Case studies

**ManicTime** — the Windows archetype: application/document/URL timelines, local database, optional screenshots, tag-based evidence→entry review. **RescueTime** — second-scale local window logging, cloud categorization, pulse scoring, FocusTime blocking. **Hubstaff/Time Doctor/ActivTrak/Teramind** — the surveillance tier: screenshots, activity% (input events per interval), app/URL categories, attendance — same sensors, different consent and retention posture. **ActivityWatch** — win32 watcher + AFK watcher, the open reference. **Clockify/Toggl desktop** — manual cores with auto-tracker/idle/reminder satellites.

---

# Part 6 / Session III — Linux

## 6.1 Architectural context: fragmentation is the architecture

Linux has no single sensing API because it has no single display architecture. The defining split:

- **X11:** the server holds *global, queryable state*; any client can read any window's properties and (via extensions) snoop input. **No permission model at all** — the openness that makes X11 tracking trivial is the same openness that made X11 a security liability.
- **Wayland:** clients are isolated; there is **no global window list, no cross-client input visibility, no window geometry of others**. The compositor is authoritative and decides — per-compositor, via protocols — what to expose. "Does it work on Wayland" is not one question but one per compositor (Mutter/GNOME, KWin/KDE, wlroots family: Sway/Hyprland/river, plus XFCE's X11 persistence).

Above the display layer sit further multipliers: desktop environments (GNOME, KDE, XFCE, tiling WMs), packaging/sandboxing (Flatpak, Snap, AppImage, native deb/rpm/AUR, Nix), init/session management (systemd user units, logind seats/sessions), and hybrid **XWayland** (X11 apps under Wayland — a partial-visibility trap, §6.6). A Linux tracker is not one implementation; it is a **capability-negotiation matrix**.

## 6.2 X11 sensing: the EWMH model

The Extended Window Manager Hints expose everything as root-window and per-window properties:

- **`_NET_ACTIVE_WINDOW`** (root): the focused window — the X11 foreground fact. `PropertyNotify` on the root (via `XSelectInput`) makes app-switching **event-driven**.
- **`_NET_CLIENT_LIST` / `_NET_CLIENT_LIST_STACKING`**: all managed windows, in stacking order.
- **`_NET_WM_NAME`** (UTF-8; fallback `WM_NAME`): title, with `PropertyNotify` on change.
- **`WM_CLASS`**: instance/class pair — the app-identity key, matched to `.desktop` files via `StartupWMClass`.
- **`_NET_WM_PID`**: the client's self-reported PID — the bridge to `/proc`. **Untrusted and sometimes wrong**: it's client-declared, may be absent, and under Flatpak/Snap it may reference the *sandbox* PID namespace, so host `/proc` lookup resolves to nothing or to the wrong process.
- **`_NET_WM_DESKTOP` / `_NET_CURRENT_DESKTOP`**: virtual desktops (KTimeTracker historically auto-assigned time per desktop — an early semi-automatic model).
- **`_NET_WM_STATE`**: fullscreen/minimized/hidden; `_NET_WM_USER_TIME`: last-interaction timestamp per window (the focus-stealing-prevention hint — a per-window activity signal).
- **`XGetInputFocus`**: the raw focus (can be `PointerRoot`/`None` — legitimate non-window focus states).

**Idle:** the **MIT-SCREEN-SAVER** extension (`XScreenSaverQueryInfo`) reports milliseconds since last user input — the X11 idle clock (the `xprintidle` concept). **Input events:** the **XRecord** extension replays the input stream to any client without grabs — presence *and* content, permission-free; the mechanism behind both activity monitors and X11 keyloggers, and precisely what Wayland abolished.

**Race reality:** windows are destroyed mid-query (`BadWindow`), properties change between enumeration and read; Xlib error handling and tolerance for transient inconsistency are intrinsic to X11 sensing, not optional hardening.

## 6.3 Wayland sensing: per-compositor capability negotiation

There is no `_NET_ACTIVE_WINDOW` equivalent in core Wayland. The exposure mechanisms:

| Compositor | Window/focus exposure | Nature |
|---|---|---|
| **wlroots** (Sway, Hyprland, river, Wayfire) | **`wlr-foreign-toplevel-management`** protocol: toplevel list, titles, `app_id`, activated state, output enter/leave | Semi-standard; the de facto open door; Hyprland adds own protocols (e.g., toplevel export for capture) |
| **KWin / KDE Plasma** | **`plasma-window-management`** private protocol (window list, active state, app IDs — what the taskbar binds); KWin scripting; KActivities resource journal | Private but bindable; KDE-specific |
| **Mutter / GNOME** | **Nothing external.** Sensing lives *inside* the compositor as a **Shell extension** (JavaScript: `Meta.Window`, focus notifications, `Shell.WindowTracker` → `.desktop` app mapping), typically exporting facts over D-Bus | Extension-as-sensor; version-coupled to GNOME releases |
| **Emerging standard** | `ext-foreign-toplevel-list-v1` (+ image-capture-source) staging protocols | Slow convergence; list-first, activation semantics still evolving |

**Idle on Wayland:** `ext-idle-notify-v1` (staging; wlroots and KWin support, Mutter arriving later), GNOME's **`org.gnome.Mutter.IdleMonitor`** D-Bus (idle time, idle/active watches), KDE's `org.freedesktop.ScreenSaver.GetSessionIdleTime`, and logind's **`IdleHint`/`IdleSinceHint`** (which depend on the DE *reporting* idleness — not universal). **Input content is unobservable**: raw evdev reading is privileged (logind mediates device fds to the compositor via seat ACLs; `/dev/input` is not user-readable) — Wayland structurally eliminates the XRecord class of snooping. Presence remains observable through the sanctioned idle interfaces; content does not. This is the cleanest example in the whole domain of **privacy enforced by architecture rather than policy**.

**Screenshots:** `xdg-desktop-portal` ScreenCast/Screenshot over PipeWire (consent dialog, restore tokens for persistence), `wlr-screencopy`/`ext-image-copy-capture` on wlroots, GNOME/KDE private D-Bus capture. The portal is Linux's nascent TCC-equivalent — a permission layer emerging *around* the compositor rather than inside the kernel.

## 6.4 The process layer: the one universal surface

`/proc` works identically under X11, Wayland, and headless: `exe` symlink (true binary path — beats client-declared `WM_CLASS`), `cmdline`, `comm`, `stat` (start time — the PID-reuse anchor), `cwd` (terminal context), `cgroup`.

**Cgroups are the modern identity bridge:** GNOME launches apps into transient systemd scopes (`app-gnome-org.gnome.Terminal-…scope`); Flatpak/Snap encode app IDs in cgroup paths. A process→cgroup→desktop-app mapping yields reliable identity *even where window APIs are closed* — the sandbox that hides windows also *labels processes*.

**Process-exec events:** netlink proc connector (privileged), eBPF `sched_process_exec` tracepoints, auditd — the Linux equivalents of macOS launch notifications / Windows ETW process providers, but privilege-gated. For attention tracking they're unnecessary; for machine-time accounting they're the substrate.

**Identity fragmentation specifics:** Nix store hash-prefixed paths defeat naive path matching; AppImage binaries run from transient mount points; Flatpak reports sandbox PIDs; `.desktop`/`StartupWMClass` matching is heuristic and locale-adjacent; `WM_CLASS`/`app_id` are client-declared and spoofable.

## 6.5 Deep context: URLs, terminals, accessibility

- **URLs:** extension + native messaging (per-browser manifest directories) or localhost bridge — same as everywhere; under Wayland it is effectively the *only* clean route.
- **AT-SPI2:** the D-Bus accessibility bus (GTK/Qt trees; Firefox/Chromium expose content when accessibility is enabled). Crucially, AT-SPI is *D-Bus, not compositor* — so it **works under Wayland**, making it the sanctioned deep-context channel where window APIs are closed. Same costs as UIA/AX: opt-in trees, performance overhead, Chromium a11y-mode activation.
- **Terminal/CLI attribution** (a Linux-native strength): shell hooks (`PROMPT_COMMAND`, zsh `preexec`/`precmd`, fish events), foreground process-group of the controlling TTY (`tcgetpgrp`), `/proc/<pid>/cwd`, git repo detection, `SSH_CONNECTION` — the WakaTime/arbtt lineage. SSH sessions invert the problem: the *local* window is a terminal while the *real* work happens on a remote host no local sensor can see; remote-side instrumentation or shell heartbeats are the only honest answers.

## 6.6 Session, power, and the hybrid traps

- **logind** is the session authority: `org.freedesktop.login1.Session` Lock/Unlock signals, `PrepareForSleep(true/false)` (the suspend/resume boundary), seats (multi-seat machines have *parallel independent users*), sessions (TTY/VTF switching between graphical sessions).
- **XWayland blind spot:** an X11-API tracker under Wayland sees *only X11 clients* — XWayland's internal WM maintains `_NET_ACTIVE_WINDOW`/`_NET_CLIENT_LIST` for X clients, while native Wayland windows are invisible. Worse, XScreenSaver idle under XWayland reflects X-side input only, so a user typing in a native Wayland app can appear idle to an X11 idle query. **Hybrid sessions produce confidently wrong data** — the most dangerous failure class.
- **WSL/WSLg:** Linux GUI apps surface on the Windows host as RDP/RAIL windows owned by the remote-desktop client — the Windows tracker sees "Remote Desktop" with Linux app titles; the Linux side has no compositor of its own to query. Cross-OS attribution is a genuine unsolved seam.
- **Persistence/UX fragmentation:** systemd user units + XDG autostart; tray icons split between StatusNotifierItem/AppIndicator and legacy XEmbed; **global hotkeys have no portable API** (X11 `XGrabKey` vs. the emerging GlobalShortcuts portal); immutable distros (Silverblue/SteamOS) constrain system-level installation; Flatpak/Snap sandboxes *invert visibility* — a tracker inside the sandbox cannot see the host at all, which is why the category ships native packages.

## 6.7 Historical precedents worth knowing

**Zeitgeist** (GNOME, ~2009–2015): an OS-level activity journal — file opens, web visits, edits — with full-text search and an event ontology; faded, but conceptually the ancestor of evidence timelines. **KActivities** (KDE): activity contexts with resource-usage scoring, still alive. **arbtt**: X11 sampling + XScreenSaver idle + a Haskell rule DSL — the purest open expression of the sample→sessionize→rule pipeline. **Hamster** (manual GNOME facts), **KTimeTracker** (KDE, desktop-aware semi-auto), **Timewarrior/Watson** (CLI interval stores with tags and interval algebra), **ActivityWatch** (the cross-platform open reference: per-watcher buckets, heartbeat merging, AFK watcher, wlroots and GNOME-extension watchers as the Wayland answer).

## 6.8 Linux failure-mode catalog

Wayland capability absence (GNOME without extension = total blindness); XWayland partial visibility + false idle; client-declared identity lies; sandbox PID-namespace mismatches; GNOME extension breakage on shell upgrades (version-coupling); portal consent lapses; multi-seat/multi-session ambiguity; Nix/AppImage path instability; SSH remote-work invisibility; tray/hotkey/autostart fragmentation; privileged-only exec monitoring; locale-dependent `.desktop` matching.

---

# Part 7 — Cross-Platform Synthesis

## 7.1 Capability matrix

| Capability | macOS | Windows | Linux/X11 | Linux/Wayland |
|---|---|---|---|---|
| Foreground app identity | Free (NSWorkspace) | Free (GetForegroundWindow) | Free (`_NET_ACTIVE_WINDOW`) | Per-compositor protocol / extension / none |
| Window title | Screen Recording **or** Accessibility | Free (kernel-cached text) | Free (`_NET_WM_NAME`) | Same gate as focus |
| Document file URL | Accessibility (`kAXDocument`) — best-in-class | Title parsing / UIA | Title parsing / AT-SPI | AT-SPI (D-Bus) |
| Browser URL | Scripting + AX + extension | UIA + extension | AT-SPI + extension | Extension (dominant) |
| Aggregate idle | Free (CGEventSource/IOKit) | Free (GetLastInputInfo) | Free (XScreenSaver) | Idle-notify / D-Bus / logind (varies) |
| Input event stream | Input Monitoring gate | Free (hooks/Raw Input) | Free (XRecord) | **Architecturally closed** |
| Lock/unlock events | Distributed notifications | WTS session events | logind + DE | logind + DE |
| Sleep/wake events | NSWorkspace/IOKit | WM_POWERBROADCAST | logind PrepareForSleep | Same |
| Screenshots | Screen Recording (+recurring consent) | Free (GDI/DXGI/WGC) | Free | Portal consent / protocols |
| Permission philosophy | **Explicit TCC wall** | **Implicit integrity boundaries** | **Open by design** | **Compositor policy + portals** |
| Event-driven focus | Yes (NSWorkspace/AX) | Yes (WinEventHook) | Yes (PropertyNotify) | Protocol-dependent |
| Signature failure | Silent permission loss | Elevation blindness, hook death | Race errors | Capability absence / hybrid wrongness |

## 7.2 The unifying conceptual model

Across all three platforms, the domain reduces to:

**Three clocks** — wall (labeling), monotonic (duration), input-idle (absence).
**Three identities** — process (stable substrate), window (attention unit), document/URL (task unit).
**Three states** — foreground (where attention routes), input-active (whether a human is there), session-valid (unlocked, awake, correct user).

Every platform adapter is a different mechanism for filling the same canonical event: `{t, app_id, window_title, doc?, url?, idle_s, session_state}`. The platforms differ not in *what* is knowable but in **who is allowed to know it and how it is delivered** — macOS gates by consent, Windows by integrity/session topology, Linux by display-server architecture. A cross-platform system is therefore best understood as a **capability-negotiating sensor federation** over one platform-independent sessionization/attribution core, with explicit degradation tiers (app-level → title-level → document/URL-level → capture-level) rather than a lowest-common-denominator feature set.

---

# Part 8 — Measurement Validity, Failure Modes, Adversarial Dynamics

## 8.1 Error taxonomy

- **Boundary error:** polling quantizes transitions (≤ T per switch); heartbeat models quantize tails.
- **Coverage error:** sub-T visits missed; event-only systems miss spans during hook death/sleep; Wayland/XWayland hybrids miss entire apps.
- **Attribution error:** right window, wrong project (title ambiguity, multi-client docs, generic browser titles).
- **Presence error:** the input-absent attention problem — reading, watching, thinking, presenting produce no input; idle gates misclassify them as AFK. Mitigations are inferential (media-playback state, scroll/content-change events, calendar meeting overlap, mic-in-use), never perfect.
- **Session error:** wrong user (fast-user-switch, multi-seat, shared kiosk), wrong machine (RDP/VM double-count), wrong reality (locked console with active remote session).
- **Clock error:** NTP steps, DST, manual changes, sleep gaps, tick wraparound.
- **Observer effect:** the tracker itself consumes CPU (polling, AX/UIA tree reads — Chromium a11y mode is the extreme), wakes the machine from idle states, and skews the battery/CPU metrics it may also report.

## 8.2 Adversarial and gaming dynamics

Where measurement meets judgment, measurement is gamed: **mouse jigglers** (hardware and software), synthetic input events (which reset OS idle clocks — presence is spoofable at the same API layer that measures it), focus-farming (keeping a "productive" window foreground), anti-idle utilities (PowerToys Awake-class tools with legitimate uses). The surveillance tier escalates against this (screenshot randomness, input-rate scoring), producing an arms race that self-tracking products deliberately opt out of. The conceptual lesson: **presence signals are cheap to fake; the only robust defense is making the data serve the user, so falsifying it is pointless.**

## 8.3 Metric semantics and Goodhart's law

Derived metrics — utilization, focus-block length, switch frequency/fragmentation index, category mix, weighted productivity pulses, billable realization, estimate variance — are *definitions*, not truths. Once scored, they become targets (Goodhart): rewarded "active time" rewards jiggling; rewarded "focus blocks" punishes legitimate collaboration; interruption counts punish responsiveness. The research context (Mark's interruption costs, Leroy's attention residue, Csikszentmihalyi's flow, Bernstein's *transparency paradox* — observation without privacy zones can *reduce* performance) argues for metrics as mirrors for the individual, not rankings for the manager. Timeline visualizations (multi-zoom LOD, heatmaps, app-transition Sankey graphs) are the honest presentation form: they show structure without collapsing it into a single judgment number.

---

# Part 9 — Privacy, Ethics, Legal, and Platform Policy

## 9.1 The ethical fork

Identical sensors serve **quantified-self** (data for the tracked person, local-first, pause/incognito, user-owned rules) and **bossware** (data for the employer, screenshots, activity scores, covert collection). The fork is not technical; it is a set of commitments: who sees raw titles, whether screenshots exist at all, whether keystroke *content* is ever touched (it is never necessary for time tracking — its presence marks a different product category), retention limits, off-clock behavior, and whether the tracked person can audit and delete.

## 9.2 Legal landscape (conceptual overview, not advice)

- **EU/EEA:** GDPR purpose limitation and data minimization; employment-context processing under Art. 88 and national law; WP29/EDPB guidance (Opinion 2/2017) treating continuous monitoring as presumptively disproportionate; DPIAs for monitoring systems; **German works-council co-determination** (§87 BetrVG) over monitoring technology; French and Australian **right-to-disconnect** regimes reframing off-hours capture.
- **US:** ECPA consent/business-purpose exceptions frame interception limits; state **electronic-monitoring notice laws** (Connecticut, New York, Delaware) require written notice; CCPA/CPRA covers employee data since 2023; biometric statutes (BIPA) attach if screenshots are analyzed for identity; FLSA rounding-neutrality doctrine governs the billing side.
- **Platform policy:** Apple's TCC + App Review consent rules + MAS sandbox (structurally excluding automatic trackers from the Store); Microsoft's Store privacy policies and Defender/EDR reputation as de facto gatekeepers; Flathub/portal permission manifests as Linux's emerging consent surface.

## 9.3 Privacy-preserving architecture patterns

Local-first evidence with cloud-only aggregates; **privacy-tiered sync** (titles never leave device); allow/deny-list sensing with incognito/pause as first-class states; redaction at capture (not at display); per-app screenshot exclusion; on-device classification (the local-model trend makes LLM-grade attribution possible without exfiltration); provenance and confidence fields so inferred data is never laundered into asserted data; user-visible sensing indicators. The macOS monthly re-consent and Wayland portal dialogs signal the industry direction: **persistent ambient sensing is becoming a continuously renewed permission, not a one-time grant.**

---

# Part 10 — Product Landscape as Case Studies

| Product | Platform(s) | Primitive | Sensing depth | Model lesson |
|---|---|---|---|---|
| Toggl Track / Clockify | All + mobile | Interval | Optional auto-tracker, idle, reminders | Manual core, evidence as *suggestions*; local-until-pushed privacy |
| Harvest / Everhour | Web + extensions | Interval | None / embedded timers | Context injection at start time; zero endpoint sensing |
| WakaTime | Editors everywhere | Heartbeat | File/language/project/branch | Duration-as-definition; instrument-the-tool, not-the-OS |
| ActivityWatch | All three | Heartbeat buckets | App+title+AFK (+web/editor) | The open reference pipeline; per-watcher capability adapters |
| arbtt / Timewarrior / Hamster | Linux | Samples / intervals | X11 sampling / manual | Rules-as-DSL; interval algebra in a CLI |
| Timing / Qbserve | macOS | Evidence→entries | NSWorkspace+AX+scripting, documents, URLs | Permission-tiered depth; local rules; drag-to-declare |
| Memtime | macOS/Windows | Evidence timeline | Titles only, no screenshots, offline | Recognition-over-recall as the entire product thesis |
| ManicTime | Windows-origin | Evidence timelines | Apps/documents/URLs, optional capture | Parallel timelines (app/doc/tag) as review surfaces |
| RescueTime / Rize | Desktop | Events→scores | Titles (+AI, optional capture) | Categorization and focus metrics as the value layer |
| Hubstaff / Time Doctor / ActivTrak / Teramind | Desktop | Events + capture | Screenshots, activity%, content-adjacent | Same sensors, surveillance posture; the ethical counter-image |
| Timeular | Hardware + all | Physical state switch | BLE orientation | Tangible state machines; friction removed via proprioception |
| Apple Screen Time / Digital Wellbeing / Recall / Viva Insights | OS/vendor | Native journals | InFocus streams / UsageStats / snapshots / Graph | Vendors normalize ambient journaling; server-side inference needs no agent |

---

# Part 11 — Glossary

**AFK** — away-from-keyboard; input-idle beyond threshold. **Allen's interval algebra** — the 13 relations between intervals; the formal vocabulary of overlap/merge/split. **App Nap / EcoQoS / DAM** — per-OS background throttling that stretches sampling periods. **AX / UIA / AT-SPI** — the three accessibility frameworks; the deep-context channel on each OS. **Bucket** — per-watcher event store (ActivityWatch). **EWMH** — X11 window-manager property conventions. **Evidence timeline** — unjudged automatic record; contrast *declaration layer*. **Heartbeat** — point observation; duration inferred by timeout/coalescing. **Hysteresis/debounce** — flicker suppression in sessionization. **Idle clock** — OS-maintained seconds-since-input. **Integrity level / UIPI** — Windows privilege boundary blinds sensors to elevated processes. **Pulsetime** — merge window for compatible heartbeats. **Sessionization** — samples→sessions via identity-match + gap tolerance. **TCC** — macOS consent subsystem. **Secure desktop / Session 0** — Windows worlds invisible to user-session sensors. **wlr-foreign-toplevel / ext-idle-notify / portals** — Wayland's capability-negotiation surface. **XWayland blind spot** — X11 APIs under Wayland seeing only X11 clients. **kAXDocument** — macOS file-identity attribute; document-centric attribution without parsing.

---

**Closing synthesis.** A time-tracking system is three machines stacked: a *sensing* machine (per-OS, permission-shaped, answering "what window, what title, is a human present, is the session valid"), a *interpretation* machine (sessionization, identity normalization, rules/classifiers, answering "what task was this"), and a *declaration* machine (intervals, rounding, approval, answering "what shall we say this time was for"). Manual tools build only the third; surveillance tools overbuild the first; the durable products connect all three while keeping the human as the final authority over meaning — because attention can be sensed, but intent can only be declared.