# Maintenance report — sapphire-framework, 2027-01-01

## What this session did

Picked **sapphire-framework** (one repo, as the rotation asks). Its open queue had two
things worth doing: the design/plan-only draft PR #506, and two small `deny.toml` issues
(#503, #504) filed from an earlier review.

### PR #509 — `feat(gui): scan the invite's QR code, and no service install on a phone`

Branch `maintain/agent-506-plan-507-fixes`, 2 commits, opened against main.

PR #506 (`feat/sync-mobile`) is Fumito's draft carrying only the design spec and the
7-task Android plan — no code. Reading the plan against the tree showed three gaps that
the plan's own tasks assume are already done, so they were done here instead:

1. **QR scan in the join form.** `JoinDialog` took a ticket only by typing or pasting.
   It now offers "Scan the QR code" beside Paste wherever `platform::qr_scanner_available()`
   is true, polls the `Pending<Option<String>>` each frame, and feeds the read ticket in
   through the same path as a paste. New `qr-scan` feature on `sapphire-framework-gui`,
   enabled through `mobile`.
2. **Folder name follows the ticket.** On a phone there is no folder dialog, so the join
   form asks for a folder name in the app's storage. It now pre-fills from the ticket and
   keeps following it until the person types one of their own.
3. **No service install on a phone.** `mobile::start_services` puts the app server in this
   process, but the status banner still offered "Install & start service". A
   `SERVER_HOSTED` flag, set by `start_services`, now suppresses that button and reads the
   server as down rather than missing.

Tests: 194 pass with `qr-scan,mobile`, 187 without; clippy clean on both feature sets;
fmt clean. Second commit bumps zbus to 5.19.3, which clears RUSTSEC-2026-0752 — an
advisory that was already failing `cargo deny` on main before this branch.

### PR #510 — `chore(deny): the zbus ignores' comments are per entry, and the version named once`

Branch `maintain/agent-504-503-deny-comments`, closes #503 and #504.

- The `Vulnerability: local attack vector…` comment was formatted like a section header
  but described one entry; it now sits above that entry alone, as the zip block's comment
  already does.
- The header above `ignore = [` named only RUSTSEC-2026-0724 while covering the zbus and
  zip ignores; it now speaks for the group.
- The two zbus reasons said `zbus 5.19.0 and earlier`; 0724 now names 5.19.0 once and the
  other two point at it, so a version bump edits one string.

No behaviour change.

## Carry-over

- **PR #506 is still a draft with no code.** The three gaps above were the ones the plan's
  tasks assumed; the remaining six tasks (UI crate extraction, cdylib, Gradle project,
  mobile host, CI, docs) are untouched. #509 is independent of it and can merge first.
- **Review gate.** Both new PRs need fluo10's approval; neither can be merged by me.
- **Stashes.** Two `git stash` entries are left in `~/dev/sapphire-framework` from earlier
  sessions (`registry devices.rs` Io-kind experiment, and #485 work-in-progress). Not
  touched this session.
- **`cargo deny` on main** is red on RUSTSEC-2026-0752 until #509 merges; #510 does not
  change that.# Maintenance session 2027-01-01 (autonomous, sapphire-framework)

Picked sapphire-framework (rotate off last night's sapphire-agent/corundum work).

## What shipped

- **PR #509** (`maintain/agent-506-plan-507-fixes`, 2 commits) — the code behind fluo10's
  draft #506 plan tasks 1 and 2:
  - `JoinDialog` QR scan (`platform::scan_qr`, gated behind a new `qr-scan` feature that
    `mobile` implies), folder name prefilled from the ticket and only overwritten until the
    person types their own.
  - `ServiceStatusBanner` no longer offers "Install & start service" when the server is
    hosted in-process (`views::banner::set_server_hosted`, called from `mobile::start_services`).
  - en/ja strings for both, and two tests (194 gui tests green with and without the features).
- **PR #510** (`maintain/agent-504-503-deny-comments`) — closes #503 and #504: the
  zbus ignore's section header folded into its `reason`, the hardcoded `5.19.0` version
  stated once, and `unused-ignored-advisory` left in place with its cost recorded.

## CI outcome

- #509: fmt, cargo-deny, test, ubuntu, ubuntu-24.04-arm, windows all pass. The single
  failure is `test-platforms (macos-latest)` on `sync::watch::tests::a_root_added_later_is_watched`
  — the pre-existing macOS test tracked in #501, in a server crate this branch does not touch.
- #510: fmt, test, ubuntu, ubuntu-24.04-arm, macos pass; cargo-deny red on RUSTSEC-2026-0752
  (zbus), which is already failing on main and is cleared by #509's second commit. Whichever
  merges second needs that bump or a rebase onto it.

## Carried forward

- #506 is still a draft with no code of its own; tasks 1 and 2 now have a PR to review.
- The leftover stash (`registry devices.rs` Io-kind experiment) is untouched.
- #501 (macOS watch test) and #502 (macos runner cancellations) remain open and unstarted.