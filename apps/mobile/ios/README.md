# iOS

Keel generates the native host. From the repository root:

```sh
apps/mobile/pack ios --preflight
rustup target add aarch64-apple-ios-sim
keel run --target ios --manifest-path crates/puzzled-mobile/Cargo.toml --features window
```

Mobile changes on `main` start a signed candidate automatically. The build number advances with the workflow run and attempt. The runtime keeps its own Keel pin; set the separate `TRYIT_IOS_PACKER_VERSION` to a **published** CLI containing [Keel #7502](https://github.com/SylphxAI/keel/pull/7502). The workflow adds the export declaration before signing and refuses to upload unless the exported `fun.tryit.app` verifies and the embedded key is the Boolean `false`. Recheck the declaration with the release owner if cryptographic behavior changes.

TestFlight requires both Maya's and Nora's visual approvals. Record both for the exact `main` SHA in the workspace task, then set `TRYIT_IOS_MAYA_VISUAL_SHA` and `TRYIT_IOS_NORA_VISUAL_SHA` to that SHA and dispatch **Tryit iOS internal release** from `main` if the initial run already finished. Missing approval or a changed revision cannot upload. The workflow never submits a public App Store release.

For visual review from a checkout, render the actual app tree using the bundled fonts and Keel's 3× native paint host (Linux or macOS):

```sh
CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 TRYIT_VISUAL_DIR=/tmp/tryit-visual \
  cargo test --locked --manifest-path crates/puzzled-mobile/Cargo.toml native_390x844_3x_guest_journeys
```

The nine 1170×2532 PNGs are headless native renders, not GPU frame-timing, simulator or physical-device evidence. Keep them outside Git. The signed job cleans signing files and release output and does not retain the IPA as an Actions artifact.

Use the existing profile with Sign in with Apple, In-App Purchase and Associated Domains. Configure all five StoreKit products before device proof. Enable Family Sharing only for the two Family subscriptions. The 3-Day Pass is a non-renewing subscription. App Store Connect controls the TestFlight test groups.
