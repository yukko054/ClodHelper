// На macOS/Linux раздел выключен: код живёт для Windows и тестов на любой ОС.
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

//! Обход блокировок YouTube и Discord через zapret-discord-youtube (Flowseal,
//! Windows): запуск выбранной стратегии `general*.bat` с правами
//! администратора и остановка `winws2.exe`.
//!
//! Файлы zapret программа не хранит: человек скачивает архив с GitHub и
//! указывает распакованную папку. Так стратегии и списки обновляются вместе с
//! проектом Flowseal, а в нашу сборку не попадают бинарники WinDivert.
//!
//! Перед запуском адреса прокси из пула (IPv4 и IPv6) дописываются в
//! `lists/ipset-exclude-user.txt` отдельным блоком: zapret не фильтрует
//! соединения моста с прокси, даже если прокси слушает 443 или 8443.

use std::net::{IpAddr, ToSocketAddrs};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Стратегия по умолчанию, если человек не выбирал.
const DEFAULT_STRATEGY: &str = "general.bat";
/// Метки блока адресов прокси в `lists/ipset-exclude-user.txt`.
const EXCLUDE_BEGIN: &str = "# Clod Helper: прокси — не обходить (начало)";
const EXCLUDE_END: &str = "# Clod Helper: прокси — не обходить (конец)";

/// Состояние раздела для интерфейса.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZapretStatus {
    /// Обход блокировок работает только в Windows (WinDivert).
    pub supported: bool,
    /// Выбранная папка zapret (или None).
    pub dir: Option<String>,
    /// В папке есть bin\winws2.exe и хотя бы одна стратегия general*.bat.
    pub available: bool,
    /// Стратегии папки в порядке показа.
    pub strategies: Vec<String>,
    /// Выбранная стратегия (или стратегия по умолчанию, или первая).
    pub strategy: Option<String>,
    /// Процесс winws2.exe сейчас запущен.
    pub running: bool,
    /// Что не так с папкой - короткий текст для человека.
    pub problem: Option<String>,
}

/// Есть ли в папке бинарь zapret (bin\winws2.exe).
pub fn has_winws(dir: &Path) -> bool {
    dir.join("bin").join("winws2.exe").is_file()
}

/// Стратегии папки: файлы general*.bat в корне, general.bat первым,
/// остальные - в естественном порядке (ALT2 раньше ALT10).
pub fn strategies_in(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let lower = name.to_ascii_lowercase();
            (lower.starts_with("general") && lower.ends_with(".bat")).then_some(name)
        })
        .collect();
    names.sort_by(|a, b| {
        let a_def = a.eq_ignore_ascii_case(DEFAULT_STRATEGY);
        let b_def = b.eq_ignore_ascii_case(DEFAULT_STRATEGY);
        b_def.cmp(&a_def).then_with(|| natural_cmp(a, b))
    });
    names
}

/// Сравнение строк с числами по величине: «ALT2» раньше «ALT10».
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < ab.len() && j < bb.len() {
        if ab[i].is_ascii_digit() && bb[j].is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < ab.len() && ab[i].is_ascii_digit() {
                i += 1;
            }
            while j < bb.len() && bb[j].is_ascii_digit() {
                j += 1;
            }
            let na: u128 = a[si..i].parse().unwrap_or(u128::MAX);
            let nb: u128 = b[sj..j].parse().unwrap_or(u128::MAX);
            if na != nb {
                return na.cmp(&nb);
            }
        } else {
            if ab[i] != bb[j] {
                return ab[i].cmp(&bb[j]);
            }
            i += 1;
            j += 1;
        }
    }
    ab.len().saturating_sub(i).cmp(&bb.len().saturating_sub(j)).then(Ordering::Equal)
}

/// Проверка папки zapret. Ok - стратегии в порядке показа, Err - что не так.
pub fn inspect(dir: &Path) -> Result<Vec<String>, String> {
    if !dir.is_dir() {
        return Err("Папка не найдена. Укажите папку с распакованным zapret-discord-youtube.".into());
    }
    if !has_winws(dir) {
        return Err("В папке нет bin\\winws2.exe. Распакуйте архив zapret-discord-youtube целиком.".into());
    }
    let strategies = strategies_in(dir);
    if strategies.is_empty() {
        return Err("В папке нет стратегий general*.bat. Распакуйте архив zapret-discord-youtube целиком.".into());
    }
    Ok(strategies)
}

