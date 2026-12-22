// На Linux раздел выключен: код живёт для Windows, macOS и тестов на любой ОС.
#![cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]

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
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Репозитории Flowseal, откуда Clod Helper сам качает движок обхода.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const WIN_REPO: &str = "Flowseal/zapret-discord-youtube";
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const WIN_ASSET_HINT: &str = "zapret-discord-youtube";
const MAC_REPO: &str = "Flowseal/zapret-mac-discord-youtube";
const MAC_ASSET_HINT: &str = "universal";

/// Стратегия Windows по умолчанию, если человек не выбирал.
#[cfg(any(target_os = "windows", test))]
const DEFAULT_STRATEGY: &str = "general.bat";
/// Стратегия macOS по умолчанию (id из strategies.tsv). general-alt11 проверена
/// на живом ТСПУ: открыла и YouTube, и Discord (general-simple-fake на ней не
/// тянет TLS YouTube). Если её нет в strategies.tsv - берём fallback.
const MAC_DEFAULT_ID: &str = "general-alt11";
const MAC_FALLBACK_ID: &str = "general-simple-fake";
/// Метки блока адресов прокси в `lists/ipset-exclude-user.txt`.
const EXCLUDE_BEGIN: &str = "# Relab VPN: прокси — не обходить (начало)";
const EXCLUDE_END: &str = "# Relab VPN: прокси — не обходить (конец)";
/// Старые метки блока в списке ZapretMac времён Clod Helper - тоже убираем.
const EXCLUDE_BEGIN_LEGACY: &str = "# Clod Helper: прокси — не обходить (начало)";
const EXCLUDE_END_LEGACY: &str = "# Clod Helper: прокси — не обходить (конец)";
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
    /// Сейчас идёт подбор стратегии (тест перебирает стратегии).
    #[serde(default)]
    pub testing: bool,
    /// Текущий шаг подбора для интерфейса («Стратегия 5/21: …»).
    #[serde(default)]
    pub test_progress: Option<String>,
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
        testing: false,
        test_progress: None,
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

/// Выбор стратегии macOS: сохранённая (имя для человека или id), иначе
/// general-alt11, иначе general-simple-fake, иначе первая.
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
    for def in [MAC_DEFAULT_ID, MAC_FALLBACK_ID] {
        if let Some(hit) = pairs.iter().find(|(id, _)| id.eq_ignore_ascii_case(def)) {
            return Some(hit.clone());
        }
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

// ─── Подбор стратегии: разбор отчёта теста ───────────────────

/// Имена стратегий-победителей из отчёта теста ZapretMac: последняя строка
/// «Лучшая: A, B (36/36)» → ["A", "B"] (при равенстве очков их бывает несколько).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_pick_report(text: &str) -> Result<Vec<String>, String> {
    let line = text
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("Лучшая:"))
        .ok_or_else(|| "В отчёте теста нет итога «Лучшая».".to_string())?
        .trim();
    if line.starts_with("не определена") {
        return Err("Ни одна стратегия не прошла проверки: YouTube и Discord не открылись.".into());
    }
    let names = match line.rsplit_once(" (") {
        Some((names, rest)) if rest.ends_with(')') => names,
        _ => line,
    };
    let list: Vec<String> = names
        .split(", ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if list.is_empty() {
        return Err("В отчёте теста не указана лучшая стратегия.".into());
    }
    Ok(list)
}

/// Лучшая стратегия из отчёта по списку ZapretMac (id и имя для человека).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn winner_from_report(pairs: &[(String, String)], report: &str) -> Result<(String, String), String> {
    let names = parse_pick_report(report)?;
    for name in &names {
        if let Some(hit) = pairs
            .iter()
            .find(|(id, disp)| disp.eq_ignore_ascii_case(name) || id.eq_ignore_ascii_case(name))
        {
            return Ok(hit.clone());
        }
    }
    Err(format!("Тест выбрал {}, но такой стратегии нет в списке ZapretMac.", names.join(", ")))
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
        if t == EXCLUDE_BEGIN || t == EXCLUDE_BEGIN_LEGACY {
            in_block = true;
            continue;
        }
        if in_block {
            if t == EXCLUDE_END || t == EXCLUDE_END_LEGACY {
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
    let mut st = raw_status_of(s);
    let (testing, test_progress) = pick_progress();
    st.testing = testing;
    st.test_progress = test_progress;
    st
}

fn raw_status_of(s: &crate::settings::Settings) -> ZapretStatus {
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
        ZapretStatus {
            supported: false,
            dir: None,
            available: false,
            strategies: Vec::new(),
            strategy: None,
            running: false,
            problem: None,
            install_needed: false,
            testing: false,
            test_progress: None,
        }
    }
}

