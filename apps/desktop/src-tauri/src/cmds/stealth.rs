use promptly_stealth::StealthCaps;

#[tauri::command]
pub fn get_capabilities() -> StealthCaps {
    promptly_stealth::detect()
}
