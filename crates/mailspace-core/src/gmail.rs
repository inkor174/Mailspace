use crate::model::{GmailLabel, MessageSummary};
use base64::{
    engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
    Engine,
};
use futures_util::StreamExt;
use reqwest::{Client, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::{collections::HashSet, time::Duration};

const MAX_METADATA: usize = 256 * 1024;
const MAX_MESSAGE: usize = 30 * 1024 * 1024;

#[derive(Clone)]
pub struct GmailProvider {
    client: Client,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub email_address: String,
    pub history_id: String,
}

#[derive(Deserialize)]
pub struct MessageRef {
    pub id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MessageList {
    #[serde(default)]
    messages: Vec<MessageRef>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LabelList {
    #[serde(default)]
    labels: Vec<LabelInfo>,
}

#[derive(Deserialize)]
struct LabelInfo {
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryList {
    #[serde(default)]
    history: Vec<HistoryEntry>,
    history_id: String,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryEntry {
    #[serde(default)]
    messages_added: Vec<HistoryMessage>,
    #[serde(default)]
    messages_deleted: Vec<HistoryMessage>,
    #[serde(default)]
    labels_added: Vec<HistoryMessage>,
    #[serde(default)]
    labels_removed: Vec<HistoryMessage>,
}

#[derive(Deserialize)]
struct HistoryMessage {
    message: MessageRef,
}

pub struct HistoryDelta {
    pub changed: Vec<String>,
    pub deleted: Vec<String>,
    pub history_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailMessage {
    pub id: String,
    #[serde(default)]
    pub snippet: String,
    #[serde(default)]
    pub label_ids: Vec<String>,
    pub internal_date: Option<String>,
    pub payload: Option<GmailPayload>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailPayload {
    #[serde(default)]
    pub headers: Vec<GmailHeader>,
    #[serde(default)]
    pub parts: Vec<GmailPayload>,
    #[serde(default)]
    pub filename: String,
}

#[derive(Deserialize)]
pub struct GmailHeader {
    pub name: String,
    pub value: String,
}

#[derive(Deserialize)]
struct RawMessage {
    raw: String,
}

impl GmailProvider {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            client: Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(20))
                .build()
                .map_err(|_| "Could not initialize a secure Gmail connection.")?,
        })
    }

    async fn get<T: DeserializeOwned>(
        &self,
        token: &str,
        path: &str,
        query: &[(&str, &str)],
        limit: usize,
    ) -> Result<T, (u16, String)> {
        let mut url = Url::parse(&format!(
            "https://gmail.googleapis.com/gmail/v1/users/me/{path}"
        ))
        .map_err(|_| (0, "Invalid Gmail API request.".to_string()))?;
        url.query_pairs_mut().extend_pairs(query.iter().copied());
        for attempt in 0..3 {
            let response = self
                .client
                .get(url.clone())
                .bearer_auth(token)
                .send()
                .await
                .map_err(|_| {
                    (
                        0,
                        "Could not reach Gmail securely. Check your connection.".to_string(),
                    )
                })?;
            let status = response.status();
            if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
                if attempt < 2 {
                    tokio::time::sleep(Duration::from_millis(300 * 2u64.pow(attempt))).await;
                    continue;
                }
            }
            if !status.is_success() {
                return Err((status.as_u16(), status_message(status)));
            }
            if response
                .content_length()
                .is_some_and(|size| size > limit as u64)
            {
                return Err((
                    0,
                    "Gmail returned a message that exceeds MailSpace's safe size limit.".into(),
                ));
            }
            let mut data = Vec::new();
            let mut stream = response.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let chunk =
                    chunk.map_err(|_| (0, "Gmail response was interrupted.".to_string()))?;
                if data.len() + chunk.len() > limit {
                    return Err((
                        0,
                        "Gmail returned a message that exceeds MailSpace's safe size limit.".into(),
                    ));
                }
                data.extend_from_slice(&chunk);
            }
            return serde_json::from_slice(&data)
                .map_err(|_| (0, "Gmail returned invalid message data.".into()));
        }
        Err((0, "Gmail request failed.".into()))
    }

    pub async fn profile(&self, token: &str) -> Result<Profile, String> {
        self.get(token, "profile", &[], MAX_METADATA)
            .await
            .map_err(|(_, message)| message)
    }

    pub async fn labels(&self, token: &str) -> Result<Vec<GmailLabel>, String> {
        let response: LabelList = self
            .get(token, "labels", &[], MAX_METADATA)
            .await
            .map_err(|(_, message)| message)?;
        Ok(response
            .labels
            .into_iter()
            .map(|label| GmailLabel {
                id: label.id,
                name: label.name,
            })
            .collect())
    }

    pub async fn recent_ids(
        &self,
        token: &str,
        depth: usize,
        search: Option<&str>,
        label_id: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let mut ids = Vec::new();
        let mut page = None::<String>;
        let depth = depth.clamp(1, 500);
        while ids.len() < depth {
            let remaining = (depth - ids.len()).min(100).to_string();
            let mut query = vec![("maxResults", remaining.as_str())];
            if let Some(search) = search {
                query.push(("q", search));
            }
            if let Some(label_id) = label_id {
                query.push(("labelIds", label_id));
            }
            if let Some(ref token) = page {
                query.push(("pageToken", token));
            }
            let response: MessageList = self
                .get(token, "messages", &query, MAX_METADATA)
                .await
                .map_err(|(_, message)| message)?;
            ids.extend(
                response
                    .messages
                    .into_iter()
                    .map(|item| item.id)
                    .filter(|id| valid_message_id(id)),
            );
            page = response.next_page_token;
            if page.is_none() {
                break;
            }
        }
        ids.truncate(depth);
        Ok(ids)
    }

    pub async fn history(&self, token: &str, start: &str) -> Result<Option<HistoryDelta>, String> {
        if !start.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err("Invalid Gmail history cursor.".into());
        }
        let mut changed = HashSet::new();
        let mut deleted = HashSet::new();
        let mut page = None::<String>;
        let mut latest = String::new();
        for _ in 0..20 {
            let mut query = vec![("startHistoryId", start), ("maxResults", "500")];
            if let Some(ref token) = page {
                query.push(("pageToken", token));
            }
            let response: HistoryList = match self.get(token, "history", &query, MAX_METADATA).await
            {
                Ok(response) => response,
                Err((404, _)) => return Ok(None),
                Err((_, message)) => return Err(message),
            };
            latest = response.history_id;
            for entry in response.history {
                for item in entry
                    .messages_added
                    .into_iter()
                    .chain(entry.labels_added)
                    .chain(entry.labels_removed)
                {
                    if valid_message_id(&item.message.id) {
                        changed.insert(item.message.id);
                    }
                }
                for item in entry.messages_deleted {
                    if valid_message_id(&item.message.id) {
                        deleted.insert(item.message.id);
                    }
                }
            }
            page = response.next_page_token;
            if page.is_none() {
                changed.retain(|id| !deleted.contains(id));
                return Ok(Some(HistoryDelta {
                    changed: changed.into_iter().collect(),
                    deleted: deleted.into_iter().collect(),
                    history_id: latest,
                }));
            }
        }
        Err("Gmail has too many changes to sync at once. Run sync again later.".into())
    }

    pub async fn metadata(&self, token: &str, id: &str) -> Result<Option<GmailMessage>, String> {
        if !valid_message_id(id) {
            return Err("Invalid Gmail message ID.".into());
        }
        match self
            .get(
                token,
                &format!("messages/{id}"),
                &[
                    ("format", "metadata"),
                    ("metadataHeaders", "From"),
                    ("metadataHeaders", "Subject"),
                    ("metadataHeaders", "Date"),
                    ("metadataHeaders", "Content-Type"),
                ],
                MAX_METADATA,
            )
            .await
        {
            Ok(message) => Ok(Some(message)),
            Err((404, _)) => Ok(None),
            Err((_, message)) => Err(message),
        }
    }

    pub async fn raw(&self, token: &str, id: &str) -> Result<Vec<u8>, String> {
        if !valid_message_id(id) {
            return Err("Invalid Gmail message ID.".into());
        }
        let response: RawMessage = self
            .get(
                token,
                &format!("messages/{id}"),
                &[("format", "raw")],
                MAX_MESSAGE,
            )
            .await
            .map_err(|(_, message)| message)?;
        let data = URL_SAFE_NO_PAD
            .decode(response.raw.as_bytes())
            .or_else(|_| URL_SAFE.decode(response.raw.as_bytes()))
            .map_err(|_| "Gmail returned invalid MIME data.")?;
        if data.len() > 20 * 1024 * 1024 {
            return Err("This message exceeds MailSpace's 20 MB safe viewing limit.".into());
        }
        Ok(data)
    }
}

