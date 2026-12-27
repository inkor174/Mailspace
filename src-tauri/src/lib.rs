use mailspace_core::{
    model::{Account, MessageDetail, MessageFilter, MessageSummary, NewAccount},
    MailService,
};
use tauri::Manager;
struct AppState(MailService);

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
            app.manage(AppState(service));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            accounts,
            messages,
            add_account,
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
