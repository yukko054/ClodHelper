#!/usr/bin/env python3
"""Иконки строки меню macOS и трея Windows для Relab VPN (без зависимостей).

  tray-mac-template.png      — норма: чёрный + альфа, isTemplate (macOS сама
                               красит под светлую/тёмную строку меню);
  tray-mac-{ok,warn,down}-{light,dark}.png — состояние: «R» в цвет текста
                               строки меню + цветная точка статуса.
  tray-{ok,warn,down}.png    — Windows: белая «R» и цветная точка (светлые
                               варианты делает scripts/gen-tray-icons-win.mjs).

Запуск: python3 scripts/gen-tray-icons-mac.py (пишет в src-tauri/icons).
"""
import math
import os
import struct
import zlib

SIZE = 64          # как у Windows-иконок трея; tray-icon масштабирует под 18pt
SS = 4             # суперсэмплинг для сглаживания
DOT = (53.0, 12.0)
DOT_R_NODE = 5.5   # маленький «узел» логотипа в норме
DOT_R_ALERT = 9.5  # точка статуса при тревоге
CUTOUT = 2.5       # прозрачный зазор вокруг точки

# «R» из иконки приложения: отрезки в координатах 64×64 (y сверху вниз).
R_SEGMENTS = [
    ((22.0, 15.6), (22.0, 48.4)),
    ((22.0, 15.6), (33.0, 15.6)),
    ((33.0, 15.6), (39.5, 17.2)),
    ((39.5, 17.2), (43.2, 21.5)),
    ((43.2, 21.5), (45.2, 26.4)),
    ((45.2, 26.4), (43.2, 31.5)),
    ((43.2, 31.5), (39.5, 35.4)),
    ((39.5, 35.4), (33.0, 37.1)),
    ((33.0, 37.1), (22.0, 37.1)),
    ((33.75, 37.1), (44.75, 48.4)),
]
R_HALF = 2.9

OUT = os.path.join(os.path.dirname(__file__), "..", "src-tauri", "icons")


def coverage(fn):
    """Доля субпикселей пикселя (x, y), где fn истинна."""
    grid = [[0.0] * SIZE for _ in range(SIZE)]
    step = 1.0 / SS
    for y in range(SIZE):
        for x in range(SIZE):
            hits = 0
            for sy in range(SS):
                for sx in range(SS):
                    if fn(x + (sx + 0.5) * step, y + (sy + 0.5) * step):
                        hits += 1
            grid[y][x] = hits / (SS * SS)
    return grid


def dist_segment(px, py, a, b):
    ax, ay = a
    bx, by = b
    dx, dy = bx - ax, by - ay
    l2 = dx * dx + dy * dy
    t = 0.0 if l2 == 0 else max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / l2))
    qx, qy = ax + t * dx, ay + t * dy
    return math.hypot(px - qx, py - qy)


def in_r(px, py, dot_r):
    if math.hypot(px - DOT[0], py - DOT[1]) <= dot_r + CUTOUT:
        return False
    return any(dist_segment(px, py, a, b) <= R_HALF for a, b in R_SEGMENTS)


def in_dot(px, py, dot_r):
    return math.hypot(px - DOT[0], py - DOT[1]) <= dot_r


def write_png(path, pixels):
    raw = b"".join(b"\x00" + bytes(c for px in row for c in px) for row in pixels)

    def chunk(tag, data):
        c = struct.pack(">I", len(data)) + tag + data
        return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, 9))
    png += chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)


def compose(layers):
    """layers: [(coverage, (r, g, b, a))] снизу вверх → RGBA-пиксели."""
    out = []
    for y in range(SIZE):
        row = []
        for x in range(SIZE):
            r = g = b = a = 0.0
            for cov, (cr, cg, cb, ca) in layers:
                sa = cov[y][x] * ca
                if sa <= 0:
                    continue
                na = sa + a * (1 - sa)
                r = (cr * sa + r * a * (1 - sa)) / na
                g = (cg * sa + g * a * (1 - sa)) / na
                b = (cb * sa + b * a * (1 - sa)) / na
                a = na
            row.append((round(r), round(g), round(b), round(a * 255)))
        out.append(row)
    return out


def main():
    os.makedirs(OUT, exist_ok=True)
    black = (0, 0, 0, 1.0)
    white = (255, 255, 255, 1.0)
    r_node = coverage(lambda x, y: in_r(x, y, DOT_R_NODE))
    node = coverage(lambda x, y: in_dot(x, y, DOT_R_NODE))
    write_png(os.path.join(OUT, "tray-mac-template.png"), compose([(r_node, black), (node, black)]))

    r_alert = coverage(lambda x, y: in_r(x, y, DOT_R_ALERT))
    dot = coverage(lambda x, y: in_dot(x, y, DOT_R_ALERT))
    ink = {"light": (0, 0, 0, 0.85), "dark": (255, 255, 255, 0.92)}
    colors = {
        "ok": (52, 199, 89, 1.0),      # зелёный — мост работает
        "warn": (233, 162, 59, 1.0),   # жёлтый — прокси шалит / высокий пинг
        "down": (229, 72, 77, 1.0),    # красный — мост не работает
    }
    for state, color in colors.items():
        for bar, c_color in ink.items():
            path = os.path.join(OUT, f"tray-mac-{state}-{bar}.png")
            write_png(path, compose([(r_alert, c_color), (dot, color)]))
        # Windows: белая «R» и цветная точка (светлые делает gen-tray-icons-win.mjs).
        write_png(os.path.join(OUT, f"tray-{state}.png"), compose([(r_alert, white), (dot, color)]))
    print("ok:", OUT)


if __name__ == "__main__":
    main()
