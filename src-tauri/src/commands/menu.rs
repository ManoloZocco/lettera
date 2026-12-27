use serde::Deserialize;
use tauri::{AppHandle, Runtime};

#[derive(Debug, Deserialize)]
pub struct MenuEnabledUpdate {
    pub id: String,
    pub enabled: bool,
}

#[tauri::command]
pub fn update_menu_enabled<R: Runtime>(
    app: AppHandle<R>,
    updates: Vec<MenuEnabledUpdate>,
) -> Result<(), String> {
    crate::menu::apply_enabled_updates(&app, &updates).map_err(|e| e.to_string())
}

/// The page says if it asks about what is not saved when Quit is chosen.
#[tauri::command]
pub fn guard_quit(is_guarded: bool) {
    crate::menu::set_quit_guarded(is_guarded);
}
