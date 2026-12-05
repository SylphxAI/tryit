# iOS

Keel generates the native host. From the repository root:

```sh
apps/mobile/pack ios --preflight
rustup target add aarch64-apple-ios-sim
keel run --target ios --manifest-path crates/puzzled-mobile/Cargo.toml --features window
```

Mobile changes on `main` automatically build, sign, verify, and upload a TestFlight Internal build. The build number advances monotonically with the workflow run and attempt (`Build 1502+`). Both the runtime and packer pin published Keel `0.1.7446`, with `ITSAppUsesNonExemptEncryption = false` declared directly in `crates/puzzled-mobile/keel.toml`. The workflow refuses to upload unless the exported `fun.tryit.app` IPA passes strict `codesign` verification with Boolean `ITSAppUsesNonExemptEncryption=false`, then reads back App Store Connect build status (`VALID`, `usesNonExemptEncryption=false`, `IN_BETA_TESTING`). Recheck the declaration with the release owner if cryptographic behavior changes.

The workflow publishes to **TestFlight Internal ONLY** and never submits a public App Store release (Public App Store remains locked pending Chairman review).

For visual review from a checkout, render the actual app tree using the bundled fonts and Keel's 3× native paint host (Linux or macOS):

```sh
CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 TRYIT_VISUAL_DIR=/tmp/tryit-visual \
  cargo test --locked --manifest-path crates/puzzled-mobile/Cargo.toml native_390x844_3x_guest_journeys
```

The nine 1170×2532 PNGs are headless native renders, not GPU frame-timing, simulator or physical-device evidence. Keep them outside Git. The signed job cleans signing files and release output and does not retain the IPA as an Actions artifact.

Use the existing profile with Sign in with Apple, In-App Purchase and Associated Domains. Configure all five StoreKit products before device proof. Enable Family Sharing only for the two Family subscriptions. The 3-Day Pass is a non-renewing subscription. App Store Connect controls the TestFlight test groups.
