//! The native client sends credentials only to their bound origins. In
//! particular, an HTTP redirect must never forward an Auth or guest token.
use serde_json::{Value, json};
use std::io::Read;
use std::time::Duration;

const AUTH: &str = "https://api.sylphx.com";
const GAME: &str = "https://tryit.fun";
const AGENT: &str = "TryitNative/1 (fun.tryit.app)";
pub const PUBLISHABLE: Option<&str> = option_env!("TRYIT_AUTH_PUBLISHABLE_KEY");
pub const CALLBACK: &str = "fun.tryit.app:/oauth2redirect";
const MAX_BODY: u64 = 512 * 1024;

#[derive(Clone, Copy)]
pub enum Host {
    Auth,
    Game,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    Offline,
    UncertainStart,
    Rejected(u16),
    Invalid,
}

pub fn call(
    host: Host,
    method: &str,
    path: &str,
    body: Option<Value>,
    bearer: Option<&str>,
    guest: Option<&str>,
) -> Result<Value, Error> {
    let request = request(host, method, path, body, bearer, guest)?;
    let agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_millis(1500)))
        .timeout_global(Some(Duration::from_secs(8)))
        .build()
        .new_agent();
    let mut response = agent.run(request).map_err(|_| Error::Offline)?;
    let status = response.status().as_u16();
    if !response.status().is_success() {
        return Err(Error::Rejected(status));
    }
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_BODY + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Offline)?;
    if bytes.len() as u64 > MAX_BODY {
        return Err(Error::Invalid);
    }
    if bytes.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)
}

fn request(
    host: Host,
    method: &str,
    path: &str,
    body: Option<Value>,
    bearer: Option<&str>,
    guest: Option<&str>,
) -> Result<ureq::http::Request<Vec<u8>>, Error> {
    let (origin, bearer, guest) = match host {
        Host::Auth => (
            AUTH,
            PUBLISHABLE
                .filter(|key| key.starts_with("sylphx_pk_"))
                .ok_or(Error::Invalid)
                .map(Some)?,
            None,
        ),
        Host::Game => (GAME, bearer, guest),
    };
    if !path.starts_with('/') || path.starts_with("//") {
        return Err(Error::Invalid);
    }
    let mut request = ureq::http::Request::builder()
        .method(method)
        .uri(format!("{origin}{path}"))
        .header("User-Agent", AGENT)
        .header("Accept", "application/json");
    if let Some(token) = bearer {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    if let Some(token) = guest {
        request = request.header("X-Tryit-Guest-Token", token);
    }
    if path.starts_with("/puzzled.v1.") {
        request = request.header("Connect-Protocol-Version", "1");
    }
    if body.is_some() {
        request = request.header("Content-Type", "application/json");
    }
    request
        .body(body.map_or_else(Vec::new, |body| body.to_string().into_bytes()))
        .map_err(|_| Error::Invalid)
}

pub fn session(value: &Value) -> Result<&str, Error> {
    value["session"]["token"]
        .as_str()
        .filter(|s| s.starts_with("identity_org_session_"))
        .ok_or(Error::Invalid)
}

pub fn delete(token: &str) -> Result<(), Error> {
    delete_via(token, call)
}

fn delete_via(
    token: &str,
    transport: impl FnOnce(
        Host,
        &str,
        &str,
        Option<Value>,
        Option<&str>,
        Option<&str>,
    ) -> Result<Value, Error>,
) -> Result<(), Error> {
    if !token.starts_with("identity_org_session_") {
        return Err(Error::Invalid);
    }
    let body = transport(
        Host::Game,
        "DELETE",
        "/v1/account",
        Some(json!({"confirm":"DELETE"})),
        Some(token),
        None,
    )?;
    if body["playerDataErased"] == true && body["identityDeletionAccepted"] == true {
        Ok(())
    } else {
        Err(Error::Invalid)
    }
}

pub fn rpc(
    method: &str,
    body: Value,
    token: Option<&str>,
    guest: Option<&str>,
) -> Result<Value, Error> {
    call(
        Host::Game,
        "POST",
        &format!("/puzzled.v1.{method}"),
        Some(body),
        token,
        guest,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmed_deletion_is_a_bearer_only_delete_and_requires_both_receipts() -> Result<(), Error>
    {
        let token = "identity_org_session_fixture";
        let transport = |host: Host,
                         method: &str,
                         path: &str,
                         body: Option<Value>,
                         bearer: Option<&str>,
                         guest: Option<&str>| {
            let request = request(host, method, path, body, bearer, guest)?;
            assert_eq!(request.method(), "DELETE");
            assert_eq!(request.uri(), "https://tryit.fun/v1/account");
            assert_eq!(
                request.headers()["authorization"],
                "Bearer identity_org_session_fixture"
            );
            for key in ["origin", "cookie", "sec-fetch-site", "x-tryit-guest-token"] {
                assert!(!request.headers().contains_key(key));
            }
            assert_eq!(request.body(), br#"{"confirm":"DELETE"}"#);
            Ok(json!({"playerDataErased":true,"identityDeletionAccepted":true}))
        };
        delete_via(token, transport)?;
        assert_eq!(
            delete_via(token, |_, _, _, _, _, _| Ok(
                json!({"playerDataErased":true})
            )),
            Err(Error::Invalid)
        );
        assert_eq!(
            delete_via(token, |_, _, _, _, _, _| Err(Error::Rejected(409))),
            Err(Error::Rejected(409))
        );
        assert_eq!(
            delete_via("guest_fixture", |_, _, _, _, _, _| panic!(
                "a guest must not reach deletion"
            )),
            Err(Error::Invalid)
        );
        Ok(())
    }
}
