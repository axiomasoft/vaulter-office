#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

pub mod commands;

/// Разбирает аргументы запуска и возвращает только локальные пути / `file://` URI,
/// отбрасывая флаги и удалённые URL.
pub fn filter_launch_targets(args: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for arg in args {
        if arg.starts_with('-') {
            continue;
        }
        let lower = arg.to_ascii_lowercase();
        if lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("ftp://")
            || lower.starts_with("javascript:")
        {
            continue;
        }
        if seen.insert(arg.clone()) {
            out.push(arg.clone());
        }
    }
    out
}

/// Возвращает режим открытия профиля для указанных версий схемы.
pub fn validate_profile_upgrade_mode(
    binary_schema_max_write: u32,
    profile_schema: u32,
) -> &'static str {
    if profile_schema > binary_schema_max_write {
        "read-only-blocked"
    } else {
        "read-write"
    }
}

fn main() {
    let _launch_targets = filter_launch_targets(&std::env::args().skip(1).collect::<Vec<_>>());
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("failed to run vaulter-office");
}
