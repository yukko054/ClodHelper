import { useEffect, useRef, useState } from "react";
import { motion } from "framer-motion";
import { Check, Copy, Server } from "lucide-react";
import { Button } from "./Button";
import { fadeInUp } from "../lib/motion";

/** Куда положен скрипт установки прокси на сервер (ветка main форка). */
export const HOST_INSTALL_URL = "https://raw.githubusercontent.com/yukko054/ClodHelper/main/server/install.sh";
export const HOST_INSTALL_CMD = `curl -fsSL ${HOST_INSTALL_URL} | sudo bash`;

/*
  Свой прокси на сервере: одна команда ставит 3proxy (HTTP + SOCKS5 с
  логином и паролем), открывает порты и сама проверяет прокси. В конце
  скрипт печатает строку «Relab VPN string (HTTP): IP:порт:логин:пароль» -
  её хватает, чтобы добавить прокси в приложение.
*/
export function OwnProxyCard() {
  const [copied, setCopied] = useState(false);
  const timer = useRef<number | null>(null);

  useEffect(
    () => () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    },
    [],
  );

  const copy = () => {
    void navigator.clipboard.writeText(HOST_INSTALL_CMD).then(() => {
      setCopied(true);
      if (timer.current !== null) window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setCopied(false), 1600);
    });
  };

  return (
    <motion.section variants={fadeInUp} className="surface-card mt-3 overflow-hidden">
      <div className="p-3.5">
        <div className="flex items-center gap-3">
          <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-vb-border bg-vb-surface-2 text-vb-silver">
            <Server className="h-[18px] w-[18px]" strokeWidth={1.8} />
          </span>
          <div className="min-w-0 flex-1">
            <div className="text-[14px] font-semibold leading-tight text-vb-fg">Свой прокси на сервере</div>
            <div className="mt-0.5 text-[12px] leading-snug text-vb-silver-faint">
              Одна команда на Ubuntu 22.04/24.04 или Debian 12 — и 3proxy готов
            </div>
          </div>
        </div>

        <p className="mt-3 text-[12.5px] leading-relaxed text-vb-silver">
          Выполните команду на сервере: скрипт поставит 3proxy (HTTP и SOCKS5 с логином и паролем), откроет порты в
          брандмауэре, настроит сеть и сам проверит прокси.
        </p>

        <div className="mt-2.5 flex items-center gap-2 rounded-lg border border-vb-border bg-vb-surface-2/50 py-2 pl-3 pr-2">
          <code className="min-w-0 flex-1 break-all font-mono text-[11px] leading-snug text-vb-silver">
            {HOST_INSTALL_CMD}
          </code>
          <Button variant="secondary" size="sm" className="shrink-0" onClick={copy}>
            {copied ? <Check className="h-3.5 w-3.5 text-vb-emerald" /> : <Copy className="h-3.5 w-3.5" />}
            {copied ? "Скопировано" : "Скопировать"}
          </Button>
        </div>

        <p className="mt-2.5 text-[11px] leading-snug text-vb-silver-faint">
          В конце скрипт напечатает строку «Relab VPN string (HTTP): IP:порт:логин:пароль» и вариант SOCKS5. Вставьте
          её в «Прокси» → «Добавить» — Relab VPN проверит прокси и добавит в пул. Повторный запуск безопасен и покажет
          те же данные.
        </p>
      </div>
    </motion.section>
  );
}
