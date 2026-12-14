# -*- coding: utf-8 -*-
"""Gera build/icon.ico e build/icon.png a partir do logo do Orquestra.

A geometria espelha src/components/atoms/Logo.tsx (viewBox 32x32); mantenha os dois em sincronia.
Uso (dentro de desktop/): python scripts/generate-icon.py
"""
import os

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
OUT_DIR = os.path.join(HERE, "..", "build")

DISC = "#212121"        # preenchimento do círculo (tema Grafite): mantém o símbolo legível em fundos claros
ACCENT = "#2F81F7"         # BRAND_ACCENT de src/theme/themes.ts: manter em sincronia
INK = "#ECECEC"

CANVAS = 1024           # desenho em alta resolução e redução com antialiasing
LOGO_SCALE = 0.98       # o anel ocupa quase todo o ícone; fora dele é transparente
ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def draw_icon(size: int) -> Image.Image:
    image = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    unit = size * LOGO_SCALE / 32           # 1 unidade do viewBox do SVG
    offset = (size - 32 * unit) / 2

    def point(x: float, y: float) -> tuple[float, float]:
        return offset + x * unit, offset + y * unit

    def circle(cx: float, cy: float, r: float, **kwargs) -> None:
        x, y = point(cx, cy)
        draw.ellipse([x - r * unit, y - r * unit, x + r * unit, y + r * unit], **kwargs)

    stroke = round(2 * unit)
    circle(16, 16, 15, fill=DISC, outline=ACCENT, width=stroke)
    for nx, ny in [(9, 10), (23, 10), (16, 25)]:
        draw.line([point(16, 16), point(nx, ny)], fill=INK, width=stroke)
        circle(nx, ny, 2.4, fill=INK)
    circle(16, 16, 3.4, fill=ACCENT)
    return image


def main() -> None:
    os.makedirs(OUT_DIR, exist_ok=True)
    master = draw_icon(CANVAS)
    master.resize((512, 512), Image.LANCZOS).save(os.path.join(OUT_DIR, "icon.png"))
    # BMP em vez de PNG dentro do .ico: o Explorer ignora PNG em tamanhos pequenos em alguns contextos.
    master.save(os.path.join(OUT_DIR, "icon.ico"), sizes=[(s, s) for s in ICO_SIZES], bitmap_format="bmp")
    print("Ícones gerados em", os.path.normpath(OUT_DIR))


if __name__ == "__main__":
    main()
