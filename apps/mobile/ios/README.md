# Tryit for iOS

Keel generates the native host; do not check in a second Xcode project or copy the bridges. From the repository root:

	apps/mobile/pack ios --preflight
	rustup target add aarch64-apple-ios-sim
	keel run --target ios --manifest-path crates/puzzled-mobile/Cargo.toml --features window

Release identifier: `fun.tryit.app` (confirm the App ID before the first upload). Install Xcode and the `aarch64-apple-ios` target. Signing takes `KEEL_IOS_CERTIFICATE`, `KEEL_IOS_CERTIFICATE_PASSWORD` and `KEEL_IOS_PROVISIONING_PROFILE` from Vault. App Store Connect upload takes `KEEL_ASC_KEY_ID`, `KEEL_ASC_ISSUER_ID` and `KEEL_ASC_PRIVATE_KEY`. Use the actual team's App ID prefix for Associated Domains and the registered App Store Connect app ID.
