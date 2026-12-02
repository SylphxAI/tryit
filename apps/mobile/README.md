# Tryit for iOS and Android

This Keel `0.1.7322` app (`fun.tryit.app`) can play all 19 games in offline practice. Practice boards come from `puzzled-core`; the local journal stores moves, guesses and results, never a practice solution. A daily board uses the server-issued date, puzzle ID and public clues. Daily guesses that need grading require a connection. A started daily can be reopened from its cache; a finish saved offline waits for **Retry sync** and earns no daily result until the server accepts it. Practice has its own streak. The service refuses stale ranked dates rather than converting practice into a ranked finish.

## Check the app

```sh
cargo install sylphx-keel-cli --version '=0.1.7322' --locked
cargo test --locked --manifest-path crates/puzzled-mobile/Cargo.toml
cargo clippy --locked --manifest-path crates/puzzled-mobile/Cargo.toml --all-targets -- -D warnings
apps/mobile/pack ios --preflight
apps/mobile/pack android --preflight
```

The tests exercise the production board reducers and native paint/accessibility tree, not an installed store build. Use [iOS](ios/README.md) or [Android](android/README.md) for signing. The small `Tryit Han` font is a renamed OFL Noto Sans CJK HK subset for bundled Chinese copy; puzzle dictionaries and clues follow their original language.

## Before inviting testers

`TRYIT_AUTH_PUBLISHABLE_KEY` must be a Tryit **publishable** Auth key in repository variables. Release jobs refuse missing provider configuration; ordinary PRs do not depend on these variables. Native Apple uses the platform sheet. Android Google uses Credential Manager; Google on iOS and Apple on Android use the system browser with PKCE. Register `fun.tryit.app:/oauth2redirect` on the Tryit Auth client. Keep signing secrets and payment service credentials in Vault.

Use a disposable account on each signed device: finish a guest daily, relaunch, sign in and check the same streak; buy and restore a sandbox product; read both localized legal pages; open native subscription management; confirm deletion and verify that the revoked session and local player journal do not return on a cold launch. The [native API contract](../../docs/reference/native-api.md) lists the separate production bindings and verification steps. Release workflows do not submit the app for public store review.