/// Файл, который пишет идущий подбор стратегии (пока он есть - идёт тест).
fn pick_progress_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        mac_data_dir().map(|d| d.join("strategy-test-progress"))
    }
    #[cfg(target_os = "windows")]
    {
        clod_zapret_dir().ok().map(|d| d.join("pick-progress.txt"))
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

fn pick_progress() -> (bool, Option<String>) {
    let Some(path) = pick_progress_path() else { return (false, None) };
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let text = text.trim().to_string();
            let testing = !text.is_empty();
            (testing, testing.then_some(text))
        }
        Err(_) => (false, None),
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
        let (id, found) = mac_choose(&pairs, Some(name.trim()))
            .filter(|(id, disp)| id.eq_ignore_ascii_case(name.trim()) || disp.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| "Такой стратегии в ZapretMac нет.".to_string())?;
        let s = crate::settings::set_zapret_strategy(found)?;
        if let Some(data) = mac_data_dir() {
            if data.join("lists").is_dir() {
                let _ = std::fs::write(data.join("selected-strategy"), format!("{id}\n"));
            }
        }
        // Если обход запущен и помощник уже стоит - применяем сразу, без пароля.
        if running() && mac_helper_ready() {
            if !crate::touchid::confirm("Сменить стратегию обхода") {
                return Err("Подтверждение по отпечатку пальца отменено.".into());
            }
            if mac_helper_request("start", Some(&id)).is_ok() {
                for _ in 0..25 {
                    if running() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            }
        }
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

// ─── Установка движка из GitHub (кнопка «Установить и включить») ──

/// Папка, куда Relab VPN сам ставит zapret (рядом с настройками).
fn clod_zapret_dir() -> Result<PathBuf, String> {
    Ok(crate::settings::app_dir()?.join("zapret"))
}

/// Выбрать zip-архив выпуска GitHub: сначала с подсказкой в имени (universal,
/// zapret-discord-youtube), иначе любой .zip.
pub fn pick_zip_asset(release_json: &str, hint: &str) -> Result<String, String> {
    let v: serde_json::Value =
        serde_json::from_str(release_json).map_err(|e| format!("GitHub ответил не JSON: {e}"))?;
    let assets = v.get("assets").and_then(|a| a.as_array());
    let hint = hint.to_ascii_lowercase();
    let mut any_zip: Option<String> = None;
    for a in assets.into_iter().flatten() {
        let name = a.get("name").and_then(|n| n.as_str()).unwrap_or("");
        let url = a.get("browser_download_url").and_then(|u| u.as_str()).unwrap_or("");
        let low = name.to_ascii_lowercase();
        if !low.ends_with(".zip") || url.is_empty() {
            continue;
        }
        if low.contains(&hint) {
            return Ok(url.to_string());
        }
        if any_zip.is_none() {
            any_zip = Some(url.to_string());
        }
    }
    any_zip.ok_or_else(|| "В последнем выпуске zapret на GitHub нет zip-архива.".to_string())
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent("clod-helper")
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(180))
        .build()
        .map_err(|e| format!("Не удалось подготовить запрос: {e}"))
}

/// Ссылка на zip последнего выпуска репозитория на GitHub.
fn latest_zip_url(repo: &str, hint: &str) -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let resp = http_client()?
        .get(&url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Не удалось узнать последний выпуск zapret на GitHub: {e}"))?;
    let text = resp.text().map_err(|e| format!("Не удалось прочитать ответ GitHub: {e}"))?;
    pick_zip_asset(&text, hint)
}

/// Скачать файл по HTTPS в dest.
fn download_to(url: &str, dest: &Path) -> Result<(), String> {
    let mut resp = http_client()?
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Не удалось скачать zapret с GitHub: {e}"))?;
    let mut file =
        std::fs::File::create(dest).map_err(|e| format!("Не удалось создать {}: {e}", dest.display()))?;
    std::io::copy(&mut resp, &mut file).map_err(|e| format!("Не удалось скачать zapret: {e}"))?;
    Ok(())
}

/// Распаковать zip в dest (папка создаётся заново).
fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| format!("Не удалось открыть архив: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Архив zapret не читается: {e}"))?;
    archive
        .extract(dest)
        .map_err(|e| format!("Не удалось распаковать архив zapret: {e}"))
}

/// Скачать последний выпуск и распаковать его в свежую папку Clod Helper.
fn fetch_and_extract(repo: &str, hint: &str) -> Result<PathBuf, String> {
    let url = latest_zip_url(repo, hint)?;
    let dir = clod_zapret_dir()?;
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Не удалось создать {}: {e}", dir.display()))?;
    let zip_path = dir.join("zapret.zip");
    let result = download_to(&url, &zip_path).and_then(|()| extract_zip(&zip_path, &dir));
    let _ = std::fs::remove_file(&zip_path);
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(dir)
}

/// Windows: папка со стратегиями внутри распакованного архива (в архиве
/// одна папка выпуска zapret-discord-youtube-2.0.0 или файлы в корне).
#[cfg(any(target_os = "windows", test))]
pub fn find_zapret_root(dir: &Path) -> Option<PathBuf> {
    if inspect(dir).is_ok() {
        return Some(dir.to_path_buf());
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && inspect(&path).is_ok() {
            return Some(path);
        }
    }
    None
}

/// Windows: скачать zapret-discord-youtube в папку Clod Helper и запомнить её.
#[cfg(target_os = "windows")]
fn ensure_win() -> Result<PathBuf, String> {
    let dir = fetch_and_extract(WIN_REPO, WIN_ASSET_HINT)?;
    let root = find_zapret_root(&dir).ok_or_else(|| "В скачанном архиве zapret нет стратегий.".to_string())?;
    let strategies = inspect(&root)?;
    crate::settings::with_settings(|s| {
        s.zapret_dir = Some(root.to_string_lossy().to_string());
        let saved_ok = s
            .zapret_strategy
            .as_deref()
            .is_some_and(|cur| strategies.iter().any(|x| x.eq_ignore_ascii_case(cur.trim())));
        if !saved_ok {
            s.zapret_strategy = choose_strategy(&strategies, None);
        }
        Ok(())
    })?;
    Ok(root)
}

/// macOS: скачать ZapretMac с GitHub и вернуть его Payload.
#[cfg(target_os = "macos")]
fn ensure_mac() -> Result<PathBuf, String> {
    let dir = fetch_and_extract(MAC_REPO, MAC_ASSET_HINT)?;
    let payload = dir.join("ZapretMac.app").join("Contents").join("Resources").join("Payload");
    if !mac_payload_ok(&payload) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err("В скачанном архиве нет ZapretMac.app. Попробуйте позже.".into());
    }
    Ok(payload)
}

// ─── Windows: запуск и остановка ────────────────────────────────

