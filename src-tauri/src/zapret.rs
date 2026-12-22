//! Обход блокировок YouTube и Discord через zapret: Windows и macOS.
//!
//! Windows - Flowseal/zapret-discord-youtube: человек указывает распакованную
//! папку, программа запускает выбранную стратегию `general*.bat` от
//! администратора (WinDivert) и останавливает `winws2.exe`.
//!
//! macOS - Flowseal/zapret-mac-discord-youtube (ZapretMac): человек скачивает
//! и кладёт в «Программы» приложение ZapretMac. Программа находит его сама,
//! при первом запуске устанавливает службу (скрипты Payload, LaunchDaemon) и
//! дальше управляет стратегией и службой `utunws`. Установка и запуск - через
//! `osascript` с правами администратора (одно окно пароля).
//!
//! Файлы zapret в нашу сборку не входят: так стратегии и списки обновляются
//! вместе с проектами Flowseal.
//!
//! Перед запуском адреса прокси из пула (IPv4 и IPv6) дописываются в
//! `lists/ipset-exclude-user.txt` отдельным блоком: zapret не фильтрует
//! соединения моста с прокси, даже если прокси слушает 443 или 8443.

use std::net::{IpAddr, ToSocketAddrs};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Стратегия Windows по умолчанию, если человек не выбирал.
#[cfg(any(target_os = "windows", test))]
const DEFAULT_STRATEGY: &str = "general.bat";
/// Стратегия macOS по умолчанию (id из strategies.tsv).
const MAC_DEFAULT_ID: &str = "general-simple-fake";
/// Метки блока адресов прокси в `lists/ipset-exclude-user.txt`.
const EXCLUDE_BEGIN: &str = "# Clod Helper: прокси — не обходить (начало)";
const EXCLUDE_END: &str = "# Clod Helper: прокси — не обходить (конец)";
/// macOS: куда ZapretMac ставит служебные файлы (root-owned).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const MAC_PAYLOAD: &str = "/Library/Application Support/ZapretMac";

/// Состояние раздела для интерфейса.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZapretStatus {
    /// Обход работает в Windows и macOS.
    pub supported: bool,
    /// Windows: выбранная папка zapret. На macOS не используется (None).
    pub dir: Option<String>,
    /// Движок найден: Windows - папка с bin\winws2.exe и стратегиями;
    /// macOS - установленный ZapretMac или приложение ZapretMac в «Программах».
    pub available: bool,
    /// Стратегии в порядке показа.
    pub strategies: Vec<String>,
    /// Выбранная стратегия (или стратегия по умолчанию, или первая).
    pub strategy: Option<String>,
    /// Процесс обхода сейчас запущен: winws2.exe (Windows) или utunws (macOS).
    pub running: bool,
    /// Что не так - короткий текст для человека.
    pub problem: Option<String>,
    /// macOS: приложение ZapretMac найдено, но служба ещё не установлена -
    /// первый запуск установит её (одно окно пароля).
    #[serde(default)]
    pub install_needed: bool,
}

// ─── Windows: папка zapret и стратегии general*.bat ─────────────

/// Есть ли в папке бинарь zapret (bin\winws2.exe).
#[cfg(any(target_os = "windows", test))]
pub fn has_winws(dir: &Path) -> bool {
    dir.join("bin").join("winws2.exe").is_file()
}

/// Стратегии папки Windows: файлы general*.bat в корне, general.bat первым,
/// остальные - в естественном порядке (ALT2 раньше ALT10).
#[cfg(any(target_os = "windows", test))]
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
#[cfg(any(target_os = "windows", test))]
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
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
    ab.len().saturating_sub(i).cmp(&bb.len().saturating_sub(j))
}

/// Проверка папки Windows. Ok - стратегии в порядке показа, Err - что не так.
#[cfg(any(target_os = "windows", test))]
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

/// Какая стратегия Windows действует: сохранённая, если она ещё есть в
/// папке; иначе general.bat, иначе первая.
#[cfg(any(target_os = "windows", test))]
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