/// Какая стратегия действует: сохранённая, если она ещё есть в папке; иначе
/// general.bat, иначе первая.
pub fn choose_strategy(available: &[String], saved: Option<&str>) -> Option<String> {
    if let Some(saved) = saved {
        if let Some(hit) = available.iter().find(|x| x.eq_ignore_ascii_case(saved.trim())) {
            return Some(hit.clone());
        }
    }
    if let Some(def) = available.iter().find(|x| x.eq_ignore_ascii_case(DEFAULT_STRATEGY)) {
        return Some(def.clone());
    }
    available.first().cloned()
}

/// Состояние по настройкам и факту запуска (без диска - для тестов и UI).
pub fn build_status(supported: bool, dir: Option<&str>, saved: Option<&str>, running: bool) -> ZapretStatus {
    let mut st = ZapretStatus {
        supported,
        dir: dir.map(str::to_string),
        available: false,
        strategies: Vec::new(),
        strategy: None,
        running,
        problem: None,
    };
    let Some(dir) = dir.map(str::trim).filter(|d| !d.is_empty()) else { return st };
    st.dir = Some(dir.to_string());
    match inspect(Path::new(dir)) {
        Ok(strategies) => {
            st.strategy = choose_strategy(&strategies, saved);
            st.strategies = strategies;
            st.available = true;
        }
        Err(e) => st.problem = Some(e),
    }
    st
}

// ─── Состояние и запись настроек ────────────────────────────────

fn status_of(s: &crate::settings::Settings) -> ZapretStatus {
    #[cfg(target_os = "windows")]
    let running = running();
    #[cfg(not(target_os = "windows"))]
    let running = false;
    build_status(cfg!(target_os = "windows"), s.zapret_dir.as_deref(), s.zapret_strategy.as_deref(), running)
}

/// Текущее состояние раздела.
pub fn status() -> ZapretStatus {
    status_of(&crate::settings::load())
}

/// Выбрать папку zapret (None - забыть). Папка проверяется до записи: без
/// bin\winws2.exe и стратегий она не сохраняется.
pub fn set_dir(path: Option<String>) -> Result<ZapretStatus, String> {
    let path = path.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    let strategies = match &path {
        Some(p) => Some(inspect(Path::new(p))?),
        None => None,
    };
    let s = crate::settings::with_settings(|s| {
        s.zapret_dir = path.clone();
        match &strategies {
            Some(list) => {
                let saved_ok = s
                    .zapret_strategy
                    .as_deref()
                    .is_some_and(|cur| list.iter().any(|x| x.eq_ignore_ascii_case(cur.trim())));
                if !saved_ok {
                    s.zapret_strategy = choose_strategy(list, None);
                }
            }
            None => s.zapret_strategy = None,
        }
        Ok(())
    })?;
    Ok(status_of(&s))
}

/// Выбрать стратегию из папки zapret.
pub fn set_strategy(name: String) -> Result<ZapretStatus, String> {
    let s = crate::settings::load();
    let dir = s
        .zapret_dir
        .clone()
        .ok_or_else(|| "Сначала укажите папку zapret-discord-youtube.".to_string())?;
    let strategies = inspect(Path::new(&dir))?;
    let found = strategies
        .iter()
        .find(|x| x.eq_ignore_ascii_case(name.trim()))
        .cloned()
        .ok_or_else(|| "Такой стратегии в папке zapret нет.".to_string())?;
    let s = crate::settings::set_zapret_strategy(found)?;
    Ok(status_of(&s))
}

// ─── Процесс winws2 ─────────────────────────────────────────────

/// Имя процесса winws2.exe (zapret2) или winws.exe (прежний zapret).
fn is_winws_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "winws2" | "winws2.exe" | "winws" | "winws.exe"
    )
}

/// PID-ы запущенных winws2.exe / winws.exe.
pub fn winws_pids() -> Vec<u32> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::new());
    sys.processes()
        .iter()
        .filter(|(_, p)| is_winws_name(&p.name().to_string_lossy()))
        .map(|(pid, _)| pid.as_u32())
        .collect()
}

/// Запущен ли winws2.exe.
pub fn running() -> bool {
    !winws_pids().is_empty()
}

/// В elevated-процессе: остановить все winws2.exe.
pub fn stop_elevated() -> Result<serde_json::Value, String> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::new());
    let mut killed = 0;
    for (_, p) in sys.processes() {
        if is_winws_name(&p.name().to_string_lossy()) && p.kill() {
            killed += 1;
        }
    }
    Ok(serde_json::json!({ "killed": killed }))
}

