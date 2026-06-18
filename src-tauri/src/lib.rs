mod commands;
mod db;

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            greet,
            commands::scan_game_dir,
            commands::check_or_create_mod_dir,
            commands::scan_save_dir,
            commands::get_base_steam_save_dir,
            commands::scan_downloaded_mods,
            commands::import_mod_to_library,
            commands::get_mods_list,
            commands::activate_mods,
            commands::deactivate_mods,
            commands::hard_delete_mods,
            commands::handle_drag_drop,
            commands::factory_reset,
            commands::backup_vanilla_saves,
            commands::sync_vanilla_to_modded,
            commands::open_in_explorer,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
