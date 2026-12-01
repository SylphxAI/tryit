use crate::api::{self, Error, Host};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use platform::{OsSecretStore, SecretBytes, SecretClass, SecretKey, SecretStorePort};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn key(account: &str) -> SecretKey {
    SecretKey {
        service: "fun.tryit.app".into(),
        account: account.into(),
        class: SecretClass::Device,
    }
}

pub struct Identity {
    pub session: Option<SecretBytes>,
    pub guest: Option<SecretBytes>,
}
impl Identity {
    pub fn load() -> Result<Self, Error> {
        let mut store = OsSecretStore::new();
        let session = pollster::block_on(store.get(&key("session"))).map_err(|_| Error::Invalid)?;
        let guest = pollster::block_on(store.get(&key("guest"))).map_err(|_| Error::Invalid)?;
        if session.as_ref().is_some_and(|s| {
            s.expose_str()
                .is_none_or(|s| !s.starts_with("identity_org_session_"))
        }) || guest
            .as_ref()
            .is_some_and(|g| g.expose_str().is_none_or(str::is_empty))
        {
            return Err(Error::Invalid);
        }
        Ok(Self { session, guest })
    }
    pub fn token(&self) -> Option<&str> {
        self.session.as_ref().and_then(SecretBytes::expose_str)
    }
    pub fn guest(&self) -> Option<&str> {
        self.guest.as_ref().and_then(SecretBytes::expose_str)
    }
    pub fn ensure_guest(&mut self) -> Result<(), Error> {
        if self.token().is_none() && self.guest().is_none() {
            let response = api::call(
                Host::Game,
                "POST",
                "/v1/guest/native-session",
                Some(json!({})),
                None,
                None,
            )?;
            let token = response["guestToken"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or(Error::Invalid)?;
            let bytes = SecretBytes::from(token);
            pollster::block_on(OsSecretStore::new().set(&key("guest"), &bytes))
                .map_err(|_| Error::Invalid)?;
            self.guest = Some(bytes);
        }
        Ok(())
    }
    pub fn accept(value: Value) -> Result<bool, Error> {
        let user = api::session(&value)?;
        let previous = Self::load()?;
        if previous.token().is_some() {
            return Err(Error::Invalid);
        }
        // Persist the session first: a lost response after guest adoption must
        // not strand a player without either credential.
        pollster::block_on(OsSecretStore::new().set(&key("session"), &SecretBytes::from(user)))
            .map_err(|_| Error::Invalid)?;
        Ok(Self::adopt().is_ok())
    }
    pub fn adopt() -> Result<(), Error> {
        let identity = Self::load()?;
        if let (Some(user), Some(guest)) = (identity.token(), identity.guest()) {
            let adoption = api::call(
                Host::Game,
                "POST",
                "/v1/guest/adopt",
                None,
                Some(user),
                Some(guest),
            );
            // Contract: duplicate adoption is a no-op, not another write.
            if !matches!(&adoption, Ok(response) if response["adopted"] == true)
                && adoption != Err(Error::Rejected(409))
            {
                return Err(adoption.err().unwrap_or(Error::Invalid));
            }
            pollster::block_on(OsSecretStore::new().delete(&key("guest")))
                .map_err(|_| Error::Invalid)?;
        }
        Ok(())
    }
    pub fn clear() -> Result<(), Error> {
        let mut store = OsSecretStore::new();
        let session = pollster::block_on(store.delete(&key("session")));
        let guest = pollster::block_on(store.delete(&key("guest")));
        session.and(guest).map(|_| ()).map_err(|_| Error::Invalid)
    }
}

pub fn random() -> Result<String, Error> {
    let bytes = commerce::oidc::os_random().ok_or(Error::Invalid)?;
    Ok(URL_SAFE_NO_PAD.encode(&bytes[..32]))
}

pub struct Browser {
    verifier: String,
    state: String,
    expires: std::time::Instant,
}
impl Browser {
    pub fn start(provider: &str) -> Result<(Self, String), Error> {
        if !matches!(provider, "apple" | "google") {
            return Err(Error::Invalid);
        }
        let key = api::PUBLISHABLE.ok_or(Error::Invalid)?;
        let verifier = random()?;
        let state = random()?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url = url::Url::parse(&format!(
            "https://api.sylphx.com/v1/client/oauth/{provider}/start"
        ))
        .map_err(|_| Error::Invalid)?;
        url.query_pairs_mut().extend_pairs([
            ("client_id", key),
            ("redirect_uri", api::CALLBACK),
            ("session_mode", "browser"),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("state", state.as_str()),
        ]);
        Ok((
            Self {
                verifier,
                state,
                expires: std::time::Instant::now() + std::time::Duration::from_secs(600),
            },
            url.into(),
        ))
    }
    pub fn ticket(self, incoming: &str) -> Result<Value, Error> {
        if std::time::Instant::now() >= self.expires {
            return Err(Error::Invalid);
        }
        let callback = incoming
            .strip_prefix(api::CALLBACK)
            .and_then(|v| v.strip_prefix('?'))
            .ok_or(Error::Invalid)?;
        let pairs: Vec<_> = url::form_urlencoded::parse(callback.as_bytes()).collect();
        let one = |key| {
            let mut found = pairs.iter().filter(|(k, _)| k == key);
            let value = found.next().map(|(_, v)| v.as_ref());
            if found.next().is_some() { None } else { value }
        };
        if one("state") != Some(self.state.as_str()) || one("error").is_some() {
            return Err(Error::Invalid);
        }
        let ticket = one("ticket")
            .filter(|s| !s.is_empty())
            .ok_or(Error::Invalid)?;
        Ok(json!({"ticket":ticket,"code_verifier":self.verifier}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_callback_rejects_wrong_state_duplicate_ticket_and_wrong_target() -> Result<(), Error>
    {
        fn flow() -> Browser {
            Browser {
                verifier: "test-verifier".into(),
                state: "test-state".into(),
                expires: std::time::Instant::now() + std::time::Duration::from_secs(60),
            }
        }
        for suffix in [
            "?ticket=abc&state=wrong",
            "?ticket=abc&ticket=def&state=test-state",
            "x?ticket=abc&state=test-state",
            "?ticket=abc&state=test-state&state=test-state",
        ] {
            assert_eq!(
                flow().ticket(&format!("{}{suffix}", api::CALLBACK)),
                Err(Error::Invalid)
            );
        }
        let body = flow().ticket(&format!("{}?ticket=abc&state=test-state", api::CALLBACK))?;
        assert_eq!(
            body,
            json!({"ticket":"abc","code_verifier":"test-verifier"})
        );
        Ok(())
    }
}
