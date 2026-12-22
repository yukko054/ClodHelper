import { invoke } from "@tauri-apps/api/core";

/** Страница загрузки zapret-discord-youtube (последний выпуск, Flowseal). */
export const ZAPRET_DOWNLOAD_URL = "https://github.com/Flowseal/zapret-discord-youtube/releases/latest";

/** Состояние раздела «Обход блокировок» в «Инструментах» (Windows). */
export interface ZapretStatus {
  /** Обход работает только в Windows (WinDivert). */
  supported: boolean;
  /** Выбранная папка zapret или null. */
  dir: string | null;
  /** В папке есть bin\winws2.exe и хотя бы одна стратегия general*.bat. */
  available: boolean;
  /** Стратегии папки в порядке показа. */
  strategies: string[];
  /** Выбранная стратегия (или стратегия по умолчанию, или первая). */
  strategy: string | null;
  /** Процесс winws2.exe сейчас запущен. */
  running: boolean;
  /** Что не так с папкой - короткий текст для человека. */
  problem: string | null;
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
