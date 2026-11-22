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

Development on the Mac: `engine/run-app-mac.sh` builds and starts the app; `sensing/run-mac.sh` prepares its Python environment, camera helper and pose model on first use (needs Xcode Command Line Tools, Homebrew `python@3.11`, Rust and a network connection).

### Another Mac (packaged copy)

On the build Mac, from a clean checkout: `scripts/package-mac.sh`. It writes `dist/spacebodyflow-mac-<commit>.zip` (about 150 MB): the release app, the camera helper, the pose model, `sensing/marks.json`, and a standalone Python 3.11 with every sensing package, so the target Mac (Apple Silicon, macOS 15.5 or newer: MediaPipe 0.10.32's library needs 15.5) needs no developer tools and no network. The script builds the camera helper for macOS 14 and refuses a package in which any binary needs a newer macOS than 15.5 (2026-11-22: a helper built with swiftc's default target needed the build Mac's macOS 27.2 and aborted on another Mac with SIGABRT). On the target: unzip, run `xattr -dr com.apple.quarantine <folder>` once (nothing is signed), double-click `spacebodyflow.command`, allow camera access for Terminal, then calibrate there (lens step and floor points; calibrations and lens models are not copied). `README.txt` in the package repeats these steps in English and zh_TW. Checked 2026-11-22: unpacked with only `/usr/bin:/bin` on the PATH, the cameras listed and the sensing suite passed with the bundled Python; the app and helper link system libraries only.

## Testing

Workflow: hybrid verification (global rules Section 7). Pure logic gets automated tests under `tests/`; hardware behaviour gets a manual protocol in `tests/manual/<feature>.md`, written before implementation and executed with recorded evidence on the Mac.
