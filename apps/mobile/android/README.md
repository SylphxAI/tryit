# Android

Keel generates the native host and supplies Play Billing `9.1.0`. From the repository root:

```sh
apps/mobile/pack android --preflight
rustup target add aarch64-linux-android
keel run --target android --manifest-path crates/puzzled-mobile/Cargo.toml --features window
```

Dispatch **Tryit Android signed bundle** from `main`. It uses the repository upload keystore (`tryit-upload`), builds and verifies the signed AAB and records its SHA-256. It deletes output on the runner; it neither uploads to Play nor retains Actions artifacts. To distribute the same signed file to testers, run the signed pack on an authorized release host and upload the verified AAB to Play Internal Testing from that host.

Set `ANDROID_PLAY_APP_SIGNING_SHA256` to the **Play App Signing** fingerprint (not the upload certificate) once Play App Signing enrolment is complete to enable Android App Links; until then, signed AAB builds still run and verify without App Links. `TRYIT_GOOGLE_SERVER_CLIENT_ID` is the public OAuth **web** client ID Google Credential Manager uses as the ID token audience. Configure Play subscriptions with `monthly`, `annual` and the non-renewing prepaid `pass-3d` base plans for the applicable SKUs.