/// В elevated-процессе: запустить выбранную стратегию. general*.bat сами
/// поднимают winws2.exe и завершаются; cmd нужен, чтобы исполнить bat.
#[cfg(target_os = "windows")]
pub fn run_elevated(dir: &str, strategy: &str) -> Result<serde_json::Value, String> {
    let dir = Path::new(dir);
    let strategies = inspect(dir)?;
    if !strategies.iter().any(|s| s.eq_ignore_ascii_case(strategy.trim())) {
        return Err("Стратегия не найдена в папке zapret.".into());
    }
    let bat = dir.join(strategy.trim());
    let status = std::process::Command::new("cmd.exe")
        .arg("/C")
        .arg(&bat)
        .current_dir(dir)
        .status()
        .map_err(|e| format!("Не удалось запустить стратегию zapret: {e}"))?;
    if !status.success() {
        return Err(format!(
            "Стратегия zapret завершилась с кодом {}. Проверьте папку и антивирус.",
            status.code().map_or_else(|| "?".to_string(), |c| c.to_string())
        ));
    }
    Ok(serde_json::json!({ "strategy": strategy.trim() }))
}

// ─── Исключения для адресов прокси ──────────────────────────────

/// Хосты прокси из URL пула (без логина, пароля и порта).
pub fn proxy_hosts(urls: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for url in urls {
        if let Ok(cfg) = crate::proxy::parse(url) {
            let host = cfg.host.trim().trim_matches(['[', ']']).to_ascii_lowercase();
            if !host.is_empty() && !out.contains(&host) {
                out.push(host);
            }
        }
    }
    out
}

