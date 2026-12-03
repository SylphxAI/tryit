//! Keel platform ports stay on the host frame. The worker serializes Auth,
//! secure storage and network calls so none of them blocks a tap or paint.
use crate::{
    api::{self, Error, Host},
    identity::{self, Browser, Identity},
};
use commerce::{
    auth::{AuthEvent, AuthPort, AuthProvider, Credential, SignInRequest},
    host::CommerceHost,
    iap::{
        IapEvent, IapPort, Product, ProductId, ProductKind, PurchaseOutcome, Receipt, ServerCredit,
        SettledPurchase, Store,
    },
    platform_auth::HostAuth,
    store::{NativeStoreIap, StoreConfig},
};
use keel::platform::{
    HostFedServices, LinkEvent, LinksPort, NotificationEvent, NotificationsPort, PermissionStatus,
};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};

pub const PRODUCTS: [(&str, &str, &str); 5] = [
    ("tryit_plus_monthly", "Plus · Monthly", "monthly"),
    ("tryit_plus_annual", "Plus · Annual", "annual"),
    ("tryit_family_monthly", "Family · Monthly", "monthly"),
    ("tryit_family_annual", "Family · Annual", "annual"),
    ("tryit_3day_pass", "3-Day Pass", "pass-3d"),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub signed_in: bool,
    pub available: bool,
    pub busy: bool,
    pub flow: bool,
    pub deleted: u64,
    pub message: &'static str,
    pub prices: Vec<(String, String)>,
    pub entitled: bool,
    pub daily: Option<(u64, Result<Value, Error>)>,
    pub streak: Option<u64>,
    pub reminder: Option<bool>,
    pub progress: Option<Value>,
    pub records: Option<Value>,
}

impl Snapshot {
    fn progress_for(&self, day: chrono::NaiveDate) -> Option<&Value> {
        let progress = self.progress.as_ref()?;
        (progress["dayKey"].as_str()? == day.to_string()).then_some(progress)
    }
    pub fn pick_count(&self, day: chrono::NaiveDate) -> Option<u8> {
        Some(
            self.progress_for(day)?["freePicks"]["gameSlugs"]
                .as_array()
                .map_or(0, |p| p.len().min(3) as u8),
        )
    }
    pub fn picked(&self, day: chrono::NaiveDate, game: crate::practice::Game) -> bool {
        self.progress_for(day)
            .and_then(|v| v["freePicks"]["gameSlugs"].as_array())
            .is_some_and(|p| p.iter().any(|slug| slug.as_str() == Some(game.slug())))
    }
    pub fn completion(
        &self,
        day: chrono::NaiveDate,
        game: crate::practice::Game,
    ) -> Option<(bool, Option<u64>)> {
        let completed = self.progress_for(day)?["games"]
            .as_array()?
            .iter()
            .find(|g| g["gameSlug"].as_str() == Some(game.slug()) && g["hasCompleted"] == true)?;
        let result = &completed["completedSession"];
        Some((
            result["status"] == "won",
            crate::practice::completion_time(result),
        ))
    }
}

#[derive(Clone)]
pub enum Intent {
    Email(String),
    Otp(String),
    SignIn(AuthProvider),
    RetryAdopt,
    Delete,
    Products,
    Purchase(String),
    Restore,
    Daily(u64, Daily),
    Reminder(bool),
    ResumeReminder,
    RefreshProgress,
}

#[derive(Clone)]
pub enum Daily {
    Open {
        game: String,
        difficulty: String,
        day: String,
    },
    Grade(Value),
    Finish(Value),
}