/// Состояние Windows по настройкам и факту запуска (без диска - для тестов).
#[cfg(any(target_os = "windows", test))]
pub fn build_status(supported: bool, dir: Option<&str>, saved: Option<&str>, running: bool) -> ZapretStatus {
    let mut st = ZapretStatus {
        supported,
        dir: dir.map(str::to_string),
        available: false,
        strategies: Vec::new(),
        strategy: None,
        running,
        problem: None,
        install_needed: false,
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

// ─── macOS: стратегии ZapretMac ─────────────────────────────────

/// Разбор `strategies.tsv` ZapretMac: строки «id<TAB>имя».
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_mac_strategies(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let mut it = line.splitn(2, '\t');
            let id = it.next()?.trim();
            let name = it.next()?.trim();
            (!id.is_empty() && !name.is_empty()).then(|| (id.to_string(), name.to_string()))
        })
        .collect()
}

/// Выбор стратегии macOS: сохранённая может быть именем для человека или id;
/// иначе general (SIMPLE FAKE) (id general-simple-fake), иначе первая.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn mac_choose(pairs: &[(String, String)], saved: Option<&str>) -> Option<(String, String)> {
    if let Some(saved) = saved.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(hit) = pairs
            .iter()
            .find(|(id, name)| name.eq_ignore_ascii_case(saved) || id.eq_ignore_ascii_case(saved))
        {
            return Some(hit.clone());
        }
    }
    if let Some(def) = pairs.iter().find(|(id, _)| id.eq_ignore_ascii_case(MAC_DEFAULT_ID)) {
        return Some(def.clone());
    }
    pairs.first().cloned()
}

/// Однократная кавычка для sh: «it's» → `'it'\''s'`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn sh_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// macOS: имя туннеля, если маршрут по умолчанию идёт в VPN (utun/ppp/ipsec)
/// или без шлюза. run.sh ZapretMac ищет по маршруту физический шлюз для pf
/// route-to и падает, когда интернет завёрнут в туннель (Happ, WireGuard и т.п.).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn mac_vpn_tunnel(route_text: &str) -> Option<String> {
    let mut iface: Option<String> = None;
    let mut gateway = false;
    for line in route_text.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("interface:") {
            iface = Some(v.trim().to_string());
        } else if t.starts_with("gateway:") {
            gateway = true;
        }
    }
    let iface = iface?;
    let low = iface.to_ascii_lowercase();
    let tun = low.starts_with("utun") || low.starts_with("ppp") || low.starts_with("ipsec");
    (tun || !gateway).then_some(iface)
}

// ─── Процесс обхода ─────────────────────────────────────────────

/// Имя процесса Windows-winws (zapret2) или прежнего zapret.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn is_winws_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "winws2" | "winws2.exe" | "winws" | "winws.exe"
    )
}

/// PID-ы запущенных winws2.exe / winws.exe.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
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

/// В elevated-процессе Windows: остановить все winws2.exe.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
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

/// В elevated-процессе Windows: запустить выбранную стратегию. general*.bat
/// сами поднимают winws2.exe и завершаются; cmd нужен, чтобы исполнить bat.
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

/// Запущен ли движок обхода: winws2.exe (Windows) или utunws (macOS).
pub fn running() -> bool {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let want_utun = cfg!(target_os = "macos");
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::new());
    sys.processes().values().any(|p| {
        let name = p.name().to_string_lossy();
        if want_utun {
            name.trim().eq_ignore_ascii_case("utunws")
        } else {
            is_winws_name(&name)
        }
    })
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

/// Дописать адреса прокси пула в `lists/ipset-exclude-user.txt` под `dir`.
/// На Windows `dir` - папка zapret, на macOS - папка данных ZapretMac.
/// Возвращает число адресов в блоке. Список прокси пуст - файл не трогаем.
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

// ─── Состояние и запись настроек ────────────────────────────────

fn status_of(s: &crate::settings::Settings) -> ZapretStatus {
    #[cfg(target_os = "windows")]
    {
        build_status(true, s.zapret_dir.as_deref(), s.zapret_strategy.as_deref(), running())
    }
    #[cfg(target_os = "macos")]
    {
        mac_state(s)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = s;
        build_status(false, None, None, false)
    }
}

/// Текущее состояние раздела.
pub fn status() -> ZapretStatus {
    status_of(&crate::settings::load())
}

