pub mod imap;
pub mod model;
pub mod store;

use model::{Account, MessageDetail, MessageFilter, MessageSummary, NewAccount};
use std::{path::Path, sync::Mutex};
use store::Store;

pub struct MailService {
    db: Mutex<Store>,
}

impl MailService {
    pub fn open(path: &Path) -> Result<Self, String> {
        Ok(Self {
            db: Mutex::new(Store::open(path).map_err(|e| e.to_string())?),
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
            name: if input.name.trim().is_empty() {
                input.email.clone()
            } else {
                input.name.trim().to_string()
            },
            host: input.host.trim().to_string(),
            port: input.port,
            encryption: input.encryption,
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

    pub async fn sync_account(&self, id: &str, depth: usize) -> Result<usize, String> {
        let account = self
            .db()?
            .account(id)
            .map_err(|e| e.to_string())?
            .ok_or("Account not found")?;
        if !account.enabled {
            return Err("Account is disconnected.".into());
        }
        let password = keyring::Entry::new("MailSpace", id)
            .map_err(|_| "Secure credential storage is unavailable.")?
            .get_password()
            .map_err(|_| "Credentials are unavailable. Reconnect this account.")?;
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
        let password = keyring::Entry::new("MailSpace", &account.id)
            .map_err(|_| "Secure credential storage is unavailable.")?
            .get_password()
            .map_err(|_| "Credentials are unavailable.")?;
        let (detail, _) = imap::fetch_message(&account, &password, summary).await?;
        Ok(detail)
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
        let password = keyring::Entry::new("MailSpace", &account.id)
            .map_err(|_| "Secure credential storage is unavailable.")?
            .get_password()
            .map_err(|_| "Credentials are unavailable.")?;
        let (detail, payloads) = imap::fetch_message(&account, &password, summary).await?;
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
        self.db()?
            .delete_account(id, purge)
            .map_err(|e| e.to_string())?;
        let _ = keyring::Entry::new("MailSpace", id).and_then(|entry| entry.delete_credential());
        Ok(())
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
        imap::test_connection(&account, password).await?;
        keyring::Entry::new("MailSpace", id)
            .map_err(|_| "Secure credential storage is unavailable.")?
            .set_password(password)
            .map_err(|_| "Could not save credentials securely.")?;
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
        let password = keyring::Entry::new("MailSpace", &account.id)
            .map_err(|_| "Secure credential storage is unavailable.")?
            .get_password()
            .map_err(|_| "Credentials are unavailable.")?;
        imap::set_flag(&account, &password, &summary, validity, flag, enabled).await?;
        self.db()?
            .set_message_flag(id, flag, enabled)
            .map_err(|e| e.to_string())
    }
}
