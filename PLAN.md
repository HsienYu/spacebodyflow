# Plan: spacebodyflow

Workflow: Hybrid verification (Section 7) -- user classified it as hardware / real-time (2026-11-16). Develop on studio, test on the Mac.

- [done] Create repo on studio, private GitHub remote, and the Mac test checkout with push-to-checkout sync.
- [todo] Define the goal, hardware and stack with the user.
- [todo] Write the first manual protocol in `tests/manual/` before implementing hardware-facing code.

## Handoff Log

### 2026-11-16 23:36 CET -- Claude Code (CTO seat)
- State: Empty scaffold (README, PLAN, tests/README, .gitignore) on studio, GitHub and the Mac.
- Decisions: GitHub private as source of truth plus direct push to the Mac checkout (`updateInstead`), because non-interactive `git fetch` on the Mac fails (keychain HTTPS credentials); the user chose this.
- Next steps: Ask the user for the goal, hardware and stack; then choose a test framework and write the first manual protocol.
