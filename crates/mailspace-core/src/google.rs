use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use jsonwebtoken::{decode, decode_header, jwk::JwkSet, Algorithm, DecodingKey, Validation};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use url::Url;

const SCOPE: &str = "https://www.googleapis.com/auth/gmail.readonly openid email";
const GMAIL_READONLY_SCOPE: &str = "https://www.googleapis.com/auth/gmail.readonly";

fn client_secret() -> &'static str {
    option_env!("MAILSPACE_GOOGLE_CLIENT_SECRET")
        .unwrap_or("")
        .trim()
}

pub fn client_secret_configured() -> bool {
    !client_secret().is_empty()
}

pub fn has_gmail_readonly_scope(scopes: &str) -> bool {
    scopes
        .split_whitespace()
        .any(|scope| scope == GMAIL_READONLY_SCOPE)
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GoogleCredential {
    pub client_id: String,
    pub refresh_token: String,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    id_token: Option<String>,
    scope: Option<String>,
}

#[derive(Deserialize)]
struct TokenErrorResponse {
    error: String,
}

async fn token_error(response: reqwest::Response, refresh: bool) -> String {
    let code = response
        .json::<TokenErrorResponse>()
        .await
        .ok()
        .map(|error| error.error);
    match code.as_deref() {
        Some("invalid_grant") if refresh => "Google authorization expired or was revoked. Reauthorize this account.".into(),
        Some("invalid_grant") => "Google authorization code expired or was rejected. Start sign-in again.".into(),
        Some("invalid_client") => "Google rejected this Desktop OAuth client. Check the client configuration.".into(),
        Some("invalid_request") => "Google rejected the token request. Update MailSpace and try again.".into(),
        _ => "Google did not authorize MailSpace. Check the OAuth client configuration and try again.".into(),
    }
}

#[derive(Deserialize)]
struct IdentityClaims {
    email: String,
    email_verified: bool,
    nonce: String,
    iss: String,
    aud: String,
    exp: usize,
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| "Could not initialize a secure connection to Google.".into())
}

pub fn nonce() -> String {
    let mut bytes = [0u8; 32];
    bytes[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    bytes[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

pub fn authorization_url(
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    challenge: &str,
    oidc_nonce: &str,
    login_hint: Option<&str>,
) -> String {
    let mut url =
        Url::parse("https://accounts.google.com/o/oauth2/v2/auth").expect("valid Google URL");
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPE)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "select_account consent")
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state)
        .append_pair("nonce", oidc_nonce);
    if let Some(email) = login_hint {
        url.query_pairs_mut().append_pair("login_hint", email);
    }
    url.into()
}

pub async fn exchange_code(
    client_id: &str,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
    oidc_nonce: &str,
) -> Result<(String, String, GoogleCredential), String> {
    if !client_secret_configured() {
        return Err("Google sign-in is not configured in this MailSpace build.".into());
    }
    let response = http_client()?
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("client_id", client_id),
            ("client_secret", client_secret()),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", redirect_uri),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
        .map_err(|_| "Could not reach Google's token service.".to_string())?;
    if !response.status().is_success() {
        return Err(token_error(response, false).await);
    }
    let tokens: TokenResponse = response
        .json()
        .await
        .map_err(|_| "Google returned an invalid token response.".to_string())?;
    if !tokens
        .scope
        .as_deref()
        .is_some_and(has_gmail_readonly_scope)
    {
        return Err("Gmail read permission was not granted. Allow MailSpace to read Gmail on Google's consent screen and try again.".into());
    }
    let refresh_token = tokens
        .refresh_token
        .ok_or("Google did not provide an offline refresh token. Try signing in again.")?;
    let id_token = tokens
        .id_token
        .ok_or("Google did not return an ID token.")?;
    let email = verify_identity(&id_token, client_id, oidc_nonce).await?;
    Ok((
        email,
        tokens.access_token,
        GoogleCredential {
            client_id: client_id.into(),
            refresh_token,
        },
    ))
}

