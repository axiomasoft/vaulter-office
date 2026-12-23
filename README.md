# vaulter-office

Локальный прототип desktop-приложения **Tauri 2 + Vue 3 + Vite + TypeScript** для проверки DT01 (матрица трёх ОС: Linux x64, Windows x64, macOS arm64).

## Структура

- `apps/desktop/ui/` — интерфейс Vue 3 (Vite).
- `apps/desktop/src-tauri/` — нативная оболочка Tauri (Rust).
- `release/platforms.json` — матрица поддерживаемых платформ и полей измерений WebView.
- `tests/installed/smoke.mjs` — автономные smoke-проверки (разбор `file://` URI с пробелом и кириллицей, дедупликация, отказ удалённым URL, валидация `release/platforms.json` и `tauri.conf.json`).

## Проверки

```bash
(cd ../vaulter && npm ci && npm run build)
npm ci
npm run build
cargo check --locked
node tests/installed/smoke.mjs
```

## Ограничения прототипа

Прототип работает на синтетических данных без файловых ассоциаций и без доступа к рабочим данным. Запись пользовательских файлов отключена.
