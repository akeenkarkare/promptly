mod cmds;
mod state;
mod window;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                // Crate-name targets use underscores. Default filter is
                // intentionally tight to keep the dev terminal readable.
                tracing_subscriber::EnvFilter::new(
                    "warn,promptly_core=info,promptly_app_lib=info,promptly_stealth=info",
                )
            }),
        )
        .init();

    // Route whisper.cpp + ggml C-side logs through tracing so they obey our
    // env filter. Without this they print directly to stdout and spam the
    // terminal with model-load details on every startup.
    whisper_rs::install_logging_hooks();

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
            cmds::llm::list_ollama_models,
            cmds::llm::ollama_status,
            cmds::llm::pull_model,
            cmds::llm::set_persona,
            cmds::llm::set_model,
            cmds::llm::get_persona,
            cmds::llm::get_model,
            cmds::llm::llm_ask,
            cmds::llm::llm_cancel,
            cmds::notes::get_notes_status,
            cmds::notes::set_notes_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
