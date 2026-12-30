pub mod discovery;
pub mod gmail;
pub mod google;
pub mod imap;
pub mod model;
pub mod store;
pub mod vault;

use futures_util::{stream, StreamExt};
use model::{
    Account, AccountSecurity, AuthType, Encryption, GmailLabel, MessageDetail, MessageFilter,
    MessageSummary, NewAccount, SecurityStatus,
};
use std::{path::Path, sync::Mutex};
use store::Store;

pub struct MailService {
    db: Mutex<Store>,
}

async fn access_secret(account: &Account) -> Result<String, String> {
    let stored = keyring::Entry::new("MailSpace", &account.id)
        .map_err(|_| "Secure credential storage is unavailable.")?
        .get_password()
        .map_err(|_| "Credentials are unavailable. Reconnect this account.")?;
    match account.auth_type {
        AuthType::Password => Ok(stored),
        AuthType::Google => {
            let credential: google::GoogleCredential = serde_json::from_str(&stored)
                .map_err(|_| "Google authorization is unavailable. Sign in again.".to_string())?;
            google::refresh_access_token(&credential).await
        }
    }
}

impl MailService {
    pub fn open(path: &Path) -> Result<Self, String> {
        let key = vault::database_key(path)?;
        Ok(Self {
            db: Mutex::new(Store::open_encrypted(path, &key)?),
        })
    }
    fn db(&self) -> Result<std::sync::MutexGuard<'_, Store>, String> {
        self.db
            .lock()
            .map_err(|_| "Database lock is unavailable.".into())
    }
    pub fn accounts(&self) -> Result<Vec<Account>, String> {
        self.db()?.accounts().map_err(|e| e.to_string())
    }
    pub fn messages(&self, filter: &MessageFilter) -> Result<Vec<MessageSummary>, String> {
        self.db()?.messages(filter).map_err(|e| e.to_string())
    }
    pub fn gmail_labels(&self, account_id: &str) -> Result<Vec<GmailLabel>, String> {
        self.db()?
            .gmail_labels(account_id)
            .map_err(|_| "Could not load Gmail labels.".into())
    }

    pub async fn search_gmail(
        &self,
        account_id: &str,
        query: &str,
        label_id: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<MessageSummary>, String> {
        if query.trim().is_empty() || query.len() > 256 {
            return Err("Enter a Gmail search of up to 256 characters.".into());
        }
        let account = self
            .db()?
            .account(account_id)
            .map_err(|e| e.to_string())?
            .ok_or("Account not found")?;
        if account.auth_type != AuthType::Google
            || account.host != "gmail.googleapis.com"
            || !account.enabled
        {
            return Err("This account cannot search Gmail right now.".into());
        }
        let token = access_secret(&account).await?;
        let provider = gmail::GmailProvider::new()?;
        let ids = provider
            .recent_ids(
                &token,
                (offset + limit).min(500),
                Some(query.trim()),
                label_id,
            )
            .await?;
        let mut requests =
            stream::iter(ids.into_iter().skip(offset).take(limit.min(50)).enumerate())
                .map(|(index, id)| {
                    let provider = &provider;
                    let token = &token;
                    async move { (index, provider.metadata(token, &id).await) }
                })
                .buffer_unordered(4);
        let mut fetched = Vec::new();
        while let Some((index, result)) = requests.next().await {
            if let Some(message) = result? {
                fetched.push((index, message));
            }
        }
        fetched.sort_by_key(|(index, _)| *index);
        let mut db = self.db()?;
        let mut summaries = Vec::new();
        for (_, message) in fetched {
            let mut summary = message.summary(&account.id, &account.email);
            summary.id = db
                .upsert_gmail_message(&summary, &message.id, &message.label_ids)
                .map_err(|e| e.to_string())?;
            summaries.push(summary);
        }
        Ok(summaries)
    }
    pub fn security_status(&self) -> Result<SecurityStatus, String> {
        let db = self.db()?;
        let accounts = db
            .accounts()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|account| AccountSecurity {
                id: account.id,
                email: account.email,
                method: match account.auth_type {
                    AuthType::Password => "Password / app password",
                    AuthType::Google => "Google OAuth2",
                }
                .into(),
            })
            .collect();
        Ok(SecurityStatus {
            database_encrypted: true,
            credential_store: if cfg!(target_os = "windows") {
                "Windows Credential Manager"
            } else if cfg!(target_os = "macos") {
                "macOS Keychain"
            } else {
                "System Secret Service"
            }
            .into(),
            content_cache_enabled: db.content_cache_enabled().map_err(|e| e.to_string())?,
            retention_days: db.retention_days().map_err(|e| e.to_string())?,
            telemetry_enabled: false,
            update_signature_verified: false,
            app_version: env!("CARGO_PKG_VERSION").into(),
            gmail_scope: "https://www.googleapis.com/auth/gmail.readonly".into(),
            accounts,
        })
    }

    pub fn set_cache_policy(&self, enabled: bool, days: u32) -> Result<(), String> {
        self.db()?
            .set_cache_policy(enabled, days)
            .map_err(|e| e.to_string())
    }

    pub fn clear_content_cache(&self, account_id: Option<&str>) -> Result<(), String> {
        self.db()?
            .clear_content_cache(account_id)
            .map_err(|e| e.to_string())
    }

    pub async fn add_account(&self, input: NewAccount) -> Result<Account, String> {
        if !input.email.contains('@')
            || input.host.is_empty()
            || input.port == 0
            || input.password.is_empty()
        {
            return Err("Enter a valid email address, server, port and password.".into());
        }
        let account = Account {
            id: uuid::Uuid::new_v4().to_string(),
            email: input.email.trim().to_string(),
            login_username: input
                .login_username
                .unwrap_or_else(|| input.email.trim().to_string()),
            name: if input.name.trim().is_empty() {
                input.email.clone()
            } else {
                input.name.trim().to_string()
            },
            host: input.host.trim().to_string(),
            port: input.port,
            encryption: input.encryption,
            auth_type: AuthType::Password,
            enabled: true,
            status: "connected".into(),
            last_sync: None,
            unread: 0,
        };
        imap::test_connection(&account, &input.password).await?;
        keyring::Entry::new("MailSpace", &account.id)
            .map_err(|_| "Secure credential storage is unavailable.".to_string())?
            .set_password(&input.password)
            .map_err(|_| "Could not save credentials securely.".to_string())?;
        if let Err(e) = self.db()?.add_account(&account) {
            let _ = keyring::Entry::new("MailSpace", &account.id)
                .and_then(|entry| entry.delete_credential());
            return Err(e.to_string());
        }
        Ok(account)
    }

    pub async fn add_google_account(
        &self,
        email: String,
        credential: google::GoogleCredential,
        access_token: &str,
    ) -> Result<Account, String> {
        if !email.contains('@') {
            return Err("Google did not provide a valid email address.".into());
        }
        let account = Account {
            id: uuid::Uuid::new_v4().to_string(),
            name: email.split('@').next().unwrap_or(&email).to_string(),
            login_username: email.clone(),
            email,
            host: "gmail.googleapis.com".into(),
            port: 443,
            encryption: Encryption::Tls,
            auth_type: AuthType::Google,
            enabled: true,
            status: "connected".into(),
            last_sync: None,
            unread: 0,
        };
        let provider = gmail::GmailProvider::new()?;
        let profile = provider.profile(access_token).await?;
        if !profile.email_address.eq_ignore_ascii_case(&account.email) {
            return Err("The Google account does not match the Gmail account.".into());
        }
        let stored = serde_json::to_string(&credential)
            .map_err(|_| "Could not save Google authorization.")?;
        keyring::Entry::new("MailSpace", &account.id)
            .map_err(|_| "Secure credential storage is unavailable.".to_string())?
            .set_password(&stored)
            .map_err(|_| "Could not save Google authorization securely.".to_string())?;
        if let Err(error) = self.db()?.add_account(&account) {
            let _ = keyring::Entry::new("MailSpace", &account.id)
                .and_then(|entry| entry.delete_credential());
            return Err(error.to_string());
        }
        Ok(account)
    }

    pub async fn sync_account(&self, id: &str, depth: usize) -> Result<usize, String> {
        let account = self
            .db()?
            .account(id)
            .map_err(|e| e.to_string())?
            .ok_or("Account not found")?;
        if !account.enabled {
            return Err("Account is disconnected.".into());
        }
        let password = match access_secret(&account).await {
            Ok(secret) => secret,
            Err(error) => {
                let _ = self.db()?.set_status(id, "error");
                return Err(error);
            }
        };
        if account.auth_type == AuthType::Google && account.host == "gmail.googleapis.com" {
            self.db()?
                .set_status(id, "syncing")
                .map_err(|e| e.to_string())?;
            let result = self.sync_gmail(&account, &password, depth).await;
            if result.is_err() {
                let _ = self.db()?.set_status(id, "error");
            }
            return result;
        }
        let cursor = self.db()?.cursor(id, "INBOX").map_err(|e| e.to_string())?;
        self.db()?
            .set_status(id, "syncing")
            .map_err(|e| e.to_string())?;
        let result = imap::sync_inbox(&account, &password, depth, cursor).await;
        match result {
            Ok((validity, messages)) => {
                let mut db = self.db()?;
                let last_uid = messages.iter().map(|m| m.uid).max().unwrap_or_else(|| {
                    cursor
                        .filter(|(v, _)| *v == validity)
                        .map(|(_, u)| u)
                        .unwrap_or(0)
                });
                if cursor.is_none_or(|(v, _)| v != validity) {
                    db.set_cursor(id, "INBOX", validity, 0)
                        .map_err(|e| e.to_string())?;
                }
                for message in &messages {
                    db.upsert_message(message, validity)
                        .map_err(|e| e.to_string())?;
                }
                db.set_cursor(id, "INBOX", validity, last_uid)
                    .map_err(|e| e.to_string())?;
                db.finish_sync(id).map_err(|e| e.to_string())?;
                Ok(messages.len())
            }
            Err(error) => {
                let _ = self.db()?.set_status(id, "error");
                Err(error)
            }
        }
    }

    async fn sync_gmail(
        &self,
        account: &Account,
        token: &str,
        depth: usize,
    ) -> Result<usize, String> {
        let provider = gmail::GmailProvider::new()?;
        let profile = provider.profile(token).await?;
        if !profile.email_address.eq_ignore_ascii_case(&account.email) {
            return Err("Google authorization belongs to a different Gmail account.".into());
        }
        let labels = provider.labels(token).await?;
        let cursor = self
            .db()?
            .gmail_cursor(&account.id)
            .map_err(|e| e.to_string())?;
        let (ids, removed, history_id) = if let Some(cursor) = cursor {
            match provider.history(token, &cursor).await? {
                Some(delta) => (delta.changed, delta.deleted, delta.history_id),
                None => (
                    provider.recent_ids(token, depth, None, None).await?,
                    Vec::new(),
                    profile.history_id,
                ),
            }
        } else {
            (
                provider.recent_ids(token, depth, None, None).await?,
                Vec::new(),
                profile.history_id,
            )
        };
        let mut fetched = Vec::new();
        let mut requests = stream::iter(ids)
            .map(|id| {
                let provider = &provider;
                async move { provider.metadata(token, &id).await }
            })
            .buffer_unordered(4);
        while let Some(result) = requests.next().await {
            if let Some(message) = result? {
                fetched.push(message);
            }
        }
        let count = fetched.len();
        let mut db = self.db()?;
        for id in removed {
            db.remove_gmail_message(&account.id, &id)
                .map_err(|e| e.to_string())?;
        }
        for message in fetched {
            db.upsert_gmail_message(
                &message.summary(&account.id, &account.email),
                &message.id,
                &message.label_ids,
            )
            .map_err(|e| e.to_string())?;
        }
        db.save_gmail_labels(&account.id, &labels)
            .map_err(|e| e.to_string())?;
        db.set_gmail_cursor(&account.id, &history_id)
            .map_err(|e| e.to_string())?;
        db.finish_sync(&account.id).map_err(|e| e.to_string())?;
        Ok(count)
    }

    async fn raw_message(
        &self,
        account: &Account,
        summary: &MessageSummary,
    ) -> Result<Vec<u8>, String> {
        if let Some(raw) = self
            .db()?
            .cached_content(summary.id)
            .map_err(|e| e.to_string())?
        {
            return Ok(raw);
        }
        let secret = access_secret(account).await?;
        let raw = if account.auth_type == AuthType::Google && account.host == "gmail.googleapis.com"
        {
            let remote_id = self
                .db()?
                .gmail_remote_id(summary.id)
                .map_err(|e| e.to_string())?
                .ok_or("Gmail message ID was not found.")?;
            gmail::GmailProvider::new()?
                .raw(&secret, &remote_id)
                .await?
        } else {
            imap::fetch_raw_message(account, &secret, summary).await?
        };
        self.db()?
            .cache_content(summary.id, &raw)
            .map_err(|_| "Could not save the encrypted message cache.")?;
        Ok(raw)
    }

    pub async fn message_detail(&self, id: i64) -> Result<MessageDetail, String> {
        let summary = self
            .db()?
            .message(id)
            .map_err(|e| e.to_string())?
            .ok_or("Message not found")?;
        let account = self
            .db()?
            .account(&summary.account_id)
            .map_err(|e| e.to_string())?
            .ok_or("Account not found")?;
        let raw = self.raw_message(&account, &summary).await?;
        imap::parse_raw_message(summary, &raw).map(|(detail, _)| detail)
    }

    pub async fn attachment(
        &self,
        id: i64,
        index: usize,
    ) -> Result<(String, String, String), String> {
        let summary = self
            .db()?
            .message(id)
            .map_err(|e| e.to_string())?
            .ok_or("Message not found")?;
        let account = self
            .db()?
            .account(&summary.account_id)
            .map_err(|e| e.to_string())?
            .ok_or("Account not found")?;
        let raw = self.raw_message(&account, &summary).await?;
        let (detail, payloads) = imap::parse_raw_message(summary, &raw)?;
        let attachment = detail
            .attachments
            .get(index)
            .ok_or("Attachment not found")?;
        use base64::Engine;
        Ok((
            attachment.filename.clone(),
            attachment.mime_type.clone(),
            base64::engine::general_purpose::STANDARD.encode(&payloads[index]),
        ))
    }

    pub fn delete_account(&self, id: &str, purge: bool) -> Result<(), String> {
        if !purge {
            return self
                .db()?
                .delete_account(id, false)
                .map_err(|e| e.to_string());
        }
        let db = self.db()?;
        let entry = keyring::Entry::new("MailSpace", id)
            .map_err(|_| "Secure credential storage is unavailable.")?;
        let credential = match entry.get_password() {
            Ok(value) => Some(value),
            Err(keyring::Error::NoEntry) => None,
            Err(_) => return Err("Could not read the account credential for removal.".into()),
        };
        if credential.is_some() {
            entry
                .delete_credential()
                .map_err(|_| "Could not remove the account credential.")?;
        }
        if let Err(error) = db.delete_account(id, true) {
            if let Some(value) = credential {
                entry.set_password(&value).map_err(|_| "Account data could not be removed, and its credential could not be restored. Reconnect this account before continuing.")?;
            }
            return Err(error.to_string());
        }
        Ok(())
    }

    pub async fn revoke_google_account(&self, id: &str, purge: bool) -> Result<(), String> {
        let account = self
            .db()?
            .account(id)
            .map_err(|e| e.to_string())?
            .ok_or("Account not found")?;
        if account.auth_type != AuthType::Google {
            return Err("This account does not use Google OAuth.".into());
        }
        let stored = keyring::Entry::new("MailSpace", id)
            .map_err(|_| "Secure credential storage is unavailable.")?
            .get_password().map_err(|_| "Google authorization is unavailable. Revoke access from your Google account settings.")?;
        let credential: google::GoogleCredential = serde_json::from_str(&stored).map_err(|_| {
            "Google authorization is damaged. Revoke access from your Google account settings."
        })?;
        google::revoke_refresh_token(&credential).await?;
        self.delete_account(id, purge)
    }

    pub async fn reconnect_account(&self, id: &str, password: &str) -> Result<(), String> {
        if password.is_empty() {
            return Err("Enter a password or app password.".into());
        }
        let account = self
            .db()?
            .account(id)
            .map_err(|e| e.to_string())?
            .ok_or("Account not found")?;
        if account.auth_type == AuthType::Google {
            return Err("Use Sign in with Google to reconnect this account.".into());
        }
        imap::test_connection(&account, password).await?;
        keyring::Entry::new("MailSpace", id)
            .map_err(|_| "Secure credential storage is unavailable.")?
            .set_password(password)
            .map_err(|_| "Could not save credentials securely.")?;
        self.db()?.enable_account(id).map_err(|e| e.to_string())
    }

    pub async fn reconnect_google_account(
        &self,
        id: &str,
        email: &str,
        credential: google::GoogleCredential,
        access_token: &str,
    ) -> Result<(), String> {
        let account = self
            .db()?
            .account(id)
            .map_err(|e| e.to_string())?
            .ok_or("Account not found")?;
        if account.auth_type != AuthType::Google || !account.email.eq_ignore_ascii_case(email) {
            return Err("Choose the same Google account to reconnect.".into());
        }
        if account.host != "gmail.googleapis.com" {
            return Err("This development Google IMAP account uses an older permission. Remove it and add it again with Gmail read-only access.".into());
        }
        let profile = gmail::GmailProvider::new()?.profile(access_token).await?;
        if !profile.email_address.eq_ignore_ascii_case(email) {
            return Err("The Google account does not match the Gmail account.".into());
        }
        let stored = serde_json::to_string(&credential)
            .map_err(|_| "Could not save Google authorization.")?;
        keyring::Entry::new("MailSpace", id)
            .map_err(|_| "Secure credential storage is unavailable.".to_string())?
            .set_password(&stored)
            .map_err(|_| "Could not save Google authorization securely.".to_string())?;
        self.db()?.enable_account(id).map_err(|e| e.to_string())
    }

    pub async fn set_message_flag(&self, id: i64, flag: &str, enabled: bool) -> Result<(), String> {
        let summary = self
            .db()?
            .message(id)
            .map_err(|e| e.to_string())?
            .ok_or("Message not found")?;
        let validity = self
            .db()?
            .message_epoch(id)
            .map_err(|e| e.to_string())?
            .ok_or("Message not found")?;
        let account = self
            .db()?
            .account(&summary.account_id)
            .map_err(|e| e.to_string())?
            .ok_or("Account not found")?;
        if !account.enabled {
            return Err("Reconnect this account before editing messages.".into());
        }
        if account.auth_type == AuthType::Google && account.host == "gmail.googleapis.com" {
            return Err("Gmail is connected with read-only access. Changing server flags requires a broader permission.".into());
        }
        let password = access_secret(&account).await?;
        imap::set_flag(&account, &password, &summary, validity, flag, enabled).await?;
        self.db()?
            .set_message_flag(id, flag, enabled)
            .map_err(|e| e.to_string())
    }
}
