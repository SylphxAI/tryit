# Monetization: free daily puzzle and Puzzled Plus

Decided in [#235](https://github.com/SylphxAI/puzzled/issues/235): sell a paid tier.

- **Model:** consumer subscription in the NYT Games class. Any three games a day, chosen by the player, are free; Puzzled Plus opens everything else.
- **Seller:** Sylphx Limited, England and Wales, company 16438428, registered office 128 City Road, London EC1V 2NX. VAT GB 502 7862 95.
- **Billing system:** Sylphx Money, the platform's payments service: catalogue, hosted checkout, subscription state, entitlements API, portal, Stripe Tax and ledger. Puzzled builds no billing of its own.
- **State:** the earlier direct-Stripe code was removed in [#292](https://github.com/SylphxAI/puzzled/pull/292) (Money cutover part 3), including the `/webhooks/stripe` handler. Billing is Sylphx Money only, and Puzzled polls Money for subscription state. Sections 3 to 5 describe the retired design; the prices and rules carry over to Money.

## 1. Objective

Earn subscription revenue from players who already have the daily habit,
without taking anything away from the free daily puzzle. Free players may also
see one labelled ad (see [Ads](#ads)); Puzzled Plus removes it.

Players do not pay for "a puzzle". They pay for more of a habit they already
have: every game, every past day, stats across all of it, and sharing it with
family.

1. The free path must keep creating daily puzzle completers without payment.
2. The paid path multiplies value for players who already come back daily.
3. Never sell the solution, and never charge in the middle of a free attempt.

## 2. What is free and what is paid

| | Free (everyone, guests included) | Puzzled Plus |
|---|---|---|
| Any three games today, chosen by the player (`DAILY_FREE_PICKS`, `Asia/Hong_Kong` day key) | Yes | Yes |
| A fourth game, today | No | Yes, all of them |
| Past days (archive) | No | Every past day |
| Stats and streaks | For what you play | For every game |
| Family plan | No | Family plan: up to 4 people, each with their own stats |

- The Rust api is the only admission point
  (`PuzzleConnectService::enforce_play_access`, rule in
  `puzzled-core` `billing_access::policy::play_access`). A refused request is
  403 `plus_required` (a fourth game once the day's three picks are used) or
  `plus_required_archive` (a past day); the web renders the unlock path from
  the same refusal, never a dead end.
- **Free picks:** every game page opens on arrival. Picks live in
  `daily_free_picks` (player, day, game). A passive read returns preview
  metadata for unpicked games. Choosing to play admits the board and claims
  one pick under the player lock, so two tabs cannot both take the last pick.
  A direct graded guess or valid finish must also claim its pick. A
  picked game stays open all day, and a guest's picks merge into the account
  on sign-in (a set union, which may exceed three). The day's featured
  rotation game only leads the suggestions.
- **Reverse trial** (new players): after a player's third finished day (a daily
  ritual puzzle that ended won or lost; a day only started does not count) the
  api grants every game for 7 days, once per account (`plus_trials`, one row
  per account, kept after it ends), then the account drops back to the free
  floor with nothing charged and nothing taken away. Money has no grant API for
  this, so it is Puzzled's own time-boxed access, owned by the Rust api
  (`billing_access::reverse_trial`, `billing::service::access`). It is on in
  production (`PUZZLED_REVERSE_TRIAL=on` in sylphx.toml, together with Plus
  sales); set it to `off` to stop new grants. Result screens and Settings >
  Subscription state the true end date ("ends on DATE"). The 7-day
  card-up-front yearly trial is the offer for returning players (pricing page).
  Money gives that checkout trial once per customer per product: a subject that
  ever had a Plus subscription, in any status, checks out with no trial. Money
  cannot yet hide it from a new player who goes straight to the yearly plan, so
  one player can hold the reverse trial and later one card-up-front trial.
- An entitlement read that fails refuses paid play (fail closed to the free
  floor). The free picks never read billing.
- While Stripe is not configured, nothing is sold, so nothing is locked.
- Nothing a player has finished is ever taken away: results and stats stay
  whether or not they subscribe.

## 3. Price

Set against the market (prices read 2026-09-26; re-check before changing ours):

| Competitor | Published price | Source |
|---|---|---|
| NYT Games (US) | App Store in-app "Games - Monthly" US$5.99 (also a US$4.99 variant); crossword yearly US$39.99 | apps.apple.com/us/app/nyt-games-word-number-logic/id307569751 |
| NYT Games (US, web) | US$6 every 4 weeks or US$50 a year; Games Family US$10 a month for up to 4 people (monthly only) | Nieman Lab 2025-09-08, Axios 2025-09-08; nytimes.com/subscription/games is script-rendered and could not be read directly |
| NYT Games (UK) | App Store "Games - Monthly" £2.99 | apps.apple.com/gb/app/nyt-games-word-number-logic/id307569751 |
| Times Puzzles (UK) | £3.99, £4.99 or £6.99 a month after a 7-day trial | apps.apple.com/gb/app/times-puzzles/id1531296302 |

Positioning: our breadth (19 games in the registry) matches the market, but the brand is
weaker than NYT's, so we price a little under NYT in dollars and at the low
end of Times Puzzles in pounds. We do not undercut on cost.

| Plan | USD | GBP |
|---|---|---|
| 3-Day Weekend Plus & Archive Pass (one-time) | 2.99 | 2.99 |
| Puzzled Plus, monthly | 4.99 | 3.99 |
| Puzzled Plus, yearly | 39.99 | 29.99 |
| Puzzled Plus Family (up to 4 people), monthly | 7.99 | 5.99 |
| Puzzled Plus Family, yearly | 64.99 | 47.99 |

- Prices include VAT (Stripe `tax_behavior=inclusive`). The pricing page shows
  pounds for `en-GB` and dollars elsewhere, and checkout charges the currency
  shown.
- The live price is the Stripe price under each lookup key
  (`puzzled_individual_monthly`, `puzzled_individual_yearly`,
  `puzzled_family_monthly`, `puzzled_family_yearly`); `scripts/stripe-setup.ts`
  writes them. The pricing page reads them through `BillingService.ListPlans`
  and never prints a hard-coded amount.
- A price change creates a new Stripe price that takes over the lookup key;
  existing subscribers keep their price until they change plan. Players get
  at least 30 days' notice before a new price applies to their renewal.
- Trials and discounts (a win-back offer) are allowed once Sylphx Money is live. The 7-day trial on
  the yearly plan is declared in `config/commercial/catalogue.json`
  (`trial_days`), read back through `ListPlans`, and the pricing page states its
  real first-charge date. Each states its real end date and real
  price; the plan and price settings are in
  [growth.md](growth.md#ships-when-money-is-live).

## 4. Cancellation, refunds and UK consumer law

- Cancel at any time in Settings > Subscription. Access runs to the end of the
  paid period and nothing more is charged.
- Immediate supply: checkout records the player's express request for access
  to start at once and their acknowledgement that the 14-day cancellation
  right is lost (`immediate_supply_consent`). The consent is stored before
  checkout starts.
- No money-back guarantee. Cancellation ends renewal at the end of the paid
  period (`cancel_at_period_end`) and the api refunds nothing on cancel.
  Payments are non-refundable and part-used periods are not refunded, except
  where the terms or the law say otherwise. The terms promise a pro-rata
  refund of the unused part of the paid period in exactly three cases: we
  materially reduce what Plus gives (the subscriber cancels after our advance
  notice), a change to the terms materially affects the subscriber (they cancel
  before it applies), or we close the account without a serious reason while a
  paid period is left (`legal.json` terms sections at lines 146, 198 and 182).
  Any other refund request is handled case by case by support. Every refund is
  a new Money ledger entry (commercial standard).
- Per-market rules override the no-refund default where a market's law gives
  the consumer more. They are applied by the buyer's market (billing country
  on the Money invoice), not by the site locale, so the terms and the support
  FAQ state them in every locale:
  - **Brazil** (Código de Defesa do Consumidor, Lei 8.078/1990, art. 49): a
    consumer who buys outside a shop, online included, may withdraw within 7
    days of contracting and gets back everything paid, monetarily corrected
    (art. 49, sole paragraph). The immediate-supply consent does not waive it.
    Support rule: a subscriber whose Money invoice billing country is BR and
    who asks to cancel within 7 days of their first payment gets a full refund
    of that payment through Money and the subscription is cancelled at once;
    no reason is asked. Decreto 7.962/2013 art. 5 requires the means to
    exercise it to be stated: the support FAQ and the terms subscription refund
    clause name it. Renewals stay under the default rules.
  - **Japan** (特定商取引法, 通信販売): no statutory cooling-off applies to
    online sales; art. 15-3 lets the seller's displayed return terms
    (返品特約) govern. The 特定商取引法に基づく表記 page
    (`/ja/tokushoho`, section 返品・キャンセル) states that no refund is given
    after supply starts, except where the law requires or what we delivered
    did not work.
  - **UK and EU**: the 14-day cancellation right ends with the immediate-supply
    consent above.
- Sylphx Money's hosted portal handles payment methods, invoices and plan
  changes; cancellation stays in Settings so it is one flow.
- An account with a subscription that still renews cannot be erased until it
  is cancelled. Money retains legally required financial records under its own retention
  policy; Puzzled has no subscription or payment-ledger rows to retain.
- Erasure also deletes the player's Sylphx Auth sign-in, through Auth's
  privacy-request API, for every subject that names the player. The rows and
  Auth's deletion run in one transaction that commits only after Auth
  accepted (`account_deletion::erase_player`). Transient database errors and
  ambiguous Auth answers (no answer, timeout, 5xx, 408, 429) repeat the whole
  transaction a few times; Auth's idempotency key is fixed per subject, so
  asking again is safe. A database failure before Auth, or a definite Auth
  refusal (another 4xx) before any subject was accepted, erases nothing: the
  account and its sign-in stay whole and the person can repeat the request.
  What still fails after Auth may have deleted the sign-in keeps every row
  and the subject map, answers 500, and is logged ("run erase-player
  --subject") with the subjects; the operator finishes it with
  `sylphx jobs run erase-player -- --subject <auth subject>`, which prints
  counts only. When Auth serves its erasure delivery (`[privacy]` handler,
  platform spec), that delivery replaces the manual step.
- Terms, Privacy and checkout name Sylphx Limited, state VAT-inclusive prices,
  automatic renewal, the immediate-supply consent, and UK GDPR with the ICO.

## 5. Money and entitlement (commercial standard)

- Sylphx Money is the sole payments owner. Puzzled creates Money hosted
  checkout sessions, reads `catalogs/default` for prices, and asks
  `entitlement_grants:check` for Plus access. It holds no Stripe keys,
  processor webhooks, billing subscriptions or payment ledger.
- In Settings > Subscription, subscribers can schedule a plan change for renewal
  or upgrade from Individual to Family immediately on the same billing interval.
  An immediate upgrade shows Money’s amount due now and requires a fresh quote
  before confirmation. If payment needs verification, the current plan stays
  active and only the subscriber sees the hosted payment link. Money confirms
  the new plan after payment; downgrades are scheduled for renewal.
- Checkout return reads Money's subscription status; a browser redirect
  cannot assert a paid entitlement. Cancellation at period end is a
  request to Money; Money owns invoice, refund and tax
  records. Puzzled stores only checkout consent evidence and family membership.
- Family: the family-plan subscriber gets an invite link; up to 3 others join
  with their own accounts. The subscriber can remove members and reset the
  link. Membership is not an entitlement: access still requires the owner's
  live family entitlement from Money.
- Money is called server-side with the dedicated `SYLPHX_MONEY_API_KEY`
  (`billing:read` + `billing:write`), never a browser or general platform key.
  The free daily puzzle never reads Money. The outage policy is stated below.

### Referral and checkout attribution

Signal captures consented campaign tags and ad clicks in the browser for up to
30 days. A separate first-touch referral cookie (no ad click IDs) still requires
an affirmative analytics choice; sign-up records its tags in `account_attribution`.
The same Signal consent snapshot gates the checkout RPC. Rust accepts only the
three supported snapshots and honors Sec-GPC independently. Only permitted
campaign dimensions go to Money, and Events gets the checkout ID, consent flags,
and only the analytics and ad identifiers those flags allow. No raw browser
URL, session cookie, or account ID enters the Events binding. Rust remains the
sole binding writer, including on denied snapshots; the browser uses the SDK
snapshot helpers and does not bind again after checkout creation.

## 6. Conversion moments (ethical)

Allowed: the unlock panel on a fourth game or a past day, the archive page,
and the pricing page linked from the footer.

Not allowed: false urgency (a countdown or stock claim that is not true; a real
trial end date is fine), streak guilt, hiding the free daily puzzle behind a
paywall, or card details before the first free finish.

### Ads

Google AdSense, off until an ad account is configured (`ADS_ADSENSE_CLIENT_ID`
and `ADS_SLOT_ID` in the web environment). One labelled slot on the archive
index and one on the result screen (the finish card and the already-played
view). Never on a puzzle in play, never on the pricing or account pages, and
never for a Puzzled Plus subscriber ("no ads" is a Plus perk). The ad loads only
after the visitor accepts cookies. The site's Content Security Policy allows the
ad network's hosts only while ads are configured.

### Google Analytics and advertising measurement

Signal uses opt-in in EEA/UK/CH and unknown regions; elsewhere both purposes
are enabled by default unless the user opts out. An affirmative analytics-only
choice preserves GA but disables ads and ad identifiers. GPC disables both.
Public page views omit queries and referrers; paid conversion delivery belongs
to Money and Events. The optional Meta Pixel (`META_PIXEL_ID`, empty means off)
loads only after a saved full choice (ad storage and ad user data granted) and
never under GPC. It sends `PageView` on public pages and `Purchase` from the
api's settled receipt with `eventID` set to the Money order id, so Events' Meta
Conversions API delivery of the same order deduplicates. It sends no advanced
matching, email, or player, auth or customer id.

Meta eligibility (counsel, 2026-11-27; `canUseMeta()` is the single gate for
the Pixel and the `fbclid`/`fbc`/`fbp` sent to the Events binding). Never under
GPC (`Sec-GPC` or `navigator.globalPrivacyControl`). In a known ROW region Meta
is eligible by default, like Google's click ids, until the visitor saves a
refusal or analytics-only. EEA/UK/CH and unknown regions stay strictly opt-in:
a full grant saved at or after consent version `2026-11-27` (`CONSENT_VERSION`,
stored beside the choice). An older grant keeps Google unchanged and Meta off
until the visitor re-confirms in Cookie settings; no banner is re-shown.
Minor hook: `setAccountUnder18(true)` keeps Meta off for an account flagged
under 18 (support or legal). It fails closed, but nothing sets it yet: no
account carries an age signal today, only the terms' 13+ rule. Interim dedup guard: the browser Purchase fires only for payment ids
(`pi_`); an invoice-only id (`in_`, from subscription checkouts) is left to
Events' Conversions API until Money and Events agree on one order id. AdSense slots remain limited to explicit full consent.

## 7. Metrics (supporting, not the North Star)

See [metrics.md](metrics.md): paid conversion among players with
many completion days, paid retention and churn, and Plus attach on archive and
unlock views. Revenue does not replace daily puzzle completers as the North
Star.

## 8. Channels

- Web: Sylphx Money hosted checkout. Purchases open only when Money is configured.
- App Store and Google Play in-app purchase: not built. When a store app
  ships, Sylphx Money validates its receipts and serves the same
  entitlement.

## 9. Cost of catalog growth

Each new module costs content, verification, attention, runtime and a way to
disable it without breaking the app. Ship modules when the expected lift in
daily puzzle completers or paid conversion justifies that.

## When Money cannot answer

This is the intended behaviour, a business choice of player experience over a small leak:

- If the Money catalogue can't be read, Plus counts as not on sale. Nothing is locked, and the pricing page says "Purchases open shortly".
- If Money can't answer a Plus entitlement check, play is allowed. Each such allowance logs `event = "money_entitlement_unanswerable_allowed"` at warn level, so a free ride lasting a whole outage shows up in logs and alerts.

## Who pays

There is no launch grace and no existing-player exemption. Puzzled was never
promoted or launched before Plus sales opened, so no account has earlier
standing. The paywall applies to everyone:

- Any three games a day, chosen by the player, are free for everyone, guests
  included.
- A fourth game that day and the archive need a Plus entitlement (Money's
  `entitlement_grants:check`) while sales are open. Guests and new accounts are
  locked out of them, and so is an account with old play history.
- Any later free or discounted access is a Money entitlement grant (account,
  feature, expiry, approver), never a rule in the play gate.