enum Job {
    Load,
    Auth(&'static str, Value),
    Adopt,
    Delete,
    Clear,
    IapAccount(String),
    Access,
    Verify(Vec<Proof>, Option<String>, bool),
    Daily(u64, Daily),
    Progress,
}
struct Proof {
    product: ProductId,
    receipt: Receipt,
}
enum Done {
    Loaded(Result<bool, Error>),
    Otp(Result<(), Error>),
    Auth(Result<bool, Error>),
    Adopt(Result<(), Error>),
    Delete(Result<(), Error>, bool),
    IapAccount(String, Result<String, Error>),
    Access(Result<bool, Error>),
    Verify(Vec<Proof>, Result<bool, Error>),
    Daily(u64, Result<Value, Error>, bool),
    Progress {
        progress: Option<Value>,
        streak: Option<u64>,
        records: Option<Value>,
    },
}

pub struct Native {
    pub ui: Snapshot,
    worker: Option<(mpsc::Sender<Job>, Mutex<mpsc::Receiver<Done>>)>,
    apple: Option<HostAuth>,
    google: Option<HostAuth>,
    browser: Option<Browser>,
    store: Option<NativeStoreIap>,
    pending: VecDeque<Proof>,
    app_jws: Option<String>,
    restore: bool,
    awaiting_proof: Option<Instant>,
    verifying: bool,
    purchasing: bool,
    otp_sent: Option<Instant>,
}

#[cfg(all(feature = "window", any(target_os = "ios", target_os = "android")))]
pub fn install_host() {
    if matches!(std::env::consts::OS, "ios" | "android") && CommerceHost::installed().is_none() {
        let _ = CommerceHost::new().install();
    }
}

impl Native {
    pub fn new() -> Self {
        let host = CommerceHost::installed();
        let store = host.and_then(|host| {
            let platform = Store::platform();
            let bridge = host.store(platform)?.clone();
            let catalog = PRODUCTS
                .iter()
                .map(|(sku, title, plan)| {
                    let product =
                        Product::new(*sku, *title, "").with_kind(ProductKind::Subscription);
                    if platform == Store::GooglePlay {
                        product.with_subscription_offer(*plan, None)
                    } else {
                        product
                    }
                })
                .collect();
            Some(NativeStoreIap::new(
                StoreConfig::new("fun.tryit.app").ok()?,
                bridge,
                catalog,
            ))
        });
        let worker = host.and_then(|_| {
            let (send, requests) = mpsc::channel();
            let (reply, out) = mpsc::channel();
            std::thread::Builder::new()
                .name("tryit-services".into())
                .spawn(move || drive(requests, reply))
                .ok()?;
            Some((send, Mutex::new(out)))
        });
        let result = Self {
            ui: Snapshot {
                available: worker.is_some() && api::PUBLISHABLE.is_some(),
                ..Default::default()
            },
            worker,
            apple: host.map(|h| HostAuth::new(h.apple().clone())),
            google: host.map(|h| HostAuth::new(h.google().clone())),
            browser: None,
            store,
            pending: VecDeque::new(),
            app_jws: None,
            restore: false,
            awaiting_proof: None,
            verifying: false,
            purchasing: false,
            otp_sent: None,
        };
        result.send(Job::Load);
        result.send(Job::Progress);
        result
    }

