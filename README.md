# spacebodyflow

Test project. Purpose and stack to be defined.

## Hosts and sync

- Development: the studio host (uglycat-rog-z13, Linux), `~/GitRepos/spacebodyflow`.
- Testing: the work Mac (`ssh mac`), `~/GitRepos/spacebodyflow`.
- GitHub (private) `HsienYu/spacebodyflow` is the backup and source of truth.

From studio, publish a commit to both:

```sh
git push origin main && git push mac main
```

`mac` is `mac:GitRepos/spacebodyflow`. The Mac repo has `receive.denyCurrentBranch=updateInstead`, so a push updates its checked-out `main` and working tree directly. Git refuses the push if the Mac working tree has uncommitted changes; commit or move those on the Mac first, never force. Do not develop on the Mac copy: it is a test checkout.

## Setup

To be written once the stack is chosen.

## Testing

Workflow: hybrid verification (global rules Section 7). Pure logic gets automated tests under `tests/`; hardware behaviour gets a manual protocol in `tests/manual/<feature>.md`, written before implementation and executed with recorded evidence on the Mac.