fn valid_message_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn status_message(status: StatusCode) -> String {
    match status.as_u16() {
        401 => "Google authorization expired or was revoked. Sign in with Google again.".into(),
        403 => "Gmail access was denied by Google or your Workspace administrator.".into(),
        404 => "The Gmail message is no longer available.".into(),
        429 => "Gmail is limiting requests. Try again later.".into(),
        _ => "Gmail is temporarily unavailable.".into(),
    }
}

impl GmailMessage {
    pub fn summary(&self, account_id: &str, account_email: &str) -> MessageSummary {
        let labels = &self.label_ids;
        let header = |name: &str| {
            self.payload
                .as_ref()
                .and_then(|payload| {
                    payload
                        .headers
                        .iter()
                        .find(|header| header.name.eq_ignore_ascii_case(name))
                        .map(|header| header.value.clone())
                })
                .unwrap_or_default()
        };
        let has_attachments = self
            .payload
            .as_ref()
            .is_some_and(|payload| payload.has_attachment(0));
        let date = self
            .internal_date
            .as_deref()
            .and_then(|value| value.parse::<i64>().ok())
            .and_then(chrono::DateTime::<chrono::Utc>::from_timestamp_millis)
            .map(|value| value.to_rfc3339())
            .unwrap_or_default();
        MessageSummary {
            id: 0,
            account_id: account_id.into(),
            account_email: account_email.into(),
            mailbox: if labels.iter().any(|label| label == "INBOX") {
                "INBOX"
            } else {
                "GMAIL"
            }
            .into(),
            uid: 0,
            sender: header("From"),
            subject: header("Subject"),
            snippet: self.snippet.clone(),
            date,
            is_read: !labels.iter().any(|label| label == "UNREAD"),
            flagged: labels.iter().any(|label| label == "STARRED"),
            has_attachments,
        }
    }
}

impl GmailPayload {
    fn has_attachment(&self, depth: usize) -> bool {
        depth <= 32
            && (!self.filename.is_empty()
                || self.parts.iter().any(|part| part.has_attachment(depth + 1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_labels_without_duplicating_a_message() {
        let message: GmailMessage = serde_json::from_str(r#"{"id":"abc123","labelIds":["INBOX","STARRED","Label_1"],"snippet":"short","internalDate":"1760000000000","payload":{"headers":[{"name":"From","value":"Alice"},{"name":"Subject","value":"Hi"}],"parts":[{"filename":"report.pdf"}]}}"#).unwrap();
        let summary = message.summary("a", "a@example.com");
        assert_eq!(summary.mailbox, "INBOX");
        assert!(summary.flagged && summary.has_attachments);
        assert_eq!(summary.subject, "Hi");
    }
}