    fn send(&self, job: Job) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|(tx, _)| tx.send(job).is_ok())
    }

    pub fn intent(&mut self, intent: &Intent, host: &mut HostFedServices) {
        if let Intent::Daily(id, request) = intent {
            if !self.send(Job::Daily(*id, request.clone())) {
                self.ui.daily = Some((*id, Err(Error::Offline)));
            }
            return;
        }
        if matches!(intent, Intent::RefreshProgress) {
            self.send(Job::Progress);
            return;
        }
        if matches!(intent, Intent::ResumeReminder) {
            // Launch quietly: never show a permission prompt during startup.
            if host.permission() == PermissionStatus::Granted {
                self.ui.reminder = Some(reminders(host, true));
            }
            return;
        }
        if let Intent::Reminder(enabled) = intent {
            if *enabled {
                match host.permission() {
                    PermissionStatus::Granted => self.ui.reminder = Some(reminders(host, true)),
                    _ => {
                        if host.request_permission().is_err() {
                            self.ui.reminder = Some(false);
                        }
                    }
                }
            } else {
                reminders(host, false);
                self.ui.reminder = Some(false);
            }
            return;
        }
        if !self.ui.available || self.ui.busy {
            return;
        }
        self.ui.message = "";
        match intent {
            Intent::Email(email) if !self.ui.signed_in => {
                if self
                    .otp_sent
                    .is_some_and(|sent| sent.elapsed() < Duration::from_secs(30))
                {
                    self.ui.message = "Wait 30 seconds before sending another code.";
                    return;
                }
                let email = email.trim();
                if email.len() > 254 || !email.contains('@') {
                    self.ui.message = "Enter your email address.";
                    return;
                }
                self.ui.busy = self.send(Job::Auth(
                    "/v1/client/continue",
                    json!({"email":email,"method":"email_otp","session_mode":"browser"}),
                ));
            }
            Intent::Otp(code) if self.ui.flow && !self.ui.signed_in => {
                if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
                    self.ui.message = "Enter the six-digit code.";
                    return;
                }
                self.ui.busy = self.send(Job::Auth(
                    "/v1/client/continue/verify",
                    json!({"code":code}),
                ));
            }
            Intent::SignIn(provider) if !self.ui.signed_in => {
                let native = match provider {
                    AuthProvider::Apple if cfg!(target_os = "ios") => self.apple.as_mut(),
                    AuthProvider::Google if cfg!(target_os = "android") => self.google.as_mut(),
                    _ => None,
                };
                if let Some(native) = native {
                    self.ui.busy = identity::random().ok().is_some_and(|nonce| {
                        native
                            .sign_in(SignInRequest::new(*provider).with_nonce(nonce))
                            .is_ok()
                    });
                    if !self.ui.busy {
                        self.ui.message = "Sign-in could not open. Try email instead.";
                    }
                } else {
                    let provider = if *provider == AuthProvider::Apple {
                        "apple"
                    } else {
                        "google"
                    };
                    if let Ok((browser, url)) = Browser::start(provider) {
                        if host.open_url(&url).is_ok() {
                            self.browser = Some(browser);
                            self.ui.message = "Finish signing in in your browser.";
                        } else {
                            self.ui.message = "Could not open your browser.";
                        }
                    }
                }
            }
            Intent::RetryAdopt if self.ui.signed_in => {
                self.ui.busy = self.send(Job::Adopt);
            }
            Intent::Delete if self.ui.signed_in => {
                self.ui.busy = self.send(Job::Delete);
            }
            Intent::Products => {
                if let Some(store) = &mut self.store {
                    let _ = store.refresh_products();
                }
            }
            Intent::Purchase(sku)
                if self.ui.signed_in && !self.purchasing && !self.restore && !self.verifying =>
            {
                if self.ui.prices.iter().any(|(id, _)| id == sku) {
                    self.ui.busy = self.send(Job::IapAccount(sku.clone()));
                }
            }
            Intent::Restore if self.ui.signed_in && !self.restore && !self.verifying => {
                if let Some(store) = &mut self.store {
                    self.restore = store.restore().is_ok();
                    self.ui.message = if self.restore {
                        "Checking your purchases…"
                    } else {
                        "Restore could not start."
                    };
                }
            }
            _ => {}
        }
    }

    pub fn tick(&mut self, host: &mut HostFedServices) {
        for event in NotificationsPort::poll_events(host) {
            let NotificationEvent::Permission(permission) = event else {
                continue;
            };
            self.ui.reminder =
                Some(permission == PermissionStatus::Granted && reminders(host, true));
        }
        for event in LinksPort::poll(host) {
            let LinkEvent::Incoming { url } = event else {
                continue;
            };
            if !url.starts_with(api::CALLBACK) || self.ui.signed_in || self.ui.busy {
                continue;
            }
            if let Some(browser) = self.browser.take() {
                match browser.ticket(&url) {
                    Ok(payload) => {
                        self.ui.busy = self.send(Job::Auth("/v1/client/tickets:redeem", payload))
                    }
                    Err(_) => self.ui.message = "This sign-in link has expired. Try again.",
                }
            }
        }
        let mut events = Vec::new();
        for auth in [&mut self.apple, &mut self.google].into_iter().flatten() {
            events.extend(auth.poll());
        }
        for event in events {
            match event {
                AuthEvent::SignedIn { session } if !self.ui.signed_in => {
                    let payload = match session.credential {
                        Credential::Apple(c) => {
                            let nonce = c.request_nonce();
                            (
                                "/v1/client/oauth/apple/native",
                                json!({"id_token":c.identity_token,"nonce":nonce,"authorization_code":c.authorization_code,"session_mode":"browser"}),
                            )
                        }
                        Credential::OidcIdToken { id_token, nonce }
                            if session.provider == AuthProvider::Google =>
                        {
                            (
                                "/v1/client/oauth/google/native",
                                json!({"id_token":id_token,"nonce":nonce,"session_mode":"browser"}),
                            )
                        }
                        _ => continue,
                    };
                    self.ui.busy = self.send(Job::Auth(payload.0, payload.1));
                }
                AuthEvent::Failed(failure) => {
                    self.ui.busy = false;
                    self.ui.message = if failure.cancelled {
                        "Sign-in cancelled."
                    } else {
                        "Sign-in could not finish. Try email instead."
                    };
                }
                AuthEvent::Revoked { .. } => {
                    self.ui.busy = self.send(Job::Clear);
                }
                _ => {}
            }
        }
        for done in self
            .worker
            .as_ref()
            .and_then(|(_, rx)| rx.lock().ok().map(|rx| rx.try_iter().collect::<Vec<_>>()))
            .unwrap_or_default()
        {
            self.done(done);
        }
        self.billing();
    }

    fn done(&mut self, done: Done) {
        match done {
            Done::Loaded(Ok(signed)) => {
                self.ui.signed_in = signed;
                if signed {
                    self.send(Job::Adopt);
                    self.send(Job::Access);
                }
            }
            Done::Loaded(Err(_)) => {
                self.ui.available = false;
                self.ui.message = "Secure storage could not open. Practice still works.";
            }
            Done::Otp(result) => {
                self.ui.busy = false;
                self.ui.flow = result.is_ok();
                if result.is_ok() {
                    self.otp_sent = Some(Instant::now());
                }
                self.ui.message = if result.is_ok() {
                    "Check your email for a six-digit code."
                } else {
                    "Could not send a code. Try again."
                };
            }
            Done::Auth(result) => {
                self.ui.busy = false;
                if let Ok(adopted) = result {
                    self.ui.signed_in = true;
                    self.browser = None;
                    self.ui.flow = false;
                    self.ui.message = if adopted {
                        "Signed in."
                    } else {
                        "Signed in. Sync guest progress to finish moving your games."
                    };
                    self.send(Job::Access);
                    self.send(Job::Progress);
                } else {
                    self.ui.message = "Could not finish sign-in. Check the code or try again.";
                }
            }
            Done::Adopt(result) => {
                self.ui.busy = false;
                self.ui.message = if result.is_ok() {
                    self.send(Job::Progress);
                    "Guest progress is synced."
                } else {
                    "Couldn't sync guest progress. Please retry."
                };
            }
            Done::Delete(result, server_erased) => {
                self.ui.busy = false;
                if server_erased || result.is_ok() {
                    self.ui.signed_in = false;
                    self.ui.entitled = false;
                    self.ui.progress = None;
                    self.ui.records = None;
                    self.ui.streak = None;
                    self.pending.clear();
                    self.awaiting_proof = None;
                    self.app_jws = None;
                    self.ui.deleted += 1;
                }
                self.ui.message = match (result, server_erased) {
                    (Ok(()), true) => "Tryit data erased. Identity deletion was accepted.",
                    (Err(_), true) => {
                        "Account erased. Secure storage cleanup could not be confirmed."
                    }
                    (Err(Error::Rejected(409)), false) => {
                        "Cancel your web subscription first. The account was not deleted."
                    }
                    (Ok(()), false) => "Signed out.",
                    _ => "Could not confirm account deletion. Try again.",
                };
            }
            Done::IapAccount(sku, account) => {
                self.ui.busy = false;
                match (self.store.as_mut(), account) {
                    (Some(store), Ok(account)) if self.ui.signed_in => {
                        self.purchasing =
                            store.purchase_for(&ProductId(sku), Some(&account)).is_ok();
                        self.ui.message = if self.purchasing {
                            "Waiting for the store…"
                        } else {
                            "The store couldn't start this purchase."
                        };
                    }
                    _ => self.ui.message = "The purchase account could not be verified.",
                }
            }
            Done::Access(Ok(value)) => self.ui.entitled = value,
            Done::Access(Err(_)) => {}
            Done::Verify(proofs, result) => {
                self.verifying = false;
                if let Ok(entitled) = result {
                    self.ui.entitled = entitled;
                    self.ui.message = if entitled {
                        "Your store access is ready."
                    } else {
                        "No active subscription or pass was found."
                    };
                    if let Some(store) = &mut self.store {
                        for proof in proofs {
                            // Play acknowledgement is owned by Tryit's verifier.
                            if proof.receipt.store() != Some(Store::AppStore) {
                                continue;
                            }
                            if let Ok(id) = proof.receipt.transaction_id()
                                && let Ok(settled) = SettledPurchase::new(
                                    proof.product,
                                    &proof.receipt,
                                    id.as_str(),
                                    ServerCredit::Saved,
                                )
                            {
                                let _ = store.finish_settled(&settled);
                            }
                        }
                    }
                    self.purchasing = false;
                } else {
                    self.ui.message = "The purchase could not be verified. Use Restore Purchases to retry; don't buy it again.";
                }
            }
            Done::Daily(id, reply, sync) => {
                self.ui.daily = Some((id, reply));
                if sync {
                    self.send(Job::Progress);
                }
            }
            Done::Progress {
                progress,
                streak,
                records,
            } => {
                if let Some(value) = progress {
                    self.ui.progress = Some(value);
                }
                if let Some(value) = streak {
                    self.ui.streak = Some(value);
                }
                if let Some(value) = records {
                    self.ui.records = Some(value);
                }
            }
        }
    }

    fn billing(&mut self) {
        let Some(store) = &mut self.store else {
            return;
        };
        let mut restore_done = false;
        let mut proof_done = false;
        for event in store.poll() {
            match event {
                IapEvent::Purchase {
                    product,
                    outcome: PurchaseOutcome::Succeeded { receipt, .. },
                    ..
                }
                | IapEvent::Restored { product, receipt } => {
                    if self.ui.signed_in
                        && PRODUCTS.iter().any(|(sku, _, _)| *sku == product.0)
                        && !self.pending.iter().any(|p| p.receipt == receipt)
                    {
                        self.pending.push_back(Proof { product, receipt });
                    }
                }
                IapEvent::Purchase { outcome, .. } => match outcome {
                    PurchaseOutcome::Cancelled { .. } | PurchaseOutcome::Declined { .. } => {
                        self.purchasing = false;
                        self.ui.message = "No purchase was confirmed.";
                    }
                    _ => {
                        self.ui.message = "Purchase pending or unknown. Use Restore Purchases to check; don't buy it again."
                    }
                },
                IapEvent::PurchasesSynced(result) if self.restore => {
                    self.restore = false;
                    if result.is_ok() {
                        restore_done = true;
                    } else {
                        self.ui.message = "Store restore did not finish. Please retry.";
                    }
                }
                IapEvent::AppTransaction(result) => {
                    self.app_jws = result.ok().map(|proof| proof.jws);
                    self.awaiting_proof = None;
                    proof_done = true;
                }
                IapEvent::ProductsUpdated => {
                    self.ui.prices = store
                        .products()
                        .iter()
                        .filter(|p| {
                            !p.price_label.is_empty()
                                && PRODUCTS.iter().any(|(sku, _, _)| *sku == p.id.0)
                        })
                        .map(|p| (p.id.0.clone(), p.price_label.clone()))
                        .collect();
                }
                IapEvent::ProductsQueryFailed(_) => {
                    self.ui.message = "The store couldn't load prices. Try again."
                }
                _ => {}
            }
        }
        if self.restore || self.verifying {
            return;
        }
        if restore_done && self.pending.is_empty() {
            self.send(Job::Verify(Vec::new(), None, true));
            return;
        }
        if self.pending.is_empty() {
            return;
        }
        if self
            .awaiting_proof
            .is_some_and(|t| t.elapsed() < Duration::from_secs(8))
        {
            return;
        }
        if !proof_done
            && self.awaiting_proof.is_none()
            && self.app_jws.is_none()
            && store.store() == Store::AppStore
            && store.request_app_transaction(false).is_ok()
        {
            self.awaiting_proof = Some(Instant::now());
            return;
        }
        self.awaiting_proof = None;
        let proofs = self.pending.drain(..self.pending.len().min(25)).collect();
        self.verifying = self.send(Job::Verify(proofs, self.app_jws.clone(), restore_done));
    }
}

