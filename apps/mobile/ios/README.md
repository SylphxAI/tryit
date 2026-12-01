# iOS

Keel generates the native host. From the repository root:

```sh
apps/mobile/pack ios --preflight
rustup target add aarch64-apple-ios-sim
keel run --target ios --manifest-path crates/puzzled-mobile/Cargo.toml --features window
```

Dispatch **Tryit iOS internal release** from `main`. It validates the distribution profile for `fun.tryit.app` and team `3P3M2P34DS`, signs and verifies an IPA, and only uploads to TestFlight if **upload** is selected. The job cleans signing files and release output; it does not save Actions artifacts.

Use the existing profile with Sign in with Apple, In-App Purchase and Associated Domains. Configure all five StoreKit products before device proof. Enable Family Sharing only for the two Family subscriptions. The 3-Day Pass is a non-renewing subscription. App Store Connect controls the TestFlight test groups.
