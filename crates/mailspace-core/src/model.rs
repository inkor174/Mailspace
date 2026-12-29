use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub email: String,
    pub login_username: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub encryption: Encryption,
    pub auth_type: AuthType,
    pub enabled: bool,
    pub status: String,
    pub last_sync: Option<String>,
    pub unread: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Encryption {
    Tls,
    Starttls,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthType {
    Password,
    Google,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAccount {
    pub email: String,
    #[serde(default)]
    pub login_username: Option<String>,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub encryption: Encryption,
    pub password: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageSummary {
    pub id: i64,
    pub account_id: String,
    pub account_email: String,
    pub mailbox: String,
    pub uid: u32,
    pub sender: String,
    pub subject: String,
    pub snippet: String,
    pub date: String,
    pub is_read: bool,
    pub has_attachments: bool,
    pub flagged: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub index: usize,
    pub filename: String,
    pub mime_type: String,
    pub size: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageDetail {
    pub summary: MessageSummary,
    pub from: String,
    pub to: String,
    pub text: String,
    pub html: Option<String>,
    pub attachments: Vec<Attachment>,
    pub headers: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageFilter {
    pub account_id: Option<String>,
    pub label_id: Option<String>,
    pub unread_only: bool,
    pub attachments_only: bool,
    pub flagged_only: bool,
    pub query: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailLabel {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityStatus {
    pub database_encrypted: bool,
    pub credential_store: String,
    pub content_cache_enabled: bool,
    pub retention_days: u32,
    pub telemetry_enabled: bool,
    pub update_signature_verified: bool,
    pub app_version: String,
    pub gmail_scope: String,
    pub accounts: Vec<AccountSecurity>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSecurity {
    pub id: String,
    pub email: String,
    pub method: String,
}
