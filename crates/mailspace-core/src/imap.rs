use crate::model::{Account, Attachment, AuthType, Encryption, MessageDetail, MessageSummary};
use async_imap::{Authenticator, Client, Session};
use futures_util::TryStreamExt;
use mailparse::MailHeaderMap;
use tokio::net::TcpStream;
use tokio_native_tls::TlsConnector;

type ImapSession = Session<tokio_native_tls::TlsStream<TcpStream>>;

fn network_error(_: impl std::fmt::Display) -> String {
    "IMAP connection or command failed. Check the server, port, encryption and credentials.".into()
}

fn auth_error(error: impl std::fmt::Display) -> String {
    let detail = error.to_string().to_ascii_lowercase();
    if detail.contains("imap disabled") || detail.contains("imap access is disabled") {
        "IMAP is disabled for this account. Enable IMAP in your provider settings.".into()
    } else if detail.contains("app password") || detail.contains("application-specific password") {
        "This provider requires an app password. Create one in your account security settings."
            .into()
    } else if detail.contains("oauth") || detail.contains("modern authentication") {
        "This provider requires OAuth2 sign-in. Password authentication is unavailable.".into()
    } else if detail.contains("too many")
        || detail.contains("rate limit")
        || detail.contains("temporarily blocked")
    {
        "The provider is limiting sign-in attempts. Wait before trying again.".into()
    } else {
        "Authentication failed. Check the password or use an app password if your provider requires one.".into()
    }
}

fn safe_filename(name: &str, index: usize) -> String {
    let basename = name.rsplit(['/', '\\']).next().unwrap_or("");
    let clean = basename
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .take(180)
        .collect::<String>();
    let clean = clean.trim_matches(['.', ' ']).to_string();
    let stem = clean.split('.').next().unwrap_or("").to_ascii_uppercase();
    if clean.is_empty() {
        format!("attachment-{index}")
    } else if matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        format!("_{clean}")
    } else {
        clean
    }
}

async fn client(
    account: &Account,
) -> Result<Client<tokio_native_tls::TlsStream<TcpStream>>, String> {
    let addresses = crate::discovery::public_addresses(&account.host, account.port).await;
    if addresses.is_empty() {
        return Err("The IMAP server has no public address or could not be resolved.".into());
    }
    let mut connected = None;
    for address in addresses {
        if let Ok(Ok(stream)) = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            TcpStream::connect(address),
        )
        .await
        {
            connected = Some(stream);
            break;
        }
    }
    let tcp = connected.ok_or("The IMAP server is unavailable or timed out.")?;
    let tls = TlsConnector::from(native_tls::TlsConnector::new().map_err(network_error)?);
    match account.encryption {
        Encryption::Tls => {
            let stream = tokio::time::timeout(
                std::time::Duration::from_secs(10),
                tls.connect(&account.host, tcp),
            )
            .await
            .map_err(|_| "TLS handshake timed out.".to_string())?
            .map_err(|_| {
                "TLS certificate or handshake failed. Check the server name and certificate."
                    .to_string()
            })?;
            let mut client = Client::new(stream);
            client
                .read_response()
                .await
                .map_err(network_error)?
                .ok_or_else(|| network_error("no greeting"))?;
            Ok(client)
        }
        Encryption::Starttls => {
            let mut plain = Client::new(tcp);
            plain
                .read_response()
                .await
                .map_err(network_error)?
                .ok_or_else(|| network_error("no greeting"))?;
            plain
                .run_command_and_check_ok("STARTTLS", None)
                .await
                .map_err(network_error)?;
            let stream = tokio::time::timeout(
                std::time::Duration::from_secs(10),
                tls.connect(&account.host, plain.into_inner()),
            )
            .await
            .map_err(|_| "TLS handshake timed out.".to_string())?
            .map_err(|_| {
                "TLS certificate or handshake failed. Check the server name and certificate."
                    .to_string()
            })?;
            Ok(Client::new(stream))
        }
    }
}

struct Xoauth2 {
    response: Vec<u8>,
    sent: bool,
}

