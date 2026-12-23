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
        if arg.is_empty() || arg.starts_with("//") || arg.starts_with(r"\\") {
            continue;
        }
        let path = match tauri::Url::parse(arg) {
            Ok(url) if url.scheme() == "file" && url.host_str().is_none() => {
                let Ok(path) = url.to_file_path() else {
                    continue;
                };
                path
            }
            Ok(_) if !std::path::Path::new(arg).is_absolute() => continue,
            _ => std::path::PathBuf::from(arg),
        };
        let Some(path) = path.to_str() else { continue };
        if path.starts_with("//") || path.starts_with(r"\\") {
            continue;
        }
        if seen.insert(path.to_owned()) {
            out.push(path.to_owned());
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

struct LaunchNames(Vec<String>);

#[tauri::command]
#[allow(non_snake_case)]
fn sessionDescribe(
    window: tauri::Window,
    names: tauri::State<'_, LaunchNames>,
) -> Result<Vec<String>, String> {
    if window.label() != "main" {
        return Err("wrong_window".into());
    }
    Ok(names.0.clone())
}

fn main() {
    let targets = filter_launch_targets(&std::env::args().skip(1).collect::<Vec<_>>());
    let names = targets
        .iter()
        .filter_map(|path| std::path::Path::new(path).file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    tauri::Builder::default()
        .manage(LaunchNames(names))
        .manage(commands::AppState::default())
        .invoke_handler(tauri::generate_handler![sessionDescribe])
        .run(tauri::generate_context!())
        .expect("failed to run vaulter-office");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_remote_and_active_schemes() {
        let args = [
            "--debug",
            "https://example.org/test",
            "file://server/share",
            "data:text/html,1",
            "ws://localhost",
            "javascript:alert(1)",
            "//host/share",
            r"\\server\share",
            "notes.md",
        ];
        assert_eq!(filter_launch_targets(&args.map(String::from)), ["notes.md"]);
    }

    #[test]
    fn deduplicates_local_uris_and_names() {
        let file = std::env::temp_dir().join("отчёт за май.docx");
        let uri = tauri::Url::from_file_path(&file).unwrap();
        let name = file.to_str().unwrap().to_owned();
        assert_eq!(
            filter_launch_targets(&[uri.to_string(), name.clone()]),
            [name]
        );
    }
}
