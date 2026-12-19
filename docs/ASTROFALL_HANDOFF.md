# AstroFall implementation handoff

Updated: 2026-12-18

## Goal and constraints

AstroFall is a Windows desktop companion for the existing Freefall fork. The
user wants push-to-talk, an orange on-screen companion, and to use Copilot in
VS Code as the reasoning agent rather than Freefall's separate planner.

- Keep the agent/model call inside the supported VS Code Copilot extension
  APIs. Never extract, copy, or reuse private Copilot authentication tokens.
- Put the domain model, Windows UI, microphone, local audio handling, and
  Freefall integration in Rust wherever practical. A minimal VS Code extension
  may require TypeScript for the official VS Code API.
- Freefall remains responsible for screen capture, input execution, and its
  existing safety gate. AstroFall must not bypass those checks.
- Dry-run is the starting mode. Drive/live control needs visible user consent.
- Do not send raw microphone audio to a hosted model by default; prefer local
  speech recognition and disclose any text sent to Copilot.
- Do not imply that an extension call has the exact context or memory of the
  active Copilot conversation unless the supported API proves that.

## Repository and Git

- Workspace: `C:\Users\Diogo\Documents\AstroFall`
- This workspace is the fork `AstroWebPages/AstroFall`, which contains the
  Freefall v0.3.0 source tree (it is not an empty AstroFall repository).
- Local branch: `main`, tracking `origin/main`.
- `origin`: `https://github.com/AstroWebPages/AstroFall.git`
- Base commit inspected: `67d375713405aab12cea4bc5eadab121d822af71`.
- Work is developed directly on `main`; use Git history to check publication
  status for each increment.
- `reference/freefall/` is a local, ignored clone of the upstream v0.3.0 tag
  (`8fc22dd0255aebf05d1aa777dd2920ebdcdd472a`); the fork itself is the active
  source tree.

## Work completed

1. Added `clients/astrofall-core` to the existing Cargo workspace.
2. Added `CompanionState`, matching Freefall's eight presentation states,
   wire-label mapping, busy-state classification, and light-theme indicator
   colors from `app/Sources/FreefallClient/UI/Theme.swift`.
3. Added `CompanionPresentation`, which consumes typed
   `freefall_protocol::BrainEvent` values. Labels, commands, confirmations,
   session creation, and errors update presentation state; unrelated events
   leave it unchanged.
4. Added focused Rust tests and a crate README documenting the adapted
   behavior. The macOS implementation remains untouched.
5. Added `.gitignore` entries for Cargo output and the local reference clone.
6. Published the core and handoff as commit `64e9de7` on `origin/main`.
7. Started the native companion UI as a separate Windows binary. It is an
   intentionally read-only prototype: no screen/mic capture or input; Pause
   and Stop remain disabled until a consented session bridge exists. It uses
   only the Idle color and does not display task state.
8. Added `CompanionStatusServer` to the Windows stdio MCP lifespan. It publishes
   an authenticated, read-only loopback endpoint and a token file under
   `~/.freefall`; the Rust UI polls it to report whether the MCP process is
   available. The endpoint reveals no task text and accepts no action requests.
9. Updated the existing user-level Freefall MCP launch command to use this
   workspace's `.venv`; all existing arguments and environment settings were
   preserved. Restart the MCP server in VS Code for the new status endpoint to
   appear.

### Verification already run

- `cargo fmt --manifest-path clients/Cargo.toml -- --check` — passed.
- `cargo clippy --manifest-path clients/Cargo.toml -p astrofall-core --all-targets -- -D warnings` — passed.
- `cargo test --manifest-path clients/Cargo.toml --workspace --locked` — passed.
- The new crate currently has 6 unit tests; the workspace suite also exercises
  the existing Freefall Windows client, protocol, and safety code.
- The full workspace run passed after the protocol-event adapter change and
  before adding the companion binary; one pre-existing timing test is ignored
  by design.
