import { invoke } from "@tauri-apps/api/core";

/** Страница загрузки zapret-discord-youtube (Windows, выпуски Flowseal). */
export const ZAPRET_DOWNLOAD_URL = "https://github.com/Flowseal/zapret-discord-youtube/releases/latest";

/** Страница загрузки ZapretMac (macOS, выпуски Flowseal). */
export const ZAPRET_MAC_DOWNLOAD_URL =
  "https://github.com/Flowseal/zapret-mac-discord-youtube/releases/latest";

/** Состояние раздела «Обход блокировок» в «Инструментах» (Windows и macOS). */
export interface ZapretStatus {
  /** Обход работает в Windows и macOS. */
  supported: boolean;
  /** Windows: выбранная папка zapret; на macOS null. */
  dir: string | null;
  /** Движок найден: Windows - папка zapret, macOS - ZapretMac. */
  available: boolean;
  /** Стратегии в порядке показа. */
  strategies: string[];
  /** Выбранная стратегия (или стратегия по умолчанию, или первая). */
  strategy: string | null;
  /** Процесс обхода сейчас запущен: winws2.exe или utunws. */
  running: boolean;
  /** Что не так - короткий текст для человека. */
  problem: string | null;
  /** macOS: ZapretMac найден, но служба ещё не установлена - первый запуск установит её. */
  install_needed: boolean;
  /** Сейчас идёт подбор стратегии (тест перебирает стратегии). */
  testing: boolean;
  /** Текущий шаг подбора («Стратегия 5/21: …»). */
  test_progress: string | null;
}

/** Папка zapret, стратегии и запущен ли winws2.exe. */
export async function zapretStatus(): Promise<ZapretStatus> {
  return invoke<ZapretStatus>("zapret_status");
}

/** Выбрать папку zapret (null - забыть папку). */
export async function zapretSetDir(path: string | null): Promise<ZapretStatus> {
  return invoke<ZapretStatus>("zapret_set_dir", { path });
}

/** Выбрать стратегию general*.bat из папки. */
export async function zapretSetStrategy(name: string): Promise<ZapretStatus> {
  return invoke<ZapretStatus>("zapret_set_strategy", { name });
}

/** Запустить обход (одно окно прав администратора). */
export async function zapretStart(): Promise<ZapretStatus> {
  return invoke<ZapretStatus>("zapret_start");
}

/** Остановить обход (winws2.exe). */
export async function zapretStop(): Promise<ZapretStatus> {
  return invoke<ZapretStatus>("zapret_stop");
}

/** Подобрать лучшую стратегию перебором (окно прав администратора). */
export async function zapretPick(): Promise<ZapretStatus> {
  return invoke<ZapretStatus>("zapret_pick");
}