impl Authenticator for Xoauth2 {
    type Response = Vec<u8>;
    fn process(&mut self, _: &[u8]) -> Self::Response {
        if self.sent {
            Vec::new()
        } else {
            self.sent = true;
            self.response.clone()
        }
    }
}

pub async fn connect(account: &Account, secret: &str) -> Result<ImapSession, String> {
    let client = client(account).await?;
    match account.auth_type {
        AuthType::Password => client
            .login(&account.login_username, secret)
            .await
            .map_err(|(error, _)| auth_error(error)),
        AuthType::Google => client
            .authenticate(
                "XOAUTH2",
                Xoauth2 {
                    response: format!(
                        "user={}\x01auth=Bearer {}\x01\x01",
                        account.login_username, secret
                    )
                    .into_bytes(),
                    sent: false,
                },
            )
            .await
            .map_err(|_| "Google authorization failed. Sign in with Google again.".to_string()),
    }
}

pub async fn test_connection(account: &Account, password: &str) -> Result<(), String> {
    let mut session = connect(account, password).await?;
    session.logout().await.map_err(network_error)
}

pub async fn sync_inbox(
    account: &Account,
    password: &str,
    depth: usize,
    cursor: Option<(u32, u32)>,
) -> Result<(u32, Vec<MessageSummary>), String> {
    let mut session = connect(account, password).await?;
    let mailbox = session.select("INBOX").await.map_err(network_error)?;
    let validity = mailbox
        .uid_validity
        .ok_or_else(|| "The server did not provide UIDVALIDITY.".to_string())?;
    let same_epoch = cursor.is_some_and(|(v, _)| v == validity);
    let query = if same_epoch {
        format!("UID {}:*", cursor.unwrap().1.saturating_add(1))
    } else {
        "ALL".into()
    };
    let mut uids: Vec<u32> = session
        .uid_search(query)
        .await
        .map_err(network_error)?
        .into_iter()
        .filter(|uid| !same_epoch || *uid > cursor.unwrap().1)
        .collect();
    uids.sort_unstable();
    let chosen = if same_epoch {
        uids
    } else {
        uids.into_iter()
            .rev()
            .take(depth.min(1000))
            .collect::<Vec<_>>()
    };
    if chosen.is_empty() {
        let _ = session.logout().await;
        return Ok((validity, Vec::new()));
    }
    let uid_set = chosen
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let stream = session
        .uid_fetch(uid_set, "(UID FLAGS BODY.PEEK[HEADER])")
        .await
        .map_err(network_error)?;
    let fetched = stream
        .try_collect::<Vec<_>>()
        .await
        .map_err(network_error)?;
    let mut messages = Vec::new();
    for item in fetched {
        let Some(uid) = item.uid else { continue };
        let Some(header) = item.header() else {
            continue;
        };
        let (headers, _) = mailparse::parse_headers(header).map_err(network_error)?;
        let sender = headers.get_first_value("From").unwrap_or_default();
        let subject = headers.get_first_value("Subject").unwrap_or_default();
        let has_attachments = headers
            .get_first_value("Content-Type")
            .is_some_and(|value| value.to_ascii_lowercase().contains("multipart/mixed"));
        let date = headers
            .get_first_value("Date")
            .and_then(|d| mailparse::dateparse(&d).ok())
            .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
            .map(|d| d.to_rfc3339())
            .unwrap_or_default();
        let flags = item.flags().map(|f| format!("{f:?}")).collect::<Vec<_>>();
        messages.push(MessageSummary {
            id: 0,
            account_id: account.id.clone(),
            account_email: account.email.clone(),
            mailbox: "INBOX".into(),
            uid,
            sender,
            subject,
            snippet: String::new(),
            date,
            is_read: flags.iter().any(|f| f.contains("Seen")),
            flagged: flags.iter().any(|f| f.contains("Flagged")),
            has_attachments,
        });
    }
    let _ = session.logout().await;
    Ok((validity, messages))
}

