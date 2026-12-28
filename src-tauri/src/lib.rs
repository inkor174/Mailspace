use mailspace_core::{
    discovery::{DiscoveryResult, MailServerDiscovery},
    google::{self, GoogleCredential},
    model::{Account, MessageDetail, MessageFilter, MessageSummary, NewAccount},
    MailService,
};
use std::{collections::HashMap, time::Duration};
use tauri::Manager;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::{oneshot, Mutex},
};
use url::Url;
struct AppState(MailService, MailServerDiscovery, Mutex<HashMap<String, oneshot::Sender<()>>>);

#[tauri::command]
fn google_oauth_available() -> bool {
    option_env!("MAILSPACE_GOOGLE_CLIENT_ID")
        .is_some_and(|id| !id.trim().is_empty())
}

#[tauri::command]
async fn discover_provider(
    email: String,
    request_id: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<Option<DiscoveryResult>, String> {
    let domain = email
        .trim()
        .rsplit_once('@')
        .map(|(_, domain)| domain.to_ascii_lowercase())
        .ok_or("Enter a valid email address.")?;
    if let Some(id) = request_id {
        let (sender, receiver) = oneshot::channel();
        state.2.lock().await.insert(id.clone(), sender);
        let result = tokio::select! {
            result = state.1.discover(&domain) => result,
            _ = receiver => Err("Discovery cancelled.".into()),
        };
        state.2.lock().await.remove(&id);
        result
    } else {
        state.1.discover(&domain).await
    }
}

#[tauri::command]
async fn cancel_discovery(request_id: String, state: tauri::State<'_, AppState>) -> Result<(), String> {
    if let Some(sender) = state.2.lock().await.remove(&request_id) {
        let _ = sender.send(());
    }
    Ok(())
}

#[tauri::command]
async fn clear_discovery_cache(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.1.clear_cache().await;
    Ok(())
}

async fn google_authorization() -> Result<(String, String, GoogleCredential), String> {
    let client_id = option_env!("MAILSPACE_GOOGLE_CLIENT_ID")
        .unwrap_or("")
        .trim();
    if client_id.is_empty() {
        return Err("Google sign-in is not configured in this MailSpace build.".into());
    }
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|_| "Could not start the local Google sign-in callback.".to_string())?;
    let port = listener
        .local_addr()
        .map_err(|_| "Could not read the local callback address.")?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}/oauth2callback");
    let verifier = google::nonce();
    let state = google::nonce();
    let url = google::authorization_url(
        client_id,
        &redirect_uri,
        &state,
        &google::challenge(&verifier),
    );
    webbrowser::open(&url)
        .map_err(|_| "Could not open the system browser for Google sign-in.".to_string())?;

    let code = tokio::time::timeout(Duration::from_secs(180), async {
        loop {
            let (mut stream, _) = listener.accept().await.map_err(|_| "Google sign-in callback failed.")?;
            let mut request = [0u8; 8192];
            let size = stream.read(&mut request).await.map_err(|_| "Google sign-in callback failed.")?;
            let line = String::from_utf8_lossy(&request[..size]);
            let path = line.lines().next().and_then(|line| line.strip_prefix("GET "))
                .and_then(|line| line.split_whitespace().next());
            let callback = path.and_then(|path| Url::parse(&format!("http://127.0.0.1:{port}{path}")).ok());
            let valid = callback.as_ref().is_some_and(|url| url.path() == "/oauth2callback" &&
                url.query_pairs().any(|(key, value)| key == "state" && value == state));
            if !valid {
                let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                continue;
            }
            let callback = callback.expect("validated callback");
            let parameters = callback.query_pairs().collect::<std::collections::HashMap<_, _>>();
            let code = parameters.get("code").map(|value| value.to_string());
            let error = parameters.get("error").map(|value| value.to_string());
            let body = if code.is_some() { "Google sign-in returned to MailSpace. You can close this tab." }
                else { "Google sign-in was cancelled. You can close this tab." };
            let response = format!("HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
            let _ = stream.write_all(response.as_bytes()).await;
            if let Some(error) = error { return Err(format!("Google sign-in was not completed: {error}")); }
            return code.ok_or_else(|| "Google did not return an authorization code.".into());
        }
    }).await.map_err(|_| "Google sign-in timed out. Try again.".to_string())??;

    let (access_token, credential) =
        google::exchange_code(client_id, &code, &verifier, &redirect_uri).await?;
    let email = google::authorized_email(&access_token).await?;
    Ok((email, access_token, credential))
}

#[tauri::command]
async fn accounts(state: tauri::State<'_, AppState>) -> Result<Vec<Account>, String> {
    state.0.accounts()
}
#[tauri::command]
async fn messages(
    filter: MessageFilter,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<MessageSummary>, String> {
    state.0.messages(&filter)
}
#[tauri::command]
async fn add_account(
    input: NewAccount,
    state: tauri::State<'_, AppState>,
) -> Result<Account, String> {
    state.0.add_account(input).await
}
#[tauri::command]
async fn add_google_account(state: tauri::State<'_, AppState>) -> Result<Account, String> {
    let (email, access_token, credential) = google_authorization().await?;
    state
        .0
        .add_google_account(email, credential, &access_token)
        .await
}
#[tauri::command]
async fn reconnect_google_account(
    id: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let (email, access_token, credential) = google_authorization().await?;
    state
        .0
        .reconnect_google_account(&id, &email, credential, &access_token)
        .await
}
#[tauri::command]
async fn sync_account(
    id: String,
    depth: usize,
    state: tauri::State<'_, AppState>,
) -> Result<usize, String> {
    state.0.sync_account(&id, depth).await
}
#[tauri::command]
async fn message_detail(
    id: i64,
    state: tauri::State<'_, AppState>,
) -> Result<MessageDetail, String> {
    state.0.message_detail(id).await
}
#[tauri::command]
async fn attachment(
    id: i64,
    index: usize,
    state: tauri::State<'_, AppState>,
) -> Result<(String, String, String), String> {
    state.0.attachment(id, index).await
}
#[tauri::command]
async fn delete_account(
    id: String,
    purge: bool,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    state.0.delete_account(&id, purge)
}
#[tauri::command]
async fn reconnect_account(
    id: String,
    password: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    state.0.reconnect_account(&id, &password).await
}
#[tauri::command]
async fn set_message_flag(
    id: i64,
    flag: String,
    enabled: bool,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    state.0.set_message_flag(id, &flag, enabled).await
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let path = app.path().app_data_dir()?;
            std::fs::create_dir_all(&path)?;
            let service =
                MailService::open(&path.join("mailspace.db")).map_err(std::io::Error::other)?;
            app.manage(AppState(service, MailServerDiscovery::default(), Mutex::new(HashMap::new())));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            accounts,
            messages,
            add_account,
            discover_provider,
            cancel_discovery,
            clear_discovery_cache,
            google_oauth_available,
            add_google_account,
            reconnect_google_account,
            sync_account,
            message_detail,
            attachment,
            delete_account,
            reconnect_account,
            set_message_flag
        ])
        .run(tauri::generate_context!())
        .expect("MailSpace failed to start");
}