/// Windows: выбрать папку zapret (None - забыть). Папка проверяется до
/// записи: без bin\winws2.exe и стратегий она не сохраняется.
pub fn set_dir(path: Option<String>) -> Result<ZapretStatus, String> {
    #[cfg(target_os = "windows")]
    {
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
    #[cfg(target_os = "macos")]
    {
        let _ = path;
        Err("На macOS ZapretMac ищется сам в «Программах» - папку указывать не нужно.".into())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = path;
        Err("Обход блокировок доступен только в Windows и macOS.".into())
    }
}

/// Выбрать стратегию.
pub fn set_strategy(name: String) -> Result<ZapretStatus, String> {
    #[cfg(target_os = "windows")]
    {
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
    #[cfg(target_os = "macos")]
    {
        let payload = mac_find_payload()
            .ok_or_else(|| "ZapretMac не найден. Сначала скачайте и перетащите его в «Программы».".to_string())?;
        let pairs = parse_mac_strategies(&std::fs::read_to_string(payload.join("strategies.tsv")).unwrap_or_default());
        let (_, found) = mac_choose(&pairs, Some(name.trim()))
            .filter(|(id, disp)| id.eq_ignore_ascii_case(name.trim()) || disp.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| "Такой стратегии в ZapretMac нет.".to_string())?;
        let s = crate::settings::set_zapret_strategy(found)?;
        Ok(status_of(&s))
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = name;
        Err("Обход блокировок доступен только в Windows и macOS.".into())
    }
}

// ─── Запуск и остановка ─────────────────────────────────────────

/// Запустить обход: Windows - стратегия zapret-discord-youtube, macOS -
/// служба ZapretMac (при первом запуске она устанавливается).
pub fn start() -> Result<ZapretStatus, String> {
    #[cfg(target_os = "windows")]
    {
        start_win()
    }
    #[cfg(target_os = "macos")]
    {
        start_mac()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Err("Обход блокировок доступен только в Windows и macOS.".into())
    }
}

/// Остановить обход.
pub fn stop() -> Result<ZapretStatus, String> {
    #[cfg(target_os = "windows")]
    {
        stop_win()
    }
    #[cfg(target_os = "macos")]
    {
        stop_mac()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Err("Обход блокировок доступен только в Windows и macOS.".into())
    }
}

// ─── Windows: запуск и остановка ────────────────────────────────

#[cfg(target_os = "windows")]
fn start_win() -> Result<ZapretStatus, String> {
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

#[cfg(target_os = "windows")]
fn stop_win() -> Result<ZapretStatus, String> {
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

// ─── macOS: ZapretMac ───────────────────────────────────────────

/// Папка данных ZapretMac у пользователя (списки, выбранная стратегия).
#[cfg(target_os = "macos")]
fn mac_data_dir() -> Option<std::path::PathBuf> {
    Some(dirs::home_dir()?.join("Library").join("Application Support").join("ZapretMac"))
}

/// Похожа ли папка на Payload ZapretMac.
#[cfg(target_os = "macos")]
fn mac_payload_ok(dir: &Path) -> bool {
    dir.join("strategies.tsv").is_file()
        && dir.join("bin").join("utunws").is_file()
        && dir.join("install.sh").is_file()
        && dir.join("restart.sh").is_file()
        && dir.join("stop.sh").is_file()
        && dir.join("run.sh").is_file()
}

/// Установленный Payload ZapretMac (root-owned).
#[cfg(target_os = "macos")]
fn mac_installed_payload() -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(MAC_PAYLOAD);
    mac_payload_ok(&dir).then_some(dir)
}

/// Приложение ZapretMac в «Программах» (общее или пользователя).
#[cfg(target_os = "macos")]
fn mac_app_payload() -> Option<std::path::PathBuf> {
    let mut apps = vec![std::path::PathBuf::from("/Applications/ZapretMac.app")];
    if let Some(home) = dirs::home_dir() {
        apps.push(home.join("Applications").join("ZapretMac.app"));
    }
    apps.into_iter()
        .map(|app| app.join("Contents").join("Resources").join("Payload"))
        .find(|p| mac_payload_ok(p))
}

/// Payload для чтения стратегий: установленный, иначе из приложения.
#[cfg(target_os = "macos")]
fn mac_find_payload() -> Option<std::path::PathBuf> {
    mac_installed_payload().or_else(mac_app_payload)
}

#[cfg(target_os = "macos")]
fn mac_state(s: &crate::settings::Settings) -> ZapretStatus {
    let running = running();
    let Some(payload) = mac_find_payload() else {
        return ZapretStatus {
            supported: true,
            dir: None,
            available: false,
            strategies: Vec::new(),
            strategy: None,
            running,
            problem: Some(
                "ZapretMac не найден. Скачайте ZapretMac-macOS-universal.zip, распакуйте и перетащите ZapretMac в «Программы»."
                    .into(),
            ),
            install_needed: false,
        };
    };
    let pairs = parse_mac_strategies(&std::fs::read_to_string(payload.join("strategies.tsv")).unwrap_or_default());
    let saved = match s.zapret_strategy.as_deref() {
        Some(v) => Some(v.to_string()),
        None => mac_data_dir()
            .and_then(|d| std::fs::read_to_string(d.join("selected-strategy")).ok())
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty()),
    };
    let chosen = mac_choose(&pairs, saved.as_deref());
    let problem = pairs
        .is_empty()
        .then(|| "В ZapretMac нет списка стратегий (strategies.tsv). Переустановите приложение.".to_string());
    ZapretStatus {
        supported: true,
        dir: None,
        available: !pairs.is_empty(),
        strategies: pairs.iter().map(|(_, name)| name.clone()).collect(),
        strategy: chosen.map(|(_, name)| name),
        running,
        problem,
        install_needed: mac_installed_payload().is_none(),
    }
}

#[cfg(target_os = "macos")]
fn apple_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Выполнить shell-команду с правами администратора (одно окно пароля).
#[cfg(target_os = "macos")]
fn mac_privileged(shell: &str, prompt: &str) -> Result<(), String> {
    let apple = format!(
        "do shell script \"{}\" with prompt \"{}\" with administrator privileges",
        apple_escape(shell),
        apple_escape(prompt)
    );
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &apple])
        .output()
        .map_err(|e| format!("Не удалось запросить права администратора: {e}"))?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    if stderr.contains("-128") {
        return Err("Запрос пароля отменён".into());
    }
    if out.status.success() {
        return Ok(());
    }
    let raw = if stderr.trim().is_empty() {
        String::from_utf8_lossy(&out.stdout).to_string()
    } else {
        stderr.to_string()
    };
    let cleaned = raw
        .trim()
        .trim_start_matches("execution error: ")
        .lines()
        .last()
        .unwrap_or("")
        .trim();
    let detail: String = cleaned.chars().take(200).collect();
    Err(if detail.is_empty() {
        "ZapretMac не выполнил операцию.".into()
    } else {
        format!("ZapretMac: {detail}")
    })
}