async fn verify_identity(
    token: &str,
    client_id: &str,
    expected_nonce: &str,
) -> Result<String, String> {
    let header = decode_header(token).map_err(|_| "Google returned an invalid ID token.")?;
    if header.alg != Algorithm::RS256 {
        return Err("Google returned an unsupported ID token signature.".into());
    }
    let key_id = header.kid.ok_or("Google ID token has no key ID.")?;
    let response = http_client()?
        .get("https://www.googleapis.com/oauth2/v3/certs")
        .send()
        .await
        .map_err(|_| "Could not verify the Google ID token.")?;
    if !response.status().is_success() {
        return Err("Could not verify the Google ID token.".into());
    }
    let keys: JwkSet = response
        .json()
        .await
        .map_err(|_| "Google returned invalid signing keys.")?;
    let jwk = keys
        .find(&key_id)
        .ok_or("Google ID token signing key was not found.")?;
    let key = DecodingKey::from_jwk(jwk).map_err(|_| "Google ID token key is invalid.")?;
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_audience(&[client_id]);
    validation.set_issuer(&["accounts.google.com", "https://accounts.google.com"]);
    let claims = decode::<IdentityClaims>(token, &key, &validation)
        .map_err(|_| "Google ID token verification failed.")?
        .claims;
    if claims.nonce != expected_nonce || !claims.email_verified || !claims.email.contains('@') {
        return Err("Google account identity did not match this sign-in request.".into());
    }
    Ok(claims.email)
}

pub async fn refresh_access_token(credential: &GoogleCredential) -> Result<String, String> {
    if !client_secret_configured() {
        return Err("Google sign-in is not configured in this MailSpace build.".into());
    }
    let response = http_client()?
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("client_id", credential.client_id.as_str()),
            ("client_secret", client_secret()),
            ("refresh_token", credential.refresh_token.as_str()),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await
        .map_err(|_| {
            "Could not refresh Google authorization. Check your connection.".to_string()
        })?;
    if !response.status().is_success() {
        return Err(token_error(response, true).await);
    }
    let tokens: TokenResponse = response
        .json()
        .await
        .map_err(|_| "Google returned an invalid token response.".to_string())?;
    if tokens
        .scope
        .as_deref()
        .is_some_and(|scope| !has_gmail_readonly_scope(scope))
    {
        return Err(
            "Gmail read permission is no longer available. Reauthorize this account.".into(),
        );
    }
    Ok(tokens.access_token)
}

pub async fn revoke_refresh_token(credential: &GoogleCredential) -> Result<(), String> {
    let response = http_client()?
        .post("https://oauth2.googleapis.com/revoke")
        .form(&[("token", credential.refresh_token.as_str())])
        .send()
        .await
        .map_err(|_| "Could not reach Google's revocation service.")?;
    if response.status().is_success() {
        Ok(())
    } else {
        Err("Google did not confirm revocation. Check your connection and try again.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorization_uses_pkce_and_loopback() {
        let verifier = nonce();
        assert!(verifier.len() >= 43);
        let url = Url::parse(&authorization_url(
            "client",
            "http://127.0.0.1:1234",
            "state",
            &challenge(&verifier),
            "oidc-nonce",
            Some("name@example.com"),
        ))
        .unwrap();
        let query = url
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(query.get("code_challenge_method").unwrap(), "S256");
        assert_eq!(query.get("state").unwrap(), "state");
        assert_eq!(query.get("scope").unwrap(), SCOPE);
        assert_eq!(query.get("nonce").unwrap(), "oidc-nonce");
    }

    #[test]
    fn requires_exact_gmail_read_scope() {
        assert!(has_gmail_readonly_scope(
            "openid https://www.googleapis.com/auth/gmail.readonly email"
        ));
        assert!(!has_gmail_readonly_scope(
            "openid email https://www.googleapis.com/auth/gmail.readonly.extra"
        ));
    }
}
