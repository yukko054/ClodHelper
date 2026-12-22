import { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Check, ChevronDown, ExternalLink, Globe2, Loader2, Sparkles } from "lucide-react";
import { Button } from "./Button";
import { cn } from "../lib/cn";
import { fadeInUp } from "../lib/motion";
import { isMac, isWindows } from "../lib/platform";
import {
  ZAPRET_DOWNLOAD_URL,
  ZAPRET_MAC_DOWNLOAD_URL,
  zapretSetDir,
  zapretSetStrategy,
  zapretStart,
  zapretStatus,
  zapretStop,
  zapretPick,
  type ZapretStatus,
} from "../lib/zapret";

/** Имя папки из полного пути (Windows и macOS). */
const folderName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

/*
  Обход блокировок YouTube и Discord через zapret (Flowseal).
  Windows - папка zapret-discord-youtube: стратегия general*.bat запускается от
  администратора. macOS - ZapretMac из «Программ»: программа сама находит его,
  при первом запуске ставит службу и дальше управляет стратегией и utunws.
  Перед запуском адреса прокси из пула дописываются в исключения zapret: мост
  продолжает ходить через прокси, остальное zapret отпускает напрямую.
*/
export function ZapretCard() {
  const [st, setSt] = useState<ZapretStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [picking, setPicking] = useState(false);
  const [openList, setOpenList] = useState(false);
  const listRef = useRef<HTMLDivElement | null>(null);

  const load = useCallback(async () => {
    try {
      setSt(await zapretStatus());
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  // Пока идёт подбор стратегии, раз в секунду спрашиваем шаг теста.
  useEffect(() => {
    if (!picking) return;
    const timer = window.setInterval(() => {
      zapretStatus()
        .then((next) => setSt(next))
        .catch(() => {});
    }, 1000);
    return () => window.clearInterval(timer);
  }, [picking]);

  // Список стратегий закрывается по нажатию мимо (как у пикера прокси).
  useEffect(() => {
    if (!openList) return;
    const close = (e: MouseEvent) => {
      if (!listRef.current?.contains(e.target as Node)) setOpenList(false);
    };
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [openList]);

  if (!isWindows && !isMac) return null;

  const pick = async () => {
    setError(null);
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const dir = await open({ directory: true, multiple: false, title: "Папка zapret-discord-youtube" });
      if (!dir || Array.isArray(dir)) return;
      setBusy(true);
      setSt(await zapretSetDir(dir));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const choose = async (name: string) => {
    setOpenList(false);
    if (!st || name === st.strategy) return;
    setError(null);
    setBusy(true);
    try {
      setSt(await zapretSetStrategy(name));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const toggle = async () => {
    if (!st) return;
    setError(null);
    setBusy(true);
    try {
      setSt(st.running ? await zapretStop() : await zapretStart());
    } catch (e) {
      setError(String(e));
      void load();
    } finally {
      setBusy(false);
    }
  };

  const pickBest = async () => {
    if (!st) return;
    setError(null);
    setPicking(true);
    try {
      setSt(await zapretPick());
    } catch (e) {
      setError(String(e));
      void load();
    } finally {
      setPicking(false);
    }
  };

  const lock = busy || picking;
  const testing = picking || !!st?.testing;
  const progress = testing
    ? st?.test_progress
      ? `Подбор стратегии: ${st.test_progress}`
      : "Подбор стратегии: перебираю варианты, это займёт 1–3 минуты…"
    : null;

  const openSite = () =>
    void import("@tauri-apps/plugin-opener").then((m) => m.openUrl(isMac ? ZAPRET_MAC_DOWNLOAD_URL : ZAPRET_DOWNLOAD_URL));
  const ready = !!st?.available && !!st.strategy;
  const missing =
    st?.problem ??
    (isMac
      ? "ZapretMac ещё не установлен. Clod Helper сам скачает его с GitHub и установит."
      : "Zapret ещё не установлен. Clod Helper сам скачает архив с GitHub и установит.");
  const installHint = isMac
    ? "Скачается ZapretMac с GitHub (Flowseal). Первый запуск попросит один пароль администратора (установка помощника), дальше — отпечаток пальца (Touch ID). Выключите VPN-туннели (Happ и др.) — с ними обход не работает."
    : "Скачается zapret-discord-youtube с GitHub (Flowseal). Запуск попросит права администратора.";
  const hintBase = isMac
    ? st?.install_needed
      ? "Первый запуск установит ZapretMac и помощника: один пароль администратора, дальше подтверждение — отпечатком пальца (Touch ID). Адреса ваших прокси из пула дописываются в исключения zapret — он их не трогает."
      : "Подтверждение — отпечатком пальца (Touch ID), служба идёт под правами администратора; если помощник ещё не установлен, первый раз попросит пароль. Адреса ваших прокси из пула дописываются в исключения zapret — он их не трогает."
    : "Запуск попросит права администратора. Адреса ваших прокси из пула дописываются в исключения zapret — он их не трогает.";
  const hint =
    st?.running && isWindows
      ? `${hintBase} Смена стратегии применится после «Выключить» и «Включить».`
      : hintBase;

  return (
    <motion.section variants={fadeInUp} className="surface-card mt-3 overflow-hidden">
      <div className="p-3.5">
        <div className="flex items-center gap-3">
          <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-vb-border bg-vb-surface-2 text-vb-silver">
            <Globe2 className="h-[18px] w-[18px]" strokeWidth={1.8} />
          </span>
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <span className="text-[14px] font-semibold leading-tight text-vb-fg">Обход блокировок</span>
              {testing && (
                <span className="inline-flex items-center gap-1 rounded-full bg-vb-surface-2 px-2 py-0.5 text-[11px] font-medium text-vb-silver">
                  <Loader2 className="h-3 w-3 animate-spin" />
                  Подбираю…
                </span>
              )}
              {st?.running && !testing && (
                <span className="inline-flex items-center gap-1 rounded-full bg-vb-emerald/[0.12] px-2 py-0.5 text-[11px] font-medium text-vb-emerald">
                  <Check className="h-3 w-3" strokeWidth={2.4} />
                  Работает
                </span>
              )}
            </div>
            <div className="mt-0.5 text-[12px] leading-snug text-vb-silver-faint">
              YouTube и Discord через zapret, без прокси
            </div>
          </div>
        </div>

        {!st ? (
          <div className="mt-3 text-[12px] text-vb-silver-faint">Проверяю…</div>
        ) : !st.available ? (
          <>
            <p className="mt-3 text-[12.5px] leading-relaxed text-vb-silver">{missing}</p>
            <div className="mt-3 flex flex-wrap items-center gap-2">
              <Button variant="primary" size="sm" disabled={busy} onClick={() => void toggle()}>
                {busy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Globe2 className="h-3.5 w-3.5" />}
                Установить и включить
              </Button>
            </div>
            <p className="mt-2.5 text-[11px] leading-snug text-vb-silver-faint">{installHint}</p>
          </>
        ) : (
          <>
            {isWindows && (
              <div className="mt-3 flex items-center justify-between gap-3 rounded-lg border border-vb-border bg-vb-surface-2/50 px-3 py-2">
                <div className="min-w-0">
                  <div className="text-[11px] text-vb-silver-faint">Папка</div>
                  <div className="truncate text-[12.5px] font-medium text-vb-fg" title={st.dir ?? ""}>
                    {folderName(st.dir ?? "")}
                  </div>
                </div>
                <button
                  type="button"
                  disabled={lock}
                  onClick={() => void pick()}
                  className="shrink-0 rounded-md px-2 py-1 text-[11.5px] font-medium text-vb-silver transition-colors hover:bg-vb-surface-2 hover:text-vb-fg disabled:opacity-40"
                >
                  Сменить
                </button>
              </div>
            )}

            <div className="relative mt-2.5" ref={listRef}>
              <div className="mb-1 text-[11px] text-vb-silver-faint">Стратегия</div>
              <button
                type="button"
                disabled={lock}
                aria-haspopup="listbox"
                aria-expanded={openList}
                onClick={() => setOpenList((v) => !v)}
                className={cn(
                  "flex w-full items-center justify-between gap-2 rounded-lg border border-vb-border bg-vb-surface-2 px-2.5 py-2 text-left text-[12.5px] text-vb-silver",
                  "transition-colors duration-150 hover:border-vb-border-strong active:scale-[0.99] disabled:opacity-40",
                  openList && "border-vb-emerald/50",
                )}
              >
                <span className="truncate font-medium">{st.strategy}</span>
                <ChevronDown
                  className={cn("h-3.5 w-3.5 shrink-0 opacity-60 transition-transform duration-200", openList && "rotate-180")}
                />
              </button>
              <AnimatePresence>
                {openList && (
                  <motion.div
                    role="listbox"
                    initial={{ opacity: 0, y: -4 }}
                    animate={{ opacity: 1, y: 0 }}
                    exit={{ opacity: 0, y: -2 }}
                    transition={{ duration: 0.14, ease: [0.22, 1, 0.36, 1] }}
                    className="z-dropdown absolute inset-x-0 top-full mt-1 max-h-56 overflow-y-auto rounded-lg border border-vb-border bg-vb-surface p-1 shadow-[0_12px_32px_rgba(0,0,0,0.55)]"
                  >
                    {st.strategies.map((name) => {
                      const selected = name === st.strategy;
                      return (
                        <button
                          key={name}
                          type="button"
                          role="option"
                          aria-selected={selected}
                          onClick={() => void choose(name)}
                          className={cn(
                            "flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-[12px] transition-colors",
                            selected ? "bg-vb-surface-2/70 text-vb-fg" : "text-vb-silver hover:bg-vb-surface-2/70",
                          )}
                        >
                          <Check
                            className={cn("h-3.5 w-3.5 shrink-0 text-vb-emerald", !selected && "opacity-0")}
                            strokeWidth={2.4}
                          />
                          <span className="truncate">{name}</span>
                        </button>
                      );
                    })}
                  </motion.div>
                )}
              </AnimatePresence>
            </div>

            <div className="mt-3 flex flex-wrap items-center gap-2">
              <Button
                variant={st.running ? "secondary" : "primary"}
                size="sm"
                disabled={lock || !ready}
                onClick={() => void toggle()}
              >
                {busy && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                {st.running ? "Выключить" : "Включить"}
              </Button>
              <Button variant="secondary" size="sm" disabled={lock || !ready} onClick={() => void pickBest()}>
                {testing ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Sparkles className="h-3.5 w-3.5" />}
                Подобрать стратегию
              </Button>
              <Button variant="ghost" size="sm" disabled={lock} onClick={openSite}>
                <ExternalLink className="h-3.5 w-3.5" />
                GitHub
              </Button>
            </div>

            <p className="mt-2.5 text-[11px] leading-snug text-vb-silver-faint">{progress ?? hint}</p>
          </>
        )}

        {error && <p className="mt-2.5 text-[11.5px] leading-snug text-vb-warn">{error}</p>}
      </div>
    </motion.section>
  );
}