fn reminders(host: &mut impl NotificationsPort, enabled: bool) -> bool {
    for scheduled in host
        .pending_scheduled()
        .into_iter()
        .filter(|n| n.title == "Tryit")
    {
        let _ = host.cancel_scheduled(scheduled.id);
    }
    if !enabled {
        return false;
    }
    // Keel's portable port schedules one-shots. Keep a rolling 30-day local
    // window (below iOS's 64-notification limit), renewed when the app opens.
    let now = chrono::Local::now();
    use chrono::TimeZone;
    (0..30)
        .filter_map(|n| {
            let local = now
                .date_naive()
                .checked_add_days(chrono::Days::new(n))?
                .and_hms_opt(19, 0, 0)?;
            let fire = chrono::Local.from_local_datetime(&local).earliest()?;
            (fire > now).then_some(fire.timestamp())
        })
        .map(|fire| {
            host.schedule_local("Tryit", "Today's puzzles are ready.", fire)
                .is_ok()
        })
        .fold(false, |any, scheduled| any | scheduled)
}

fn drive(requests: mpsc::Receiver<Job>, replies: mpsc::Sender<Done>) {
    let mut flow = None;
    // A confirmed erasure blocks all account/guest operations until secure
    // storage is actually cleared, even if a Keychain write fails transiently.
    let mut erased = false;
    for job in requests {
        if erased && Identity::clear().is_ok() {
            erased = false;
        }
        let account = || {
            if erased {
                Err(Error::Invalid)
            } else {
                Identity::load()
            }
        };
        let auth = |path, mut body: Value| {
            if account()?.token().is_some() {
                return Err(Error::Invalid);
            }
            if path == "/v1/client/continue/verify" {
                body["flow"] = flow.clone().ok_or(Error::Invalid)?;
            }
            api::call(Host::Auth, "POST", path, Some(body), None, None)
        };
        let reply = match job {
            Job::Load => Done::Loaded(account().map(|id| id.token().is_some())),
            Job::Auth("/v1/client/continue", body) => {
                let result = auth("/v1/client/continue", body).and_then(|v| {
                    v.get("flow")
                        .filter(|v| !v.is_null())
                        .cloned()
                        .ok_or(Error::Invalid)
                });
                flow = result.as_ref().ok().cloned();
                Done::Otp(result.map(|_| ()))
            }
            Job::Auth(path, body) => {
                let result = auth(path, body).and_then(Identity::accept);
                if result.is_ok() {
                    flow = None;
                }
                Done::Auth(result)
            }
            Job::Adopt => Done::Adopt(account().and_then(|_| Identity::adopt())),
            Job::Delete => {
                match account().and_then(|id| api::delete(id.token().ok_or(Error::Invalid)?)) {
                    Ok(()) => {
                        flow = None;
                        let clear = Identity::clear();
                        erased = clear.is_err();
                        Done::Delete(clear, true)
                    }
                    Err(error) => Done::Delete(Err(error), false),
                }
            }
            Job::Clear => {
                let clear = Identity::clear();
                erased = clear.is_err();
                Done::Delete(clear, false)
            }
            Job::IapAccount(sku) => Done::IapAccount(
                sku,
                account()
                    .and_then(|id| {
                        api::call(
                            Host::Game,
                            "GET",
                            "/v1/iap/account",
                            None,
                            Some(id.token().ok_or(Error::Invalid)?),
                            None,
                        )
                    })
                    .and_then(|v| {
                        v["purchaseAccountId"]
                            .as_str()
                            .map(str::to_owned)
                            .ok_or(Error::Invalid)
                    }),
            ),
            Job::Access => Done::Access(account().and_then(|id| access(&id))),
            Job::Verify(proofs, jws, restoring) => {
                let result =
                    account().and_then(|id| verify(&id, &proofs, jws.as_deref(), restoring));
                Done::Verify(proofs, result)
            }
            Job::Daily(n, action) => {
                let mut sync = matches!(action, Daily::Open { .. } | Daily::Finish(_));
                let reply = account().and_then(|mut id| {
                    id.ensure_guest()?;
                    let rpc = |method, request| api::rpc(method, request, id.token(), id.guest());
                    match action {
                        Daily::Open { game, difficulty, day } => {
                            let request = json!({"gameSlug":game,"difficulty":difficulty,"puzzleDate":day});
                            let preview = rpc("PuzzleService/GetDaily", request.clone())?;
                            if preview["hasCompleted"] == true || preview["stub"] == true {
                                return Ok(preview);
                            }
                            // Start also sets the authoritative clock on boards already picked
                            // on the web or opened under Plus. It never resets an existing clock.
                            rpc("PuzzleService/StartDaily", request)
                                .map_err(|error| if error == Error::Offline { Error::UncertainStart } else { error })?
                                .get("daily").cloned().ok_or(Error::Invalid)
                        }
                        Daily::Grade(payload) => rpc("PuzzleService/CheckGuess", payload).and_then(|v| {
                            serde_json::from_str(v["resultJson"].as_str().ok_or(Error::Invalid)?).map_err(|_| Error::Invalid)
                        }),
                        Daily::Finish(payload) => {
                            let lookup = json!({"gameSlug":payload["gameSlug"],"difficulty":payload["difficulty"],"puzzleDate":payload["puzzleDate"]});
                            let result = rpc("PuzzleService/SubmitGuess", payload);
                            if result.as_ref().is_ok_and(|v| v["valid"] == true) || result == Err(Error::Rejected(409)) {
                                // Recover the authoritative elapsed time, including if the previous
                                // response was lost after the server committed the same finish.
                                if let Ok(board) = rpc("PuzzleService/GetDaily", lookup)
                                    && board["hasCompleted"] == true
                                    && let Some(mut accepted) = board.get("completedSession").cloned()
                                {
                                    accepted["valid"] = json!(true);
                                    return Ok(accepted);
                                }
                            }
                            result
                        }
                    }
                });
                sync &= reply.is_ok();
                Done::Daily(n, reply, sync)
            }
            Job::Progress => {
                if let Ok(id) = account() {
                    let rpc = |method, body| api::rpc(method, body, id.token(), id.guest());
                    let games: Vec<_> = crate::practice::Game::ALL
                        .into_iter()
                        .map(|g| g.slug())
                        .collect();
                    let progress =
                        rpc("PuzzleService/GetTodayProgress", json!({"gameSlugs":games})).ok();
                    let known = id.token().is_some() || id.guest().is_some();
                    let streak = if known { read_streak(&id) } else { None };
                    let records = if known {
                        rpc("StatsService/GetUserStats", json!({})).ok()
                    } else {
                        None
                    };
                    Done::Progress {
                        progress,
                        streak,
                        records,
                    }
                } else {
                    Done::Progress {
                        progress: None,
                        streak: None,
                        records: None,
                    }
                }
            }
        };
        if replies.send(reply).is_err() {
            break;
        }
    }
}

