# Tryit for iOS and Android

Tryit opens directly on Today: 19 illustrated games, three free daily picks, no sign-in wall. A tap opens the board surface. An online daily uses the server-issued date, puzzle ID and public clues; a practice edition uses a separate seed and never spends a daily pick or earns a ranked result. A started daily can reopen from its cache; a finish saved offline waits for **Retry sync** and counts only after server acceptance. Daily guesses that need grading require a connection.

Archive offers a 30-day calendar and separately labelled offline practice. The current native ranked protocol only accepts the current product day, so the calendar does not present local seeds as original archive boards. Membership remains StoreKit/Play Billing only.

## Check the app

```sh
CARGO_BUILD_JOBS=2 cargo install sylphx-keel-cli --version '=0.1.7347' --locked
CARGO_BUILD_JOBS=2 cargo test --locked --manifest-path crates/puzzled-mobile/Cargo.toml
CARGO_BUILD_JOBS=2 cargo clippy --locked --manifest-path crates/puzzled-mobile/Cargo.toml --all-targets -- -D warnings
apps/mobile/pack ios --preflight
apps/mobile/pack android --preflight
```

The tests exercise the production board reducers and native paint/accessibility tree, not an installed store build. Use [iOS](ios/README.md) or [Android](android/README.md) for signing. The small `Tryit Han` font is a renamed OFL Noto Sans CJK HK subset for bundled Chinese copy; puzzle dictionaries and clues follow their original language.

## Before inviting testers

`TRYIT_AUTH_PUBLISHABLE_KEY` must be a Tryit **publishable** Auth key in repository variables. Release jobs refuse missing provider configuration; ordinary PRs do not depend on these variables. Native Apple uses the platform sheet. Android Google uses Credential Manager; Google on iOS and Apple on Android use the system browser with PKCE. Register `fun.tryit.app:/oauth2redirect` on the Tryit Auth client. Keep signing secrets and payment service credentials in Vault.

Use a disposable account on each signed device: finish a guest daily, relaunch, sign in and check the same streak; buy and restore a sandbox product; read both localized legal pages; open native subscription management; confirm deletion and verify that the revoked session and local player journal do not return on a cold launch. The [native API contract](../../docs/reference/native-api.md) lists the separate production bindings and verification steps. Release workflows do not submit the app for public store review.
