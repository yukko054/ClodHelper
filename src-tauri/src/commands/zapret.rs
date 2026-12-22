//! Обход блокировок YouTube и Discord (zapret-discord-youtube): команды окна.
//!
//! Проверка и запуск - в `zapret.rs`. Здесь только тонкие обёртки Tauri:
//! статус и настройки короткие (их можно в пуле потоков), запуск и остановка
//! ждут окно прав администратора и процесс winws2.exe - только в
//! spawn_blocking, чтобы не держать главный поток окна.

use crate::zapret::ZapretStatus;

/// Состояние раздела: папка, стратегии, запущен ли winws2.exe.
#[tauri::command(async)]
pub fn zapret_status() -> ZapretStatus {
    crate::zapret::status()
}

/// Выбрать папку zapret-discord-youtube (None - забыть папку).
#[tauri::command(async)]
pub fn zapret_set_dir(path: Option<String>) -> Result<ZapretStatus, String> {
    crate::zapret::set_dir(path)
}

/// Выбрать стратегию general*.bat из папки.
#[tauri::command(async)]
pub fn zapret_set_strategy(name: String) -> Result<ZapretStatus, String> {
    crate::zapret::set_strategy(name)
}

/// Запустить выбранную стратегию (одно окно UAC).
#[tauri::command]
pub async fn zapret_start() -> Result<ZapretStatus, String> {
    tokio::task::spawn_blocking(crate::zapret::start)
        .await
        .map_err(|e| format!("Внутренняя ошибка: {e}"))?
}

/// Остановить winws2.exe (одно окно UAC).
#[tauri::command]
pub async fn zapret_stop() -> Result<ZapretStatus, String> {
    tokio::task::spawn_blocking(crate::zapret::stop)
        .await
        .map_err(|e| format!("Внутренняя ошибка: {e}"))?
}

/// Подобрать рабочую стратегию перебором (одно окно прав администратора).
/// Пока идёт тест, zapret_status отдаёт testing и test_progress.
#[tauri::command]
pub async fn zapret_pick() -> Result<ZapretStatus, String> {
    tokio::task::spawn_blocking(crate::zapret::pick_best)
        .await
        .map_err(|e| format!("Внутренняя ошибка: {e}"))?
}
