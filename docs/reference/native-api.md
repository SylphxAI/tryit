# Tryit native API

`https://tryit.fun` is the game API and link host. `https://auth.tryit.fun` is
Tryit's hosted Auth surface. `fun.tryit.app` identifies the iOS bundle and
Android package; it is **not** an HTTP host. Native and web share one player
map, saved results, stats, and Plus access.

## Sign in without browser cookies

Call the Sylphx Auth client API at `https://api.sylphx.com` using Tryit's
publishable key, never a service secret. Request `session_mode: "browser"`:

| Method | Auth client call |
| --- | --- |
| Native Apple (iOS) | `POST /v1/client/oauth/apple/native` with `id_token`, `nonce`, `authorization_code`, `session_mode` |
| Native Google (iOS / Android) | `POST /v1/client/oauth/google/native` with `id_token`, `nonce`, `session_mode` |
| Email OTP | `POST /v1/client/continue` with `email`, `method: "email_otp"`, `session_mode`; then `POST /v1/client/continue/verify` with `flow`, `code` |
| System browser (including Apple on Android) | `GET /v1/client/oauth/{provider}/start` with `session_mode=browser` and PKCE `S256`; then `POST /v1/client/tickets:redeem` with `ticket`, `code_verifier` |

Use the returned `session.token` (`identity_org_session_…`) as the Bearer token
on game API requests. Use the same User-Agent for Auth and Tryit: Auth binds
sessions to it. Tryit verifies against `GET /v1/sessions/current` for its own
Auth instance. Do not call `/v1/oauth/token`, synthesize `Origin`, or send cookies
from native clients. Store credentials in Keychain/Keystore; never log them.

## Play and sync

1. `GET /v1/daily` returns `dayKey` (Hong Kong local date) and all 19 `gameSlugs`.
   Use the existing [PuzzleService](../../proto/puzzled/v1/puzzle.proto) Connect
   JSON `GetDaily` to read each game's definition, then `StartDaily` to open a
   board and start its server clock. Anonymous players pick any three games;
   Plus opens the other boards. The server sends playable data, not a generator
   seed that could recreate the answer.
2. Anonymous install: `POST /v1/guest/native-session` with `{}` returns
   `guestToken`. Store it in app-local secure storage. Send it as
   `X-Tryit-Guest-Token` on guest requests. Possession of this signed credential
   authenticates the install; it is not hardware attestation. Do not issue a
   new credential just because a read or a request failed.
3. For ranked play, send the server `puzzleDate` to `StartDaily`, `CheckGuess`
   where applicable, and `SubmitGuess`. Use the same game and difficulty and
   the returned puzzle ID. Omit `timeSpentMs` (or send zero); the server grades
   the solution, measures elapsed wall time and rejects stale dates. A start
   retry does not reset the clock. Offline cached practice does not create a
   ranked finish. Read `GetTodayProgress` (empty game list selects all 19),
   `GamificationService/GetStreakInfo`, and `StatsService/GetUserStats` to sync.
4. After sign-in, `POST /v1/guest/adopt` with both the Bearer and guest token.
   The transaction moves distinct results and keeps the account's existing
   results on collisions; streak and stats are read from merged history. An
   already adopted token gets `409 guest_not_adoptable` without a second write.
5. In Settings, confirm deletion and `DELETE /v1/account` with
   `{"confirm":"DELETE"}` and a direct Bearer token. The API revalidates the
   session against Auth. `202` means local data is erased and Auth accepted
   identity erasure and session revocation, not that every upstream privacy
   operation finished. Show native store subscription management and warn that
   deleting a Tryit account does not stop Apple/Google billing. A renewing
   web subscription uses the existing cancellation-first flow (`409`).

## Purchase and restore

Call `GET /v1/iap/account` as the signed-in player. Supply `purchaseAccountId`
as StoreKit `appAccountToken` and Play `obfuscatedAccountId` so the receipt
is bound to the right account. Do not trust a client SKU or entitlement flag.

| Route | Request / result |
| --- | --- |
| `POST /v1/iap/apple/verify` | `{signedTransaction, signedAppTransaction?}` from StoreKit 2; finish the store transaction after success. Family recipients must also supply the verified AppTransaction JWS for the same `appTransactionId`. |
| `POST /v1/iap/google/verify` | `{purchaseToken}` from Play Billing. The API verifies with Android Publisher and acknowledges purchased subscriptions. |
| `POST /v1/iap/restore` | `{apple: [], google: []}` with the same proof objects, up to 25; empty arrays read unified access. Replaying a verified proof won't extend its entitlement. |
| `POST /v1/iap/apple/notifications` | App Store Server Notifications v2 `signedPayload`. |
| `POST /v1/iap/google/rtdn` | Authenticated Pub/Sub push. The API fetches current Play state, not the state suggested by the delivery. |

Use `tryit_plus_monthly`, `tryit_plus_annual`, `tryit_family_monthly`,
`tryit_family_annual` and `tryit_3day_pass`. Apple `FAMILY_SHARED` grants access
only on Family SKUs, with no purchaser-level invite rights. The pass is an
Apple Non-Renewing Subscription or a Play prepaid `pass-3d` base plan. It lasts
72 hours from the verified purchase/start, never from restore, and cut short by
a provider expiry or revocation. Money remains the web payment authority;
verified store grants and Money entitlements feed the same access check.

## Deployment and live proof

Bind `TRYIT_NATIVE_GUEST_KEY` (stable base64url, at least 32 random bytes),
`TRYIT_APPLE_APP_ID` (numeric App Store Connect ID), `TRYIT_PLAY_SERVICE_ACCOUNT_JSON`
(Android Publisher access), `TRYIT_PLAY_RTDN_AUDIENCE`, and `TRYIT_PLAY_RTDN_EMAIL`
to the API environment; put secrets in Vault. Bind optional
`TRYIT_APPLE_IAP_ENVIRONMENT` / `TRYIT_PLAY_IAP_ENVIRONMENT` to `Sandbox` only on
an isolated test deployment. The Apple x5c trust anchor is
[Apple Root CA G3](https://www.apple.com/certificateauthority/AppleRootCA-G3.cer).

Set `TRYIT_IOS_APP_ID_PREFIX` to the provisioning App ID prefix and
`TRYIT_ANDROID_SHA256_FINGERPRINTS` to the comma-separated **Play app signing**
SHA-256 fingerprints, not the upload certificate. Read back both JSON documents
on `tryit.fun` before checking an installed app. Unbound/malformed settings
return `{}` / `[]` without granting link association.

Before store launch, cold-walk a signed device: play as guest, relaunch, merge,
buy/restore in both stores, verify web and native access, revoke and replay a
notification, and delete an account including Sign in with Apple. The existing
Auth service owns provider token revocation; confirm the Apple revocation and
session outcomes in the bound instance. Offline CI uses signed test chains and
publisher fixtures, not a real purchase, app association, or Apple sign-in.
