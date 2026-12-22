import { useStatus } from "../lib/status";
import { cn } from "../lib/cn";
import { useReducedMotion } from "framer-motion";
import { useUiActive } from "../lib/uiLive";
import { WarnPulse } from "./StatusOrb";
import { useWinter } from "../lib/season";
import { useSwitchedOffIdle } from "../lib/restore";

interface Props {
  size?: number;
  /** Живая статус-точка в углу (как у иконки в трее). */
  withStatus?: boolean;
  className?: string;
}

/*
  Фирменный знак - R-монограмма из иконки приложения Relab VPN (изумрудная
  буква на тёмной плитке), в SVG чтобы был чёткий на любом размере.
  Со статус-бейджем в углу: зелёный/жёлтый/красный - то же состояние, что
  у иконки в трее. Используется в titlebar и сайдбаре.
*/
export function BrandMark({ size = 32, withStatus = true, className }: Props) {
  const { orb, orbPulse, pause, status } = useStatus();
  // Намеренная пауза или отключённая программа - бейдж приглушённый, не красный.
  const off = useSwitchedOffIdle(status);
  const st = pause.paused || off ? "paused" : orb;
  const reduce = useReducedMotion();
  const active = useUiActive();
  const winter = useWinter();
  const dotColor =
    st === "ok"
      ? "bg-vb-emerald"
      : st === "warn"
        ? "bg-vb-warn"
        : st === "down"
          ? "bg-vb-loss"
          : "bg-vb-silver-faint";

  return (
    <span
      className={cn("relative inline-flex shrink-0", className)}
      style={{ width: size, height: size }}
      aria-hidden
    >
      <svg viewBox="0 0 32 32" width={size} height={size}>
        <rect width="32" height="32" rx="7.5" fill="oklch(21% 0.012 160)" />
        <rect
          x="0.5"
          y="0.5"
          width="31"
          height="31"
          rx="7"
          fill="none"
          stroke="oklch(100% 0 0 / 0.06)"
        />
        {/* Монограмма R: та же форма, что в иконке приложения Relab VPN. */}
        <path
          d="M 11 24.2 V 7.8 H 16.5 C 20.6 7.8 22.6 10 22.6 13.4 C 22.6 16.8 20.6 18.9 16.5 18.9 H 11 M 16.9 18.9 L 22.4 24.2"
          fill="none"
          stroke="var(--color-vb-emerald)"
          strokeWidth="2.7"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
        {/* Зимой - ледяной блик по кромке плитки, ярче у верхнего края. */}
        {winter && (
          <g data-testid="brand-frost">
            <defs>
              <linearGradient id="brand-rim" x1="0" y1="0" x2="0.35" y2="1">
                <stop offset="0" stopColor="oklch(96% 0.03 225)" stopOpacity="0.75" />
                <stop offset="0.45" stopColor="oklch(96% 0.03 225)" stopOpacity="0.12" />
                <stop offset="1" stopColor="oklch(96% 0.03 225)" stopOpacity="0" />
              </linearGradient>
            </defs>
            <rect x="0.5" y="0.5" width="31" height="31" rx="7" fill="none" stroke="url(#brand-rim)" />
          </g>
        )}
      </svg>
      {withStatus && (
        <span
          className={cn("absolute overflow-hidden rounded-full border-2 border-vb-bg", dotColor)}
          style={{
            width: Math.max(8, size * 0.34),
            height: Math.max(8, size * 0.34),
            right: -size * 0.07,
            bottom: -size * 0.07,
          }}
        >
          <WarnPulse on={st === "ok" && !!orbPulse} period={orbPulse ?? 10} reduce={!!reduce || !active} />
        </span>
      )}
    </span>
  );
}