- `cargo check --manifest-path clients/Cargo.toml -p freefall-windows --bin astrofall-companion --locked` — passed.
- `cargo build --manifest-path clients/Cargo.toml -p freefall-windows --bin astrofall-companion --locked` — passed and produced `clients/target/debug/astrofall-companion.exe`.
- `cargo clippy --manifest-path clients/Cargo.toml -p freefall-windows --bin astrofall-companion -- -D warnings` — passed.
- `cargo test --manifest-path clients/Cargo.toml -p freefall-windows --lib --locked` — 86 passed.
- `cargo test --manifest-path clients/Cargo.toml -p freefall-windows --bin astrofall-companion --locked` — the authenticated local-status probe test passed.
- `uv run --extra dev pytest -p no:cacheprovider tests/test_mcp_companion_status.py tests/test_server.py` — 31 passed.
- Launched the configured MCP over stdio, initialized it, authenticated to its status endpoint, and confirmed endpoint cleanup on shutdown — passed.
- The status bridge has not yet been visually checked. The UI still does not display task state or connect to capture/actions.
- Cargo reports an existing `unused workspace dependency freefall-gate`
  warning; this was not changed as unrelated.

## Existing implementation to build on

- The Windows executable is `clients/windows` (`freefall-windows`), using the
  shared Rust client in `clients/core`, typed wire contract in
  `clients/protocol`, and Windows capture/UI Automation/input backends.
- Windows already has full-screen and private-app capture, secure-field
  handling, dry-run/background/guide modes, Esc-twice stop, takeover hooks,
  owner proof, and a safety gate. Its E2E tests run on Windows CI.
- The Windows client is currently headless. It refuses Drive because there is
  no consent UI, and it has no microphone/voice input. Keep these limits until
  a consented GUI path is implemented.
- `freefall-protocol` already defines label, confirmation, error, audio/text,
  task, and session events. `freefall-client-core::Session::pump` currently
  discards binary voice input; do not assume voice is implemented.
- `src/freefall/mcp/__init__.py` exposes the MCP server over stdio. Its
  `Bridge.call` forwards to a running Freefall control endpoint when present,
  otherwise it creates a Python `Session` in the MCP process. The Rust GUI does
  not own either execution path. Its new status endpoint only indicates that
  the workspace MCP process is running. To show task activity, extend this
  read-only bridge without exposing task text; do not connect the GUI directly
  to a separate planner brain, which would violate the Copilot-agent
  requirement.
- The macOS app includes SwiftUI/AppKit/ScreenCaptureKit-specific UI and
  capture. Rust Anything 5.1.1 analyzed 56 Swift source files, 45 UI files,
  and 91 tests: it found no directly bridgeable Swift units and marked
  `FreefallCore` as caution. Reuse its behavior and tests selectively, not a
  bulk Swift-to-Rust translation. Preserve the MIT license and attribution.

## Next implementation steps

1. **Visually verify the Windows companion binary.** Check the native controls
   and accessibility names; decide on a safe overlay interaction model
   without enabling click-through or topmost behavior by default.
2. **Surface task status in the UI.** Extend the authenticated local status
   response with only the minimum presentation state, not prompts or task
   text. Keep it read-only; do not launch a separate planner or duplicate
   capture/input.
3. **Add voice locally first.** Implement push-to-talk and microphone
   permission/error states; select and test an on-device transcription option.
   Do not route the transcript to Freefall's planner when the intended
   recipient is Copilot.
4. **Prototype the VS Code bridge separately.** Use the documented VS Code
   Chat/Language Model/Tool APIs and prove whether a spoken request can enter
   a Copilot agent turn that can call the Freefall MCP tools. Be explicit if
   this is a dedicated AstroFall chat participant rather than the current
   conversation. Keep the TypeScript part as small as possible.
5. **Enable real actions only behind Freefall's consent and safety checks.**
   Add end-to-end tests for dry-run first; test only harmless actions with
   explicit user approval.

## Rust Anything guidance

The local CLI is `rust-anything 5.1.1`; its repository/skill guide is at
`C:\Users\Diogo\.copilot\skills\.rust-anything`. The current state mapping is
a small behavior adaptation because the analyzer found no exportable Swift
function to bridge. For later substantial ports, analyze a bounded Swift unit,
read its tests and platform dependencies, preserve behavior with Rust tests,
and record why any platform-specific part is reimplemented rather than copied.

## Useful commands

```powershell
cargo test --manifest-path clients/Cargo.toml -p astrofall-core
cargo clippy --manifest-path clients/Cargo.toml -p astrofall-core --all-targets -- -D warnings
cargo test --manifest-path clients/Cargo.toml --workspace --locked
cargo fmt --manifest-path clients/Cargo.toml -- --check
```

Official VS Code reference: https://code.visualstudio.com/api/extension-guides/ai/language-model
