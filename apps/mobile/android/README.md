# Tryit for Android

Keel generates the native host; do not check in its Gradle project or copy the bridges. From the repository root:

	apps/mobile/pack android --preflight
	rustup target add aarch64-linux-android
	keel run --target android --manifest-path crates/puzzled-mobile/Cargo.toml --features window

Use the Android SDK, NDK, JDK and adb on the build host. Release application ID: `fun.tryit.app` (confirm the Play listing before first upload). Provision the upload key and alias in Play Console; use `KEEL_ANDROID_KEYSTORE`, `KEEL_ANDROID_KEYSTORE_PASSWORD` and `KEEL_ANDROID_KEY_PASSWORD` via Vault. Publish to the internal track with an app-scoped Play service account (`KEEL_PLAY_SERVICE_ACCOUNT_JSON`). Verified App Links need the **Play App Signing** certificate SHA-256, not just the upload certificate.