fn read_streak(id: &Identity) -> Option<u64> {
    let data = api::rpc(
        "GamificationService/GetStreakInfo",
        json!({}),
        id.token(),
        id.guest(),
    )
    .ok()?;
    data["currentStreak"]
        .as_u64()
        .or_else(|| data["info"]["currentStreak"].as_u64())
}
fn access(id: &Identity) -> Result<bool, Error> {
    verify(id, &[], None, true)
}
fn verify(
    id: &Identity,
    proofs: &[Proof],
    app_jws: Option<&str>,
    restoring: bool,
) -> Result<bool, Error> {
    let token = Some(id.token().ok_or(Error::Invalid)?);
    let mut apple = Vec::new();
    let mut google = Vec::new();
    for proof in proofs {
        proof.receipt.check().map_err(|_| Error::Invalid)?;
        match proof.receipt.store() {
            Some(Store::AppStore) => apple.push(
                json!({"signedTransaction":proof.receipt.data(),"signedAppTransaction":app_jws}),
            ),
            Some(Store::GooglePlay) => google.push(json!({"purchaseToken":proof.receipt.data()})),
            _ => return Err(Error::Invalid),
        }
    }
    let (path, body) = if !restoring && proofs.len() == 1 {
        if let Some(value) = apple.pop() {
            ("/v1/iap/apple/verify", value)
        } else if let Some(value) = google.pop() {
            ("/v1/iap/google/verify", value)
        } else {
            return Err(Error::Invalid);
        }
    } else {
        ("/v1/iap/restore", json!({"apple":apple,"google":google}))
    };
    api::call(Host::Game, "POST", path, Some(body), token, None)?["entitled"]
        .as_bool()
        .ok_or(Error::Invalid)
}