/// Выполнить root-скрипт из ZapretMac через одно системное окно пароля.
#[cfg(target_os = "macos")]
fn mac_run_privileged(script: &Path, prompt: &str) -> Result<(), String> {
    let shell = format!("/bin/sh {}", sh_single_quote(&script.to_string_lossy()));
    mac_privileged(&shell, prompt)
}

/// Списки и выбранная стратегия в папке пользователя - как их готовит
/// ZapretMac.app при первом запуске.
#[cfg(target_os = "macos")]
fn mac_prepare_user_data(data: &Path, payload: &Path, strategy_id: &str) -> Result<(), String> {
    let lists = data.join("lists");
    std::fs::create_dir_all(&lists).map_err(|e| format!("Не удалось создать {}: {e}", lists.display()))?;
    let defaults = payload.join("default-lists");
    let entries = std::fs::read_dir(&defaults).map_err(|e| format!("В ZapretMac нет папки списков: {e}"))?;
    for entry in entries.flatten() {
        let target = lists.join(entry.file_name());
        if !target.exists() && entry.path().is_file() {
            std::fs::copy(entry.path(), &target)
                .map_err(|e| format!("Не удалось скопировать список {}: {e}", target.display()))?;
        }
    }
    // run.sh проверяет наличие всех восьми списков - пустые не даём остаться.
    for name in [
        "list-general.txt",
        "list-general-user.txt",
        "list-google.txt",
        "list-exclude.txt",
        "list-exclude-user.txt",
        "ipset-all.txt",
        "ipset-exclude.txt",
        "ipset-exclude-user.txt",
    ] {
        let path = lists.join(name);
        if !path.exists() {
            std::fs::write(&path, b"").map_err(|e| format!("Не удалось создать {}: {e}", path.display()))?;
        }
    }
    std::fs::write(data.join("selected-strategy"), format!("{strategy_id}\n"))
        .map_err(|e| format!("Не удалось записать стратегию ZapretMac: {e}"))?;
    let ipset = data.join("ipset-mode");
    if !ipset.exists() {
        std::fs::write(&ipset, "none\n").map_err(|e| format!("Не удалось записать режим IPSet: {e}"))?;
    }
    Ok(())
}