pub async fn fetch_message(
    account: &Account,
    password: &str,
    summary: MessageSummary,
) -> Result<(MessageDetail, Vec<Vec<u8>>), String> {
    let mut session = connect(account, password).await?;
    session
        .select(&summary.mailbox)
        .await
        .map_err(network_error)?;
    let stream = session
        .uid_fetch(summary.uid.to_string(), "BODY.PEEK[]")
        .await
        .map_err(network_error)?;
    let fetched = stream
        .try_collect::<Vec<_>>()
        .await
        .map_err(network_error)?;
    let raw = fetched
        .first()
        .and_then(|f| f.body())
        .ok_or_else(|| "Message is no longer available on the server.".to_string())?;
    if raw.len() > 20 * 1024 * 1024 {
        return Err("This message exceeds MailSpace's 20 MB safe viewing limit.".into());
    }
    let parsed = mailparse::parse_mail(raw).map_err(network_error)?;
    let mut text = String::new();
    let mut html = None;
    let mut attachments = Vec::new();
    let mut payloads = Vec::new();
    fn walk(
        part: &mailparse::ParsedMail,
        text: &mut String,
        html: &mut Option<String>,
        attachments: &mut Vec<Attachment>,
        payloads: &mut Vec<Vec<u8>>,
        depth: usize,
        count: &mut usize,
    ) -> Result<(), String> {
        *count += 1;
        if depth > 32 || *count > 200 {
            return Err("This message has too many nested MIME parts to display safely.".into());
        }
        if !part.subparts.is_empty() {
            for child in &part.subparts {
                walk(child, text, html, attachments, payloads, depth + 1, count)?;
            }
            return Ok(());
        }
        let disposition = part.get_content_disposition();
        let filename = disposition
            .params
            .get("filename")
            .cloned()
            .or_else(|| part.ctype.params.get("name").cloned());
        if filename.is_some() || disposition.disposition == mailparse::DispositionType::Attachment {
            let bytes = part.get_body_raw().unwrap_or_default();
            let index = attachments.len();
            attachments.push(Attachment {
                index,
                filename: safe_filename(&filename.unwrap_or_default(), index),
                mime_type: part.ctype.mimetype.clone(),
                size: bytes.len(),
            });
            payloads.push(bytes);
        } else if part.ctype.mimetype.eq_ignore_ascii_case("text/plain") && text.is_empty() {
            *text = part.get_body().unwrap_or_default();
        } else if part.ctype.mimetype.eq_ignore_ascii_case("text/html") && html.is_none() {
            *html = part.get_body().ok();
        }
        Ok(())
    }
    let mut part_count = 0;
    walk(
        &parsed,
        &mut text,
        &mut html,
        &mut attachments,
        &mut payloads,
        0,
        &mut part_count,
    )?;
    let detail = MessageDetail {
        summary,
        from: parsed.headers.get_first_value("From").unwrap_or_default(),
        to: parsed.headers.get_first_value("To").unwrap_or_default(),
        text,
        html,
        attachments,
        headers: String::from_utf8_lossy(parsed.get_headers().get_raw_bytes()).into_owned(),
    };
    let _ = session.logout().await;
    Ok((detail, payloads))
}

pub async fn fetch_raw_message(
    account: &Account,
    secret: &str,
    summary: &MessageSummary,
) -> Result<Vec<u8>, String> {
    let mut session = connect(account, secret).await?;
    session
        .select(&summary.mailbox)
        .await
        .map_err(network_error)?;
    let stream = session
        .uid_fetch(summary.uid.to_string(), "BODY.PEEK[]")
        .await
        .map_err(network_error)?;
    let fetched = stream
        .try_collect::<Vec<_>>()
        .await
        .map_err(network_error)?;
    let raw = fetched
        .first()
        .and_then(|item| item.body())
        .ok_or_else(|| "Message is no longer available on the server.".to_string())?;
    if raw.len() > 20 * 1024 * 1024 {
        return Err("This message exceeds MailSpace's 20 MB safe viewing limit.".into());
    }
    let bytes = raw.to_vec();
    let _ = session.logout().await;
    Ok(bytes)
}