#[cfg(target_os = "windows")]
fn start_win() -> Result<ZapretStatus, String> {
    if running() {
        return Ok(status());
    }
    let s = crate::settings::load();
    let dir = match s.zapret_dir.as_deref().map(Path::new).filter(|p| inspect(p).is_ok()) {
        Some(p) => p.to_path_buf(),
        None => ensure_win()?,
    };
    let s = crate::settings::load();
    let strategies = inspect(&dir)?;
    let strategy = choose_strategy(&strategies, s.zapret_strategy.as_deref())
        .ok_or_else(|| "В папке нет стратегий general*.bat.".to_string())?;
    let proxies = crate::settings::effective_proxies(&s);
    if let Err(e) = apply_proxy_exclusions(Path::new(&dir), &proxies) {
        tracing::warn!("zapret: исключения прокси не записались: {e}");
    }
    let request = crate::elevate::Request::ZapretRun {
        dir: dir.to_string_lossy().to_string(),
        strategy,
    };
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
fn mac_data_dir() -> Option<PathBuf> {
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

/// Приложение ZapretMac в «Программах» (общее, пользователя или скачанное
/// самой программой в папку Clod Helper).
#[cfg(target_os = "macos")]
fn mac_app_payload() -> Option<PathBuf> {
    let mut apps = vec![PathBuf::from("/Applications/ZapretMac.app")];
    if let Some(home) = dirs::home_dir() {
        apps.push(home.join("Applications").join("ZapretMac.app"));
    }
    if let Ok(dir) = clod_zapret_dir() {
        apps.push(dir.join("ZapretMac.app"));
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
            testing: false,
            test_progress: None,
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
        testing: false,
        test_progress: None,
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

/// Служебный помощник zapret на macOS: root-LaunchDaemon, слушает
/// `helper-control` в папке данных ZapretMac и делает только start/stop/pick.
/// Ставится один раз (одно окно пароля), дальше запуск, остановка и подбор идут
/// без окна пароля.
#[cfg(target_os = "macos")]
const MAC_HELPER_LABEL: &str = "family.relab.vpn.zapret";
#[cfg(target_os = "macos")]
const MAC_HELPER_SCRIPT_PATH: &str = "/Library/Application Support/RelabVPN/zapret-helper.sh";
#[cfg(target_os = "macos")]
const MAC_HELPER_PLIST_PATH: &str =
    "/Library/LaunchDaemons/family.relab.vpn.zapret.plist";
#[cfg(target_os = "macos")]
const MAC_HELPER_STATE: &str = "/Library/Application Support/RelabVPN/zapret-helper";
#[cfg(target_os = "macos")]
const MAC_HELPER_SCRIPT: &str = r#"#!/bin/sh
set -u

DATA="${1:-}"
BASE="/Library/Application Support/ZapretMac"
STATE="/Library/Application Support/RelabVPN/zapret-helper"
RESULT="$STATE/result"
LAST="$STATE/last-nonce"

case "$DATA" in
    /Users/*/'Library/Application Support/ZapretMac') ;;
    *) exit 0 ;;
esac

/bin/mkdir -p "$STATE" 2>/dev/null || true

get() {
    /usr/bin/sed -n "s/^$1=//p" "$DATA/helper-control" 2>/dev/null | /usr/bin/head -1
}

write_result() {
    N=$1
    O=$2
    E=${3:-}
    TMP="$RESULT.tmp"
    {
        printf 'nonce=%s\n' "$N"
        printf 'ok=%s\n' "$O"
        if [ -n "$E" ]; then printf 'error=%s\n' "$E"; fi
    } >"$TMP" 2>/dev/null || return 1
    /bin/chmod 644 "$TMP" 2>/dev/null || true
    /usr/sbin/chown root:wheel "$TMP" 2>/dev/null || true
    /bin/mv -f "$TMP" "$RESULT" 2>/dev/null || true
}

while :; do
    if [ -f "$DATA/helper-control" ]; then
        NONCE=$(get nonce)
        LAST_NONCE=$(/bin/cat "$LAST" 2>/dev/null || true)
        if [ -n "$NONCE" ] && [ "$NONCE" != "$LAST_NONCE" ]; then
            printf '%s\n' "$NONCE" >"$LAST" 2>/dev/null || true
            ACTION=$(get action)
            STRATEGY=$(get strategy)
            TS=$(get ts)
            NOW=$(/bin/date +%s)
            AGE=999
            case "$TS" in *[!0-9]*|'') ;; *) AGE=$((NOW - TS)) ;; esac
            if [ "$AGE" -gt 120 ] || [ "$AGE" -lt -5 ]; then
                write_result "$NONCE" 0 "Запрос помощника устарел"
            else
                OK=1
                ERR=""
                case "$ACTION" in
                    start|restart)
                        if [ -n "$STRATEGY" ]; then
                            case "$STRATEGY" in
                                *[!a-z0-9-]*|'')
                                    OK=0
                                    ERR="Некорректная стратегия"
                                    ;;
                                *)
                                    if [ ! -f "$BASE/strategies/$STRATEGY.conf.in" ]; then
                                        OK=0
                                        ERR="Стратегия не найдена"
                                    elif ! printf '%s\n' "$STRATEGY" >"$DATA/selected-strategy" 2>/dev/null; then
                                        OK=0
                                        ERR="Не удалось записать стратегию"
                                    fi
                                    ;;
                            esac
                        fi
                        if [ "$OK" -eq 1 ]; then
                            if ! /bin/sh "$BASE/restart.sh" >/dev/null 2>&1; then
                                OK=0
                                ERR="Не удалось запустить ZapretMac"
                            fi
                        fi
                        ;;
                    stop)
                        /bin/sh "$BASE/stop.sh" >/dev/null 2>&1 || true
                        ;;
                    pick)
                        OWNER_UID=$(/usr/bin/stat -f %u "$DATA" 2>/dev/null || true)
                        OWNER_GID=$(/usr/bin/stat -f %g "$DATA" 2>/dev/null || true)
                        case "$OWNER_UID:$OWNER_GID" in
                            ''|:|*:|:*|*[!0-9:]*)
                                OK=0
                                ERR="Не удалось определить пользователя"
                                ;;
                            *)
                                if ! /bin/sh "$BASE/test-strategies.sh" "$BASE" "$DATA" "$OWNER_UID" "$OWNER_GID" >/dev/null 2>&1; then
                                    OK=0
                                    ERR="Тест стратегий завершился с ошибкой"
                                fi
                                ;;
                        esac
                        ;;
                    *)
                        OK=0
                        ERR="Неизвестное действие"
                        ;;
                esac
                write_result "$NONCE" "$OK" "$ERR"
            fi
            /bin/rm -f "$DATA/helper-control" 2>/dev/null || true
        fi
    fi
    /bin/sleep 0.5
done
"#;

/// XML-описание LaunchDaemon помощника (путь к папке данных пользователя).
#[cfg(target_os = "macos")]
fn mac_helper_plist(data: &Path) -> String {
    let data = crate::macos::xml_escape(&data.to_string_lossy());
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
    <key>Label</key>\n\
    <string>{MAC_HELPER_LABEL}</string>\n\
    <key>ProgramArguments</key>\n\
    <array>\n\
        <string>/bin/sh</string>\n\
        <string>{MAC_HELPER_SCRIPT_PATH}</string>\n\
        <string>{data}</string>\n\
    </array>\n\
    <key>RunAtLoad</key>\n\
    <true/>\n\
    <key>KeepAlive</key>\n\
    <true/>\n\
    <key>ThrottleInterval</key>\n\
    <integer>2</integer>\n\
    <key>StandardOutPath</key>\n\
    <string>/Library/Application Support/RelabVPN/zapret-helper.log</string>\n\
    <key>StandardErrorPath</key>\n\
    <string>/Library/Application Support/RelabVPN/zapret-helper.log</string>\n\
</dict>\n\
</plist>\n"
    )
}

/// Установлен и загружен ли помощник (без обращения к паролю).
#[cfg(target_os = "macos")]
fn mac_helper_ready() -> bool {
    if !Path::new(MAC_HELPER_PLIST_PATH).is_file() || !Path::new(MAC_HELPER_SCRIPT_PATH).is_file() {
        return false;
    }
    std::process::Command::new("/bin/launchctl")
        .args(["print", &format!("system/{MAC_HELPER_LABEL}")])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Разбор ответа помощника: `nonce=…`, `ok=1|0`, `error=…`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_helper_result(text: &str) -> (String, bool, Option<String>) {
    let mut nonce = String::new();
    let mut ok = false;
    let mut error = None;
    for line in text.lines() {
        if let Some((key, value)) = line.trim().split_once('=') {
            match key {
                "nonce" => nonce = value.trim().to_string(),
                "ok" => ok = value.trim() == "1",
                "error" => error = Some(value.trim().to_string()),
                _ => {}
            }
        }
    }
    (nonce, ok, error)
}

/// Shell-команда установки помощника (и Payload ZapretMac, если нужно).
#[cfg(target_os = "macos")]
fn mac_helper_install_shell(payload_to_install: Option<&Path>, data: &Path) -> String {
    use base64::Engine;
    let enc = |text: &str| base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
    let mut shell = String::from("set -e; ");
    if let Some(payload) = payload_to_install {
        let install = payload.join("install.sh");
        shell.push_str(&format!(
            "/bin/sh {} {} {}; ",
            sh_single_quote(&install.to_string_lossy()),
            sh_single_quote(&payload.to_string_lossy()),
            sh_single_quote(&data.to_string_lossy())
        ));
    }
    let plist = mac_helper_plist(data);
    shell.push_str(&format!(
        "/bin/launchctl bootout system/ru.iimperium.clodhelper.zapret >/dev/null 2>&1 || true; \
/bin/rm -f '/Library/LaunchDaemons/ru.iimperium.clodhelper.zapret.plist' '/Library/Application Support/ClodHelper/zapret-helper.sh'; \
/bin/rm -rf '/Library/Application Support/ClodHelper/zapret-helper'; \
/bin/mkdir -p '/Library/Application Support/RelabVPN' '{state}'; \
/bin/chmod 755 '/Library/Application Support/RelabVPN' '{state}'; \
/bin/echo {script} | /usr/bin/base64 -D > '{script_path}'; \
/usr/sbin/chown root:wheel '{script_path}'; /bin/chmod 755 '{script_path}'; \
/bin/echo {plist_b64} | /usr/bin/base64 -D > '{plist_path}'; \
/usr/sbin/chown root:wheel '{plist_path}'; /bin/chmod 644 '{plist_path}'; \
/bin/launchctl bootout system/{label} >/dev/null 2>&1 || true; \
/bin/launchctl enable system/{label} >/dev/null 2>&1 || true; \
I=0; while ! /bin/launchctl bootstrap system '{plist_path}' 2>/dev/null; do \
  I=$((I+1)); if [ \"$I\" -gt 10 ]; then exit 1; fi; \
  /bin/sleep 0.5; \
done; exit 0",
        state = MAC_HELPER_STATE,
        script = enc(MAC_HELPER_SCRIPT),
        script_path = MAC_HELPER_SCRIPT_PATH,
        plist_b64 = enc(&plist),
        plist_path = MAC_HELPER_PLIST_PATH,
        label = MAC_HELPER_LABEL
    ));
    shell
}

/// Поставить помощника (и при необходимости Payload ZapretMac) - одно окно
/// пароля. Дальше окно программы общается с помощником через файлы данных.
#[cfg(target_os = "macos")]
fn mac_ensure_helper(payload_to_install: Option<&Path>, data: &Path, prompt: &str) -> Result<(), String> {
    if mac_helper_ready() {
        return Ok(());
    }
    let shell = mac_helper_install_shell(payload_to_install, data);
    mac_privileged(&shell, prompt)
}

/// Передать помощнику действие (start с id стратегии, stop или pick) и
/// дождаться ответа. Без окна пароля.
#[cfg(target_os = "macos")]
fn mac_helper_request(action: &str, strategy: Option<&str>) -> Result<(), String> {
    let data = mac_data_dir().ok_or_else(|| "Не найдена папка пользователя.".to_string())?;
    std::fs::create_dir_all(&data).map_err(|e| format!("Не удалось создать {}: {e}", data.display()))?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?;
    let nonce = now.as_nanos().to_string();
    let mut body = format!("nonce={nonce}\naction={action}\nts={}\n", now.as_secs());
    if let Some(strategy) = strategy {
        body.push_str(&format!("strategy={strategy}\n"));
    }
    let tmp = data.join("helper-control.tmp");
    let control = data.join("helper-control");
    std::fs::write(&tmp, body).map_err(|e| format!("Не удалось передать запрос помощнику: {e}"))?;
    std::fs::rename(&tmp, &control).map_err(|e| format!("Не удалось передать запрос помощнику: {e}"))?;
    let wait = if action == "pick" { 900 } else { 60 };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait);
    let result_path = Path::new(MAC_HELPER_STATE).join("result");
    loop {
        if let Ok(text) = std::fs::read_to_string(&result_path) {
            let (got, ok, error) = parse_helper_result(&text);
            if got == nonce {
                if ok {
                    return Ok(());
                }
                return Err(error.unwrap_or_else(|| "Помощник ZapretMac не выполнил действие.".into()));
            }
        }
        if std::time::Instant::now() > deadline {
            let _ = std::fs::remove_file(&control);
            return Err(if action == "pick" {
                "Подбор стратегии не завершился за отведённое время.".into()
            } else {
                "Помощник ZapretMac не ответил. Перезапустите программу или повторите.".into()
            });
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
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

/// macOS: поставить помощника сразу при запуске приложения, если ZapretMac
/// уже установлен (одно окно пароля). При отмене тихо ждём следующего раза.
#[cfg(target_os = "macos")]
pub fn mac_bootstrap_helper() {
    if mac_helper_ready() || mac_installed_payload().is_none() {
        return;
    }
    let Some(data) = mac_data_dir() else { return };
    let _ = mac_ensure_helper(None, &data, "Clod Helper ставит служебного помощника обхода блокировок.");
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
    let payload = match installed.clone().or_else(mac_app_payload) {
        Some(p) => p,
        None => ensure_mac()?,
    };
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
    let had_helper = mac_helper_ready();
    if !had_helper {
        let need = if installed.is_some() { None } else { Some(payload.as_path()) };
        mac_ensure_helper(
            need,
            &data,
            "Clod Helper устанавливает обход блокировок и служебного помощника (ZapretMac).",
        )?;
    } else if !crate::touchid::confirm("Включить обход блокировок") {
        return Err("Подтверждение по отпечатку пальца отменено.".into());
    }
    // Дальше запуск идёт через помощника - без пароля.
    mac_helper_request("start", Some(&id))?;
    for _ in 0..75 {
        if running() {
            return Ok(status());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Err("Помощник запустил службу, но utunws не появился. Проверьте ZapretMac и повторите.".into())
}

#[cfg(target_os = "macos")]
fn stop_mac() -> Result<ZapretStatus, String> {
    if !running() {
        return Ok(status());
    }
    let data = mac_data_dir().ok_or_else(|| "Не найдена папка пользователя.".to_string())?;
    let had_helper = mac_helper_ready();
    if !had_helper {
        mac_ensure_helper(None, &data, "Clod Helper ставит помощника для остановки обхода.")?;
    } else if !crate::touchid::confirm("Выключить обход блокировок") {
        return Err("Подтверждение по отпечатку пальца отменено.".into());
    }
    mac_helper_request("stop", None)?;
    for _ in 0..50 {
        if !running() {
            return Ok(status());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Err("Не удалось остановить utunws. Повторите «Выключить» ещё раз.".into())
}

/// Запустить перебор стратегий и выбрать лучшую. Во время теста ZapretStatus
/// показывает testing и test_progress.
pub fn pick_best() -> Result<ZapretStatus, String> {
    #[cfg(target_os = "macos")]
    {
        pick_mac()
    }
    #[cfg(target_os = "windows")]
    {
        pick_win()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Err("Подбор стратегии доступен только в Windows и macOS.".into())
    }
}

/// macOS: штатный тест стратегий ZapretMac (test-strategies.sh) через
/// служебного помощника (без окна пароля, если помощник уже стоит). Он сам
/// гоняет YouTube и Discord по каждой стратегии и пишет отчёт
/// «strategy-test.txt»; мы применяем лучшую из отчёта.
#[cfg(target_os = "macos")]
fn pick_mac() -> Result<ZapretStatus, String> {
    if let Some(iface) = mac_vpn_tunnel(&mac_default_route()) {
        return Err(format!(
            "Включён VPN (туннель {iface}). Подбор стратегий работает только с прямым подключением: выключите VPN и повторите."
        ));
    }
    let s = crate::settings::load();
    let installed = mac_installed_payload();
    let payload = match installed.clone().or_else(mac_app_payload) {
        Some(p) => p,
        None => ensure_mac()?,
    };
    let pairs = parse_mac_strategies(&std::fs::read_to_string(payload.join("strategies.tsv")).unwrap_or_default());
    let (current_id, _) = mac_choose(&pairs, s.zapret_strategy.as_deref())
        .ok_or_else(|| "В ZapretMac нет списка стратегий (strategies.tsv).".to_string())?;
    let data = mac_data_dir().ok_or_else(|| "Не найдена папка пользователя.".to_string())?;
    mac_prepare_user_data(&data, &payload, &current_id)?;
    let proxies = crate::settings::effective_proxies(&s);
    if let Err(e) = apply_proxy_exclusions(&data, &proxies) {
        tracing::warn!("zapret: исключения прокси не записались: {e}");
    }
    let had_helper = mac_helper_ready();
    if !had_helper {
        let need = if installed.is_some() { None } else { Some(payload.as_path()) };
        mac_ensure_helper(need, &data, "Clod Helper ставит помощника для подбора стратегии.")?;
    } else if !crate::touchid::confirm("Подобрать стратегию обхода") {
        return Err("Подтверждение по отпечатку пальца отменено.".into());
    }
    let was_running = running();
    let _ = std::fs::remove_file(data.join("strategy-test-cancel"));
    if let Err(e) = mac_helper_request("pick", None) {
        let _ = std::fs::remove_file(data.join("strategy-test-progress"));
        let _ = std::fs::remove_file(data.join("strategy-test-cancel"));
        return Err(e);
    }
    let report = std::fs::read_to_string(data.join("strategy-test.txt")).unwrap_or_default();
    let (id, name) = winner_from_report(&pairs, &report)?;
    let _ = crate::settings::set_zapret_strategy(name);
    if let Err(e) = std::fs::write(data.join("selected-strategy"), format!("{id}\n")) {
        return Err(format!("Не удалось записать стратегию ZapretMac: {e}"));
    }
    if was_running {
        mac_helper_request("start", Some(&id))?;
        for _ in 0..50 {
            if running() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    Ok(status())
}

/// Windows: elevated-процесс сам перебирает стратегии, пробует YouTube и
/// Discord напрямую (мимо прокси) и оставляет лучшую запущенной.
#[cfg(target_os = "windows")]
fn pick_win() -> Result<ZapretStatus, String> {
    let s = crate::settings::load();
    let dir = match s.zapret_dir.as_deref().map(Path::new).filter(|p| inspect(p).is_ok()) {
        Some(p) => p.to_path_buf(),
        None => ensure_win()?,
    };
    let strategies = inspect(&dir)?;
    let progress = clod_zapret_dir()?.join("pick-progress.txt");
    let _ = std::fs::remove_file(&progress);
    let request = crate::elevate::Request::ZapretPick {
        dir: dir.to_string_lossy().to_string(),
        strategies: strategies.clone(),
        progress: progress.to_string_lossy().to_string(),
    };
    let outcome = crate::elevate::run("zapret-pick", &request)?;
    let _ = std::fs::remove_file(&progress);
    if outcome.cancelled {
        return Err("Запрос прав администратора отклонён.".into());
    }
    let result: Option<serde_json::Value> = outcome.result.as_deref().and_then(|r| serde_json::from_str(r).ok());
    let ok = outcome.success && result.as_ref().is_some_and(|r| r["ok"] == true);
    if !ok {
        let detail = result.as_ref().and_then(|r| r["error"].as_str()).filter(|e| !e.is_empty());
        return Err(match detail {
            Some(e) => format!("Подбор стратегии: {e}"),
            None => format!("Не удалось подобрать стратегию ({})", outcome.detail),
        });
    }
    let winner = result.as_ref().and_then(|r| r["strategy"].as_str()).unwrap_or("").trim();
    let found = strategies
        .iter()
        .find(|x| x.eq_ignore_ascii_case(winner))
        .cloned()
        .ok_or_else(|| "Тест выбрал неизвестную стратегию.".to_string())?;
    let _ = crate::settings::set_zapret_strategy(found);
    Ok(status())
}

/// В elevated-процессе Windows: перебрать стратегии, проверить YouTube и
/// Discord без прокси и оставить лучшую запущенной. Прогресс - в progress.
#[cfg(target_os = "windows")]
pub fn pick_elevated(dir: &str, strategies: &[String], progress: &str) -> Result<serde_json::Value, String> {
    let dir = Path::new(dir);
    let allowed = inspect(dir)?;
    let list: Vec<String> = strategies
        .iter()
        .filter(|s| allowed.iter().any(|a| a.eq_ignore_ascii_case(s)))
        .cloned()
        .collect();
    if list.is_empty() {
        return Err("В папке zapret нет стратегий.".into());
    }
    let _ = stop_elevated();
    let targets = ["https://www.youtube.com/", "https://discord.com/"];
    let mut best: Option<(String, usize, u128)> = None;
    let result = (|| -> Result<String, String> {
        for (i, strategy) in list.iter().enumerate() {
            let _ = std::fs::write(progress, format!("Стратегия {}/{}: {}", i + 1, list.len(), strategy));
            let bat = dir.join(strategy);
            let status = std::process::Command::new("cmd.exe")
                .arg("/C")
                .arg(&bat)
                .current_dir(dir)
                .status()
                .map_err(|e| format!("Не удалось запустить {strategy}: {e}"))?;
            if !status.success() {
                continue;
            }
            let mut up = false;
            for _ in 0..30 {
                if !winws_pids().is_empty() {
                    up = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            if !up {
                continue;
            }
            let (ok, total_ms) = probe_targets(&targets);
            let _ = stop_elevated();
            let better = match &best {
                None => true,
                Some((_, best_ok, best_ms)) => ok > *best_ok || (ok == *best_ok && total_ms < *best_ms),
            };
            if ok > 0 && better {
                best = Some((strategy.clone(), ok, total_ms));
            }
            if ok == targets.len() {
                break;
            }
        }
        let (winner, _, _) = best.ok_or_else(|| "Ни одна стратегия не открыла YouTube и Discord.".to_string())?;
        let bat = dir.join(&winner);
        let status = std::process::Command::new("cmd.exe")
            .arg("/C")
            .arg(&bat)
            .current_dir(dir)
            .status()
            .map_err(|e| format!("Не удалось запустить лучшую стратегию: {e}"))?;
        if !status.success() {
            return Err(format!("Лучшая стратегия {winner} не запустилась."));
        }
        for _ in 0..30 {
            if !winws_pids().is_empty() {
                return Ok(winner);
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        Err(format!("Лучшая стратегия {winner} запустилась, но winws2 не появился."))
    })();
    let _ = std::fs::remove_file(progress);
    result.map(|winner| serde_json::json!({ "strategy": winner }))
}

/// Проба целей напрямую (без системного прокси): сколько ответили и за сколько.
#[cfg(target_os = "windows")]
fn probe_targets(targets: &[&str]) -> (usize, u128) {
    let Ok(client) = reqwest::blocking::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) clod-helper")
        .no_proxy()
        .connect_timeout(std::time::Duration::from_secs(2))
        .timeout(std::time::Duration::from_secs(4))
        .build()
    else {
        return (0, u128::MAX);
    };
    let mut ok = 0;
    let mut total_ms: u128 = 0;
    for url in targets {
        let started = std::time::Instant::now();
        if client.get(*url).send().is_ok() {
            ok += 1;
            total_ms += started.elapsed().as_millis();
        }
    }
    (ok, if ok == 0 { u128::MAX } else { total_ms })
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
        // Нет general-alt11 - неизвестное сохранённое даёт fallback simple-fake.
        assert_eq!(mac_choose(&pairs, Some("нет такой")).unwrap().0, "general-simple-fake");
        assert_eq!(mac_choose(&pairs, None).unwrap().0, "general-simple-fake");
        // С general-alt11 в списке и пустым/неизвестным сохранённым - она (проверена на ТСПУ).
        let with_alt11 = parse_mac_strategies(
            "general\tgeneral\ngeneral-alt11\tgeneral (ALT11)\ngeneral-simple-fake\tgeneral (SIMPLE FAKE)\n",
        );
        assert_eq!(mac_choose(&with_alt11, None).unwrap(), ("general-alt11".into(), "general (ALT11)".into()));
        assert_eq!(mac_choose(&with_alt11, Some("нет такой")).unwrap().0, "general-alt11");
        // Без обеих - первая.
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
    fn zip_asset_picks_universal_and_falls_back() {
        let json = r#"{"assets":[{"name":"zapret-discord-youtube-2.0.0.rar","browser_download_url":"https://x/a.rar"},{"name":"zapret-discord-youtube-2.0.0.zip","browser_download_url":"https://x/a.zip"},{"name":"ZapretMac-macOS-universal.zip","browser_download_url":"https://x/m.zip"}]}"#;
        assert_eq!(pick_zip_asset(json, "universal").unwrap(), "https://x/m.zip");
        assert_eq!(pick_zip_asset(json, "zapret-discord-youtube").unwrap(), "https://x/a.zip");
        assert_eq!(pick_zip_asset(json, "нет-такого").unwrap(), "https://x/a.zip");
        assert!(pick_zip_asset(r#"{"assets":[]}"#, "universal").is_err());
        assert!(pick_zip_asset("не json", "universal").is_err());
    }

    #[test]
    fn zip_extracts_and_windows_root_is_found() {
        let dir = temp_dir("zip");
        let zip_path = dir.join("a.zip");
        {
            let f = fs::File::create(&zip_path).unwrap();
            let mut w = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            w.add_directory("zapret-discord-youtube-2.0.0/bin/", opts).unwrap();
            w.start_file("zapret-discord-youtube-2.0.0/bin/winws2.exe", opts).unwrap();
            std::io::Write::write_all(&mut w, b"x").unwrap();
            w.start_file("zapret-discord-youtube-2.0.0/general.bat", opts).unwrap();
            std::io::Write::write_all(&mut w, b"@echo off").unwrap();
            w.finish().unwrap();
        }
        let out = dir.join("out");
        extract_zip(&zip_path, &out).unwrap();
        let root = find_zapret_root(&out).unwrap();
        assert!(root.ends_with("zapret-discord-youtube-2.0.0"));
        assert_eq!(inspect(&root).unwrap(), vec!["general.bat"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "ходит в сеть: проверка скачивания движков с GitHub"]
    fn live_github_downloads_install() {
        // macOS: архив ZapretMac даёт рабочий Payload.
        let url = latest_zip_url(MAC_REPO, MAC_ASSET_HINT).expect("ссылка macOS");
        assert!(url.ends_with(".zip"), "{url}");
        let dir = temp_dir("live-mac");
        let zip_path = dir.join("mac.zip");
        download_to(&url, &zip_path).expect("скачать ZapretMac");
        extract_zip(&zip_path, &dir).expect("распаковать ZapretMac");
        let payload = dir.join("ZapretMac.app").join("Contents").join("Resources").join("Payload");
        assert!(payload.join("strategies.tsv").is_file());
        assert!(payload.join("bin").join("utunws").is_file());
        let _ = fs::remove_dir_all(&dir);

        // Windows: архив zapret-discord-youtube даёт папку со стратегиями general*.bat.
        let url = latest_zip_url(WIN_REPO, WIN_ASSET_HINT).expect("ссылка Windows");
        assert!(url.ends_with(".zip"), "{url}");
        let dir = temp_dir("live-win");
        let zip_path = dir.join("win.zip");
        download_to(&url, &zip_path).expect("скачать zapret");
        extract_zip(&zip_path, &dir).expect("распаковать zapret");
        let root = find_zapret_root(&dir).expect("папка выпуска");
        assert!(inspect(&root).unwrap().iter().any(|s| s == "general.bat"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pick_report_parses_winner_and_ties() {
        let report = "2026-12-22 12:00:00\nTLS1.3: yes\n\nStrategy  Score\ngeneral (ALT11) 36/36\n\nЛучшая: general (ALT11) (36/36)\n";
        assert_eq!(parse_pick_report(report).unwrap(), vec!["general (ALT11)"]);

        // Равные очки: несколько имён через запятую.
        let tie = "\nЛучшая: general (ALT11), general (ALT2) (35/36)\n";
        assert_eq!(parse_pick_report(tie).unwrap(), vec!["general (ALT11)", "general (ALT2)"]);

        let none = "\nЛучшая: не определена\n";
        assert!(parse_pick_report(none).unwrap_err().contains("Ни одна"));

        assert!(parse_pick_report("без итога").is_err());
    }

    #[test]
    fn winner_from_report_maps_names_to_ids() {
        let pairs = parse_mac_strategies(
            "general\tgeneral\ngeneral-alt11\tgeneral (ALT11)\ngeneral-alt2\tgeneral (ALT2)\n",
        );
        let (id, name) = winner_from_report(&pairs, "\nЛучшая: general (ALT11) (36/36)\n").unwrap();
        assert_eq!((id.as_str(), name.as_str()), ("general-alt11", "general (ALT11)"));
        // Первое известное из равных по очкам.
        let (id, _) = winner_from_report(&pairs, "\nЛучшая: незнакомая, general (ALT2) (30/36)\n").unwrap();
        assert_eq!(id, "general-alt2");
        assert!(winner_from_report(&pairs, "\nЛучшая: незнакомая (1/36)\n").is_err());
    }

    #[test]
    #[ignore = "живой тест: перебирает стратегии ZapretMac (нужен пароль администратора)"]
    fn live_pick_mac_selects_strategy() {
        #[cfg(target_os = "macos")]
        {
            let before = crate::zapret::status();
            let after = crate::zapret::pick_best().expect("подбор стратегии");
            assert!(after.strategy.is_some(), "стратегия не выбрана: {:?}", after);
            assert!(!after.testing, "тест не завершился");
            assert!(after.test_progress.is_none(), "шаг теста не очищен");
            println!(
                "до: {:?} (запущен={}), после: {:?} (запущен={})",
                before.strategy, before.running, after.strategy, after.running
            );
        }
    }

    #[test]
    fn helper_result_is_parsed() {
        let (nonce, ok, error) = parse_helper_result("nonce=123\nok=1\n");
        assert_eq!(nonce, "123");
        assert!(ok);
        assert_eq!(error, None);
        let (nonce, ok, error) = parse_helper_result("nonce=9\nok=0\nerror=Стратегия не найдена\n");
        assert_eq!(nonce, "9");
        assert!(!ok);
        assert_eq!(error.as_deref(), Some("Стратегия не найдена"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn helper_script_handles_start_stop_pick() {
        let root = temp_dir("helper-sim");
        let base = root.join("base");
        let data = root.join("data");
        let state = root.join("state");
        fs::create_dir_all(base.join("strategies")).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&state).unwrap();
        fs::write(base.join("strategies").join("general-alt11.conf.in"), b"").unwrap();
        let calls = base.join("calls");
        for action in ["restart", "stop"] {
            fs::write(
                base.join(format!("{action}.sh")),
                format!("#!/bin/sh\necho {action} >> \"{}\"\nexit 0\n", calls.display()),
            )
            .unwrap();
        }
        fs::write(
            base.join("test-strategies.sh"),
            format!(
                "#!/bin/sh\necho \"pick $1 $2 $3 $4\" >> \"{}\"\nprintf '\\nЛучшая: general (ALT11) (36/36)\\n' > \"$2/strategy-test.txt\"\nexit 0\n",
                calls.display()
            ),
        )
        .unwrap();
        // Копия скрипта помощника с подменой системных путей (тест не root).
        let script = MAC_HELPER_SCRIPT
            .replace(
                "BASE=\"/Library/Application Support/ZapretMac\"",
                &format!("BASE=\"{}\"", base.display()),
            )
            .replace(
                "STATE=\"/Library/Application Support/RelabVPN/zapret-helper\"",
                &format!("STATE=\"{}\"", state.display()),
            )
            .replace(
                "case \"$DATA\" in\n    /Users/*/'Library/Application Support/ZapretMac') ;;\n    *) exit 0 ;;\nesac",
                ":",
            );
        let script_path = root.join("helper.sh");
        fs::write(&script_path, &script).unwrap();
        let mut child = std::process::Command::new("/bin/sh")
            .arg(&script_path)
            .arg(&data)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let request = |nonce: &str, body: &str, expect_ok: bool| -> Option<String> {
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            fs::write(data.join("helper-control.tmp"), format!("nonce={nonce}\n{body}\nts={ts}\n")).unwrap();
            fs::rename(data.join("helper-control.tmp"), data.join("helper-control")).unwrap();
            let result = state.join("result");
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
            loop {
                if let Ok(t) = fs::read_to_string(&result) {
                    let (got, ok, error) = parse_helper_result(&t);
                    if got == nonce {
                        assert_eq!(ok, expect_ok, "nonce {nonce}: {t}");
                        return error;
                    }
                }
                if std::time::Instant::now() > deadline {
                    panic!("помощник не ответил на {nonce}");
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        };
        request("1", "action=start\nstrategy=general-alt11", true);
        assert_eq!(fs::read_to_string(data.join("selected-strategy")).unwrap(), "general-alt11\n");
        request("2", "action=start\nstrategy=../../../etc/passwd", false);
        let err = request("3", "action=sop", false);
        assert_eq!(err.as_deref(), Some("Неизвестное действие"));
        request("4", "action=stop", true);
        request("5", "action=pick", true);
        let log = fs::read_to_string(&calls).unwrap();
        assert!(log.contains("restart"), "{log}");
        assert!(log.contains("stop"), "{log}");
        assert!(log.contains(&format!("pick {} {}", base.display(), data.display())), "{log}");
        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_helper_script_and_plist_are_valid() {
        let dir = temp_dir("helper");
        let script = dir.join("helper.sh");
        fs::write(&script, MAC_HELPER_SCRIPT).unwrap();
        let status = std::process::Command::new("/bin/sh")
            .args(["-n", script.to_str().unwrap()])
            .status()
            .unwrap();
        assert!(status.success(), "у helper-скрипта синтаксическая ошибка");
        let plist = mac_helper_plist(Path::new("/Users/u/Library/Application Support/ZapretMac"));
        assert!(plist.contains("<string>family.relab.vpn.zapret</string>"));
        assert!(plist.contains("<string>/Library/Application Support/RelabVPN/zapret-helper.sh</string>"));
        assert!(plist.contains("<string>/Users/u/Library/Application Support/ZapretMac</string>"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "живой тест: помощник zapret - стоп/старт по отпечатку пальца"]
    fn live_helper_stop_start_without_prompt() {
        #[cfg(target_os = "macos")]
        {
            assert!(crate::zapret::mac_helper_ready(), "помощник не установлен");
            if crate::zapret::status().running {
                let t = std::time::Instant::now();
                let stopped = crate::zapret::stop().expect("остановить по отпечатку");
                assert!(!stopped.running, "utunws остался запущен");
                println!("остановка по отпечатку: {:?}", t.elapsed());
            }
            let t = std::time::Instant::now();
            let started = crate::zapret::start().expect("запустить по отпечатку");
            assert!(started.running, "обход не поднялся");
            println!("запуск по отпечатку: {:?}, стратегия {:?}", t.elapsed(), started.strategy);
        }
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
