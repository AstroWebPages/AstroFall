# AstroFall core

This crate holds platform-independent Rust behavior for the Windows companion.
It is a member of the existing `clients` Cargo workspace and deliberately has
no screen, microphone, input-injection, or model-provider dependencies.
`CompanionPresentation` consumes the existing typed Freefall protocol events,
so a future overlay can reflect the connected Windows client without inventing
a second session protocol.

The initial `CompanionState` mapping and colors follow Freefall v0.3.0's
`app/Sources/FreefallClient/UI/Theme.swift` and the `labelsMapToBuddyStates`
test in `app/Tests/FreefallClientTests/ClientTests.swift`. The original macOS
implementation remains unchanged.

Run its focused tests from the repository root:

```powershell
cargo test --manifest-path clients/Cargo.toml -p astrofall-core
```