/// IP-адреса хостов (IPv4 и IPv6). Имена разрешаются через DNS; что не
/// разрешилось - пропускается, zapret просто обработает этот адрес обычно.
pub fn resolve_ips(hosts: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for host in hosts {
        let host = host.trim();
        if let Ok(ip) = host.parse::<IpAddr>() {
            let s = ip.to_string();
            if !out.contains(&s) {
                out.push(s);
            }
            continue;
        }
        let Ok(addrs) = (host, 0u16).to_socket_addrs() else { continue };
        for addr in addrs {
            let s = addr.ip().to_string();
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

/// Текст `ipset-exclude-user.txt`: чужие строки сохраняются, наш блок
/// заменяется новым (отсортированные адреса без повторов). Пустой список
/// адресов убирает наш блок совсем.
pub fn merge_exclude(text: &str, ips: &[String]) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut in_block = false;
    for line in text.lines() {
        let t = line.trim();
        if t == EXCLUDE_BEGIN {
            in_block = true;
            continue;
        }
        if in_block {
            if t == EXCLUDE_END {
                in_block = false;
            }
            continue;
        }
        kept.push(line);
    }
    while kept.last().is_some_and(|l| l.trim().is_empty()) {
        kept.pop();
    }
    let mut uniq: Vec<String> = ips
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    uniq.sort();
    uniq.dedup();
    let mut out = String::new();
    if !kept.is_empty() {
        out.push_str(&kept.join("\n"));
        out.push('\n');
    }
    if !uniq.is_empty() {
        out.push_str(EXCLUDE_BEGIN);
        out.push('\n');
        for ip in &uniq {
            out.push_str(ip);
            out.push('\n');
        }
        out.push_str(EXCLUDE_END);
        out.push('\n');
    }
    out
}

/// Дописать адреса прокси пула в `lists/ipset-exclude-user.txt`. Возвращает
/// число адресов в блоке. Список прокси пуст - файл не трогаем.
pub fn apply_proxy_exclusions(dir: &Path, proxy_urls: &[String]) -> Result<usize, String> {
    let hosts = proxy_hosts(proxy_urls);
    if hosts.is_empty() {
        return Ok(0);
    }
    let ips = resolve_ips(&hosts);
    let lists = dir.join("lists");
    if !lists.is_dir() {
        return Ok(0);
    }
    let path = lists.join("ipset-exclude-user.txt");
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let new = merge_exclude(&old, &ips);
    if new != old {
        std::fs::write(&path, new).map_err(|e| format!("Не удалось записать {}: {e}", path.display()))?;
    }
    Ok(ips.len())
}

// ─── Запуск и остановка (команды окна) ──────────────────────────

/// Запустить zapret: проверить папку, дописать прокси в исключения и
/// поднять выбранную стратегию через окно UAC.
pub fn start() -> Result<ZapretStatus, String> {
    #[cfg(not(target_os = "windows"))]
    {
        Err("Обход блокировок доступен только в Windows.".into())
    }
    #[cfg(target_os = "windows")]
    {
        if running() {
            return Ok(status());
        }
        let s = crate::settings::load();
        let dir = s
            .zapret_dir
            .clone()
            .ok_or_else(|| "Сначала укажите папку zapret-discord-youtube.".to_string())?;
        let strategies = inspect(Path::new(&dir))?;
        let strategy = choose_strategy(&strategies, s.zapret_strategy.as_deref())
            .ok_or_else(|| "В папке нет стратегий general*.bat.".to_string())?;
        let proxies = crate::settings::effective_proxies(&s);
        if let Err(e) = apply_proxy_exclusions(Path::new(&dir), &proxies) {
            tracing::warn!("zapret: исключения прокси не записались: {e}");
        }
        let request = crate::elevate::Request::ZapretRun { dir: dir.clone(), strategy };
        let outcome = crate::elevate::run("zapret", &request)?;
        if outcome.cancelled {
            return Err("Запрос прав администратора отклонён.".into());
        }
        let result: Option<serde_json::Value> =
            outcome.result.as_deref().and_then(|r| serde_json::from_str(r).ok());
        let ok = outcome.success && result.as_ref().is_some_and(|r| r["ok"] == true);
        if !ok {
            let detail = result.as_ref().and_then(|r| r["error"].as_str()).filter(|e| !e.is_empty());
            return Err(match detail {
                Some(e) => format!("zapret: {e}"),
                None => format!("Не удалось запустить zapret ({})", outcome.detail),
            });
        }
        // bat запускает winws2.exe через start - процесс появляется не сразу.
        for _ in 0..30 {
            if running() {
                return Ok(status());
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        Err("Стратегия выполнена, но winws2.exe не запустился. Проверьте антивирус и папку zapret.".into())
    }
}

/// Остановить zapret (winws2.exe) через окно UAC.
pub fn stop() -> Result<ZapretStatus, String> {
    #[cfg(not(target_os = "windows"))]
    {
        Err("Обход блокировок доступен только в Windows.".into())
    }
    #[cfg(target_os = "windows")]
    {
        if !running() {
            return Ok(status());
        }
        let outcome = crate::elevate::run("zapret-stop", &crate::elevate::Request::ZapretStop)?;
        if outcome.cancelled {
            return Err("Запрос прав администратора отклонён.".into());
        }
        for _ in 0..20 {
            if !running() {
                return Ok(status());
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        Err("Не удалось остановить winws2.exe. Закройте его в Диспетчере задач.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("clod-zapret-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fake_zapret(tag: &str, strategies: &[&str], with_bin: bool) -> std::path::PathBuf {
        let dir = temp_dir(tag);
        if with_bin {
            fs::create_dir_all(dir.join("bin")).unwrap();
            fs::write(dir.join("bin").join("winws2.exe"), b"x").unwrap();
        }
        fs::create_dir_all(dir.join("lists")).unwrap();
        for name in strategies {
            fs::write(dir.join(name), b"@echo off\r\n").unwrap();
        }
        dir
    }

    #[test]
    fn strategies_general_first_and_natural_order() {
        let dir = fake_zapret(
            "order",
            &[
                "general (FAKE TLS AUTO ALT4).bat",
                "general (ALT10).bat",
                "general (ALT2).bat",
                "general (ALT).bat",
                "general.bat",
                "other.bat",
            ],
            true,
        );
        fs::create_dir_all(dir.join("general-dir.bat")).unwrap();
        let got = strategies_in(&dir);
        assert_eq!(
            got,
            vec![
                "general.bat",
                "general (ALT).bat",
                "general (ALT2).bat",
                "general (ALT10).bat",
                "general (FAKE TLS AUTO ALT4).bat"
            ]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn inspect_reports_what_is_missing() {
        let missing = temp_dir("missing").join("нет-такой-папки");
        assert!(inspect(&missing).unwrap_err().contains("не найдена"));
        let _ = fs::remove_dir_all(missing.parent().unwrap());

        let no_bin = fake_zapret("nobin", &["general.bat"], false);
        assert!(inspect(&no_bin).unwrap_err().contains("winws2.exe"));
        let _ = fs::remove_dir_all(&no_bin);

        let no_bat = fake_zapret("nobat", &["readme.txt"], true);
        assert!(inspect(&no_bat).unwrap_err().contains("general*.bat"));
        let _ = fs::remove_dir_all(&no_bat);

        let ok = fake_zapret("ok", &["general.bat", "general (ALT).bat"], true);
        assert_eq!(inspect(&ok).unwrap(), vec!["general.bat", "general (ALT).bat"]);
        let _ = fs::remove_dir_all(&ok);
    }

    #[test]
    fn strategy_picks_saved_then_default_then_first() {
        let all = vec!["general (ALT).bat".to_string(), "general.bat".to_string()];
        assert_eq!(choose_strategy(&all, Some("general (ALT).bat")).as_deref(), Some("general (ALT).bat"));
        assert_eq!(choose_strategy(&all, Some("general (ALT9).bat")).as_deref(), Some("general.bat"));
        let only_alt = vec!["general (ALT).bat".to_string(), "general (ALT2).bat".to_string()];
        assert_eq!(choose_strategy(&only_alt, None).as_deref(), Some("general (ALT).bat"));
        assert_eq!(choose_strategy(&[], None), None);
    }

    #[test]
    fn status_without_dir_and_with_bad_dir() {
        let none = build_status(true, None, None, false);
        assert!(!none.available && none.dir.is_none() && none.problem.is_none());

        let bad = build_status(true, Some("/нет/такой/папки"), None, false);
        assert!(!bad.available);
        assert!(bad.problem.unwrap().contains("не найдена"));
    }

    #[test]
    fn status_of_good_dir_chooses_strategy() {
        let dir = fake_zapret("status", &["general.bat", "general (ALT).bat"], true);
        let st = build_status(true, Some(dir.to_str().unwrap()), None, true);
        assert!(st.available && st.running);
        assert_eq!(st.strategy.as_deref(), Some("general.bat"));
        assert_eq!(st.strategies.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn merge_exclude_keeps_user_lines_and_replaces_our_block() {
        let user = "203.0.113.113/32\n# моя сеть\n10.0.0.0/8\n";
        let first = merge_exclude(user, &["5.6.7.8".into(), "1.2.3.4".into(), "1.2.3.4".into()]);
        assert!(first.starts_with("203.0.113.113/32\n# моя сеть\n10.0.0.0/8\n"));
        let block = format!("{EXCLUDE_BEGIN}\n1.2.3.4\n5.6.7.8\n{EXCLUDE_END}\n");
        assert!(first.ends_with(&block), "{first}");

        // Повторный вызов с новыми адресами заменяет только наш блок.
        let second = merge_exclude(&first, &["9.9.9.9".into()]);
        assert!(second.starts_with("203.0.113.113/32\n# моя сеть\n10.0.0.0/8\n"));
        assert!(!second.contains("1.2.3.4"));
        assert!(second.ends_with(&format!("{EXCLUDE_BEGIN}\n9.9.9.9\n{EXCLUDE_END}\n")));
        assert_eq!(second.matches(EXCLUDE_BEGIN).count(), 1);

        // Пустой список убирает наш блок, чужие строки остаются.
        let cleared = merge_exclude(&second, &[]);
        assert_eq!(cleared, "203.0.113.113/32\n# моя сеть\n10.0.0.0/8\n");
    }

    #[test]
    fn proxy_hosts_and_literal_addrs() {
        let urls = vec![
            "http://user:pass@25.10.20.30:8000".to_string(),
            "socks5://u:p@[2001:db8::1]:1080".to_string(),
            "http://u:p@25.10.20.30:9000".to_string(),
            "не-урл".to_string(),
        ];
        let hosts = proxy_hosts(&urls);
        assert_eq!(hosts, vec!["25.10.20.30".to_string(), "2001:db8::1".to_string()]);
        let ips = resolve_ips(&hosts);
        assert_eq!(ips, vec!["25.10.20.30".to_string(), "2001:db8::1".to_string()]);
    }

    #[test]
    fn exclusions_are_written_to_lists_file() {
        let dir = fake_zapret("exclude", &["general.bat"], true);
        let lists = dir.join("lists");
        fs::write(lists.join("ipset-exclude-user.txt"), "203.0.113.113/32\n").unwrap();
        let urls = vec!["http://u:p@25.10.20.30:8000".to_string()];
        assert_eq!(apply_proxy_exclusions(&dir, &urls).unwrap(), 1);
        let text = fs::read_to_string(lists.join("ipset-exclude-user.txt")).unwrap();
        assert!(text.starts_with("203.0.113.113/32\n"));
        assert!(text.contains("\n25.10.20.30\n"));
        // Без прокси файл не меняется.
        fs::write(lists.join("other.txt"), "x").unwrap();
        let before = fs::read_to_string(lists.join("ipset-exclude-user.txt")).unwrap();
        assert_eq!(apply_proxy_exclusions(&dir, &[]).unwrap(), 0);
        assert_eq!(fs::read_to_string(lists.join("ipset-exclude-user.txt")).unwrap(), before);
        let _ = fs::remove_dir_all(&dir);
    }
}
