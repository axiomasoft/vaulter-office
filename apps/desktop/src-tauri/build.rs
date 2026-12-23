fn main() {
    // Unit tests and local debug builds do not ship a PostgreSQL distribution.
    // Release builds still require the real resource tree declared in tauri.conf.json.
    if std::env::var("PROFILE").as_deref() == Ok("debug")
        && !std::path::Path::new("resources/postgres").exists()
        && std::env::var_os("TAURI_CONFIG").is_none()
    {
        std::env::set_var("TAURI_CONFIG", r#"{"bundle":{"resources":[]}}"#);
        println!(
            "cargo:rustc-env=TAURI_CONFIG={}",
            std::env::var("TAURI_CONFIG").unwrap()
        );
    }
    tauri_build::build();
}
