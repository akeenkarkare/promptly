mod cmds;
mod state;
mod window;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                // Use crate-name targets (with underscores). The plan's
                // "promptly=debug" was wrong — there is no `promptly` crate.
                tracing_subscriber::EnvFilter::new(
                    "warn,promptly_core=debug,promptly_app_lib=debug,promptly_stealth=debug,ort=warn",
                )
            }),
        )
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .manage(state::AppState::default())
        .setup(|app| {
            window::configure_overlay_for_app(&app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            cmds::stealth::get_capabilities,
            cmds::audio::list_input_devices,
            cmds::audio::get_model_status,
            cmds::audio::ensure_model,
            cmds::audio::start_capture,
            cmds::audio::stop_capture,
            cmds::audio::capture_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