pub fn parse_raw_message(
    summary: MessageSummary,
    raw: &[u8],
) -> Result<(MessageDetail, Vec<Vec<u8>>), String> {
    if raw.len() > 20 * 1024 * 1024 {
        return Err("This message exceeds MailSpace's 20 MB safe viewing limit.".into());
    }
    let parsed = mailparse::parse_mail(raw).map_err(network_error)?;
    let mut text = String::new();
    let mut html = None;
    let mut attachments = Vec::new();
    let mut payloads = Vec::new();
    fn walk(
        part: &mailparse::ParsedMail,
        depth: usize,
        count: &mut usize,
        text: &mut String,
        html: &mut Option<String>,
        attachments: &mut Vec<Attachment>,
        payloads: &mut Vec<Vec<u8>>,
    ) -> Result<(), String> {
        *count += 1;
        if depth > 32 || *count > 200 {
            return Err("This message has too many nested MIME parts to display safely.".into());
        }
        if !part.subparts.is_empty() {
            for child in &part.subparts {
                walk(child, depth + 1, count, text, html, attachments, payloads)?;
            }
            return Ok(());
        }
        let disposition = part.get_content_disposition();
        let filename = disposition
            .params
            .get("filename")
            .cloned()
            .or_else(|| part.ctype.params.get("name").cloned());
        if filename.is_some() || disposition.disposition == mailparse::DispositionType::Attachment {
            let bytes = part.get_body_raw().unwrap_or_default();
            let index = attachments.len();
            attachments.push(Attachment {
                index,
                filename: safe_filename(&filename.unwrap_or_default(), index),
                mime_type: part.ctype.mimetype.clone(),
                size: bytes.len(),
            });
            payloads.push(bytes);
        } else if part.ctype.mimetype.eq_ignore_ascii_case("text/plain") && text.is_empty() {
            *text = part.get_body().unwrap_or_default();
        } else if part.ctype.mimetype.eq_ignore_ascii_case("text/html") && html.is_none() {
            *html = part.get_body().ok();
        }
        Ok(())
    }
    let mut count = 0;
    walk(
        &parsed,
        0,
        &mut count,
        &mut text,
        &mut html,
        &mut attachments,
        &mut payloads,
    )?;
    Ok((
        MessageDetail {
            summary,
            from: parsed.headers.get_first_value("From").unwrap_or_default(),
            to: parsed.headers.get_first_value("To").unwrap_or_default(),
            text,
            html,
            attachments,
            headers: String::from_utf8_lossy(parsed.get_headers().get_raw_bytes()).into_owned(),
        },
        payloads,
    ))
}

pub async fn set_flag(
    account: &Account,
    password: &str,
    summary: &MessageSummary,
    expected_validity: u32,
    flag: &str,
    enabled: bool,
) -> Result<(), String> {
    let wire_flag = match flag {
        "seen" => "\\Seen",
        "flagged" => "\\Flagged",
        _ => return Err("Unsupported message flag.".into()),
    };
    let mut session = connect(account, password).await?;
    let mailbox = session
        .select(&summary.mailbox)
        .await
        .map_err(network_error)?;
    if mailbox.uid_validity != Some(expected_validity) {
        return Err(
            "The mailbox changed on the server. Sync it before editing this message.".into(),
        );
    }
    let operation = if enabled {
        "+FLAGS.SILENT"
    } else {
        "-FLAGS.SILENT"
    };
    let query = format!("{operation} ({wire_flag})");
    let stream = session
        .uid_store(summary.uid.to_string(), query)
        .await
        .map_err(network_error)?;
    let _: Vec<_> = stream.try_collect().await.map_err(network_error)?;
    let _ = session.logout().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{auth_error, safe_filename};
    #[test]
    fn classifies_authentication_errors_without_exposing_server_text() {
        assert!(auth_error("NO IMAP access is disabled").contains("IMAP is disabled"));
        assert!(auth_error("Application-specific password required").contains("app password"));
        assert!(auth_error("Too many connections").contains("limiting"));
        assert!(!auth_error("user@example.com secret123 invalid").contains("secret123"));
    }
    #[test]
    fn strips_path_and_control_characters_from_attachment_names() {
        assert_eq!(safe_filename("../private\\report\n.pdf", 0), "report.pdf");
        assert_eq!(safe_filename("..", 2), "attachment-2");
        assert_eq!(safe_filename("CON.txt", 1), "_CON.txt");
    }
}