/// Маршрут по умолчанию macOS (вывод `route -n get default`).
#[cfg(target_os = "macos")]
fn mac_default_route() -> String {
    std::process::Command::new("/sbin/route")
        .args(["-n", "get", "default"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn start_mac() -> Result<ZapretStatus, String> {
    if running() {
        return Ok(status());
    }
    if let Some(iface) = mac_vpn_tunnel(&mac_default_route()) {
        return Err(format!(
            "Включён VPN (туннель {iface}). ZapretMac работает только с прямым подключением: выключите VPN и повторите."
        ));
    }
    let s = crate::settings::load();
    let installed = mac_installed_payload();
    let app_payload = mac_app_payload();
    let payload = installed
        .clone()
        .or_else(|| app_payload.clone())
        .ok_or_else(|| {
            "ZapretMac не найден. Скачайте ZapretMac-macOS-universal.zip, распакуйте и перетащите ZapretMac в «Программы»."
                .to_string()
        })?;
    let pairs = parse_mac_strategies(&std::fs::read_to_string(payload.join("strategies.tsv")).unwrap_or_default());
    let (id, name) = mac_choose(&pairs, s.zapret_strategy.as_deref())
        .ok_or_else(|| "В ZapretMac нет списка стратегий (strategies.tsv). Переустановите приложение.".to_string())?;
    let data = mac_data_dir().ok_or_else(|| "Не найдена папка пользователя.".to_string())?;
    mac_prepare_user_data(&data, &payload, &id)?;
    let proxies = crate::settings::effective_proxies(&s);
    if let Err(e) = apply_proxy_exclusions(&data, &proxies) {
        tracing::warn!("zapret: исключения прокси не записались: {e}");
    }
    let _ = crate::settings::set_zapret_strategy(name);
    match installed {
        Some(_) => {
            let script = Path::new(MAC_PAYLOAD).join("restart.sh");
            mac_run_privileged(&script, "Clod Helper запускает обход блокировок.")?;
        }
        None => {
            let payload = app_payload.ok_or_else(|| "Не найдено приложение ZapretMac.".to_string())?;
            let install = payload.join("install.sh");
            let shell = format!(
                "/bin/sh {} {} {}",
                sh_single_quote(&install.to_string_lossy()),
                sh_single_quote(&payload.to_string_lossy()),
                sh_single_quote(&data.to_string_lossy())
            );
            mac_privileged(&shell, "Clod Helper устанавливает обход блокировок (ZapretMac).")
                .map_err(|e| e.replace("ZapretMac:", "Не удалось установить ZapretMac:"))?;
        }
    }
    // install.sh/restart.sh запускают службу; utunws появляется не сразу.
    for _ in 0..50 {
        if running() {
            return Ok(status());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Err("Служба запущена, но utunws не появился. Откройте ZapretMac и проверьте его меню.".into())
}

#[cfg(target_os = "macos")]
fn stop_mac() -> Result<ZapretStatus, String> {
    if !running() {
        return Ok(status());
    }
    let script = Path::new(MAC_PAYLOAD).join("stop.sh");
    mac_run_privileged(&script, "Clod Helper останавливает обход блокировок.")?;
    for _ in 0..30 {
        if !running() {
            return Ok(status());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Err("Не удалось остановить utunws. Запустите stop.sh из /Library/Application Support/ZapretMac вручную.".into())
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
        assert!(!none.available && none.dir.is_none() && none.problem.is_none() && !none.install_needed);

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
    fn mac_strategies_tsv_and_choice() {
        let tsv = "general\tgeneral\ngeneral-alt2\tgeneral (ALT2)\n\ngeneral-simple-fake\tgeneral (SIMPLE FAKE)\nбитая строка без таба\n";
        let pairs = parse_mac_strategies(tsv);
        assert_eq!(
            pairs,
            vec![
                ("general".to_string(), "general".to_string()),
                ("general-alt2".to_string(), "general (ALT2)".to_string()),
                ("general-simple-fake".to_string(), "general (SIMPLE FAKE)".to_string()),
            ]
        );
        // Сохранено имя для человека - находим по имени.
        let by_name = mac_choose(&pairs, Some("general (ALT2)")).unwrap();
        assert_eq!(by_name, ("general-alt2".into(), "general (ALT2)".into()));
        // Сохранён id - находим по id.
        let by_id = mac_choose(&pairs, Some("general-alt2")).unwrap();
        assert_eq!(by_id.0, "general-alt2");
        // Неизвестная или пустая - стратегия по умолчанию general-simple-fake.
        assert_eq!(mac_choose(&pairs, Some("нет такой")).unwrap().0, "general-simple-fake");
        assert_eq!(mac_choose(&pairs, None).unwrap().0, "general-simple-fake");
        // Без стратегии по умолчанию - первая.
        let only = parse_mac_strategies("general\tgeneral\ngeneral-alt\tgeneral (ALT)\n");
        assert_eq!(mac_choose(&only, None).unwrap().0, "general");
        assert_eq!(mac_choose(&[], None), None);
    }

    #[test]
    fn shell_and_apple_quoting() {
        assert_eq!(sh_single_quote("/a b/run.sh"), "'/a b/run.sh'");
        assert_eq!(sh_single_quote("/it's/x"), "'/it'\\''s/x'");
        assert_eq!(apple_escape("a\"b\\c"), "a\\\"b\\\\c");
    }

    #[test]
    fn mac_vpn_tunnel_is_recognized() {
        let physical = "   route to: default\n  interface: en0\n      gateway: 192.168.1.1\n";
        assert_eq!(mac_vpn_tunnel(physical), None);
        let tunnel = "  interface: utun11\n      gateway: 198.18.0.1\n";
        assert_eq!(mac_vpn_tunnel(tunnel).as_deref(), Some("utun11"));
        let pp = "  interface: ppp0\n";
        assert_eq!(mac_vpn_tunnel(pp).as_deref(), Some("ppp0"));
        let no_gw = "  interface: en0\n";
        assert_eq!(mac_vpn_tunnel(no_gw).as_deref(), Some("en0"));
        assert_eq!(mac_vpn_tunnel(""), None);
    }

    #[test]
    fn merge_exclude_keeps_user_lines_and_replaces_our_block() {
        let user = "203.0.113.113/32\n# моя сеть\n10.0.0.0/8\n";
        let first = merge_exclude(user, &["5.6.7.8".into(), "1.2.3.4".into(), "1.2.3.4".into()]);
        assert!(first.starts_with("203.0.113.113/32\n# моя сеть\n10.0.0.0/8\n"));
        let block = format!("{EXCLUDE_BEGIN}\n1.2.3.4\n5.6.7.8\n{EXCLUDE_END}\n");
        assert!(first.ends_with(&block), "{first}");

        let second = merge_exclude(&first, &["9.9.9.9".into()]);
        assert!(second.starts_with("203.0.113.113/32\n# моя сеть\n10.0.0.0/8\n"));
        assert!(!second.contains("1.2.3.4"));
        assert!(second.ends_with(&format!("{EXCLUDE_BEGIN}\n9.9.9.9\n{EXCLUDE_END}\n")));
        assert_eq!(second.matches(EXCLUDE_BEGIN).count(), 1);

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
        let before = fs::read_to_string(lists.join("ipset-exclude-user.txt")).unwrap();
        assert_eq!(apply_proxy_exclusions(&dir, &[]).unwrap(), 0);
        assert_eq!(fs::read_to_string(lists.join("ipset-exclude-user.txt")).unwrap(), before);
        let _ = fs::remove_dir_all(&dir);
    }
}
