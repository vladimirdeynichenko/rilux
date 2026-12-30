# Оформляет сырые кадры для README и рисует баннеры.
#   python scripts/docs/frame.py <папка с сырыми PNG> <docs/screenshots> <значок.png>
# Кадры: скруглённые углы, тонкая рамка, мягкая тень, WebP.
# Баннеры: docs/banner-ru.png и docs/banner-en.png (1280×640 — подходит и для превью
# репозитория в соцсетях: Settings → Social preview).
import os
import sys

from PIL import Image, ImageDraw, ImageFilter, ImageFont

RAW, OUT, ICON = sys.argv[1], sys.argv[2], sys.argv[3]
LANG = sys.argv[4]
DOCS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "docs")
os.makedirs(OUT, exist_ok=True)

WIDTH = 1600   # ширина кадра в README (исходник — 2400 px при масштабе 150%)
RADIUS = 14
PAD = 36


def rounded_mask(size, r):
    m = Image.new("L", size, 0)
    ImageDraw.Draw(m).rounded_rectangle((0, 0, size[0] - 1, size[1] - 1), r, fill=255)
    return m


def framed(img, width=WIDTH, radius=RADIUS, pad=PAD, shadow=0.45):
    img = img.convert("RGB")
    h = round(img.height * width / img.width)
    img = img.resize((width, h), Image.LANCZOS)
    canvas = Image.new("RGBA", (width + 2 * pad, h + 2 * pad), (0, 0, 0, 0))
    sh = Image.new("RGBA", canvas.size, (0, 0, 0, 0))
    ImageDraw.Draw(sh).rounded_rectangle((pad, pad + 10, pad + width, pad + h + 10), radius, fill=(0, 0, 0, int(255 * shadow)))
    canvas = Image.alpha_composite(canvas, sh.filter(ImageFilter.GaussianBlur(18)))
    win = img.convert("RGBA")
    win.putalpha(rounded_mask(win.size, radius))
    canvas.alpha_composite(win, (pad, pad))
    ImageDraw.Draw(canvas).rounded_rectangle((pad, pad, pad + width - 1, pad + h - 1), radius, outline=(128, 128, 140, 90), width=2)
    return canvas


names = sorted(f for f in os.listdir(RAW) if f.endswith(".png"))
for f in names:
    out = os.path.join(OUT, f[:-4] + ".webp")
    framed(Image.open(os.path.join(RAW, f))).save(out, "WEBP", quality=88, method=6)
    print("  " + os.path.basename(out), os.path.getsize(out) // 1024, "КБ")


# ── баннеры ──
def font(names, size):
    for n in names:
        for d in (os.path.join(os.environ.get("WINDIR", "C:/Windows"), "Fonts"), "/System/Library/Fonts", "/usr/share/fonts/truetype/dejavu"):
            p = os.path.join(d, n)
            if os.path.exists(p):
                return ImageFont.truetype(p, size)
    return ImageFont.load_default(size)


def banner(lang):
    W, H = 1280, 640
    bg = Image.new("RGB", (W, H))
    px = bg.load()
    for y in range(H):
        for x in range(0, W):
            t = x / W * 0.6 + y / H * 0.4
            px[x, y] = (int(18 + 30 * t), int(16 + 10 * t), int(38 + 52 * t))
    bg = bg.convert("RGBA")
    glow = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse((760, -120, 1480, 560), fill=(255, 130, 110, 70))
    gd.ellipse((-200, 360, 500, 900), fill=(90, 120, 255, 60))
    bg = Image.alpha_composite(bg, glow.filter(ImageFilter.GaussianBlur(120)))

    shot = framed(Image.open(os.path.join(RAW, "main.png")), width=820, radius=16, pad=40, shadow=0.6)
    bg.alpha_composite(shot, (W - 820 - 40 + 150, 150))

    icon = Image.open(ICON).convert("RGBA").resize((112, 112), Image.LANCZOS)
    bg.alpha_composite(icon, (72, 150))
    d = ImageDraw.Draw(bg)
    title = font(["segoeuib.ttf", "SFNS.ttf", "DejaVuSans-Bold.ttf"], 104)
    body = font(["segoeui.ttf", "SFNS.ttf", "DejaVuSans.ttf"], 34)
    small = font(["segoeuisl.ttf", "segoeui.ttf", "SFNS.ttf", "DejaVuSans.ttf"], 26)
    d.text((70, 272), "Rilux", font=title, fill=(255, 255, 255))
    lines = {
        "ru": ["Быстрый и лёгкий", "просмотрщик изображений"],
        "en": ["Fast, lightweight", "image viewer"],
    }[lang]
    for i, line in enumerate(lines):
        d.text((74, 410 + i * 44), line, font=body, fill=(226, 224, 240))
    plat = "Windows  ·  macOS  ·  Linux"
    d.text((76, 530), plat, font=small, fill=(170, 166, 196))
    path = os.path.join(DOCS, f"banner-{lang}.png")
    bg.convert("RGB").save(path, optimize=True)
    print("  " + os.path.basename(path), os.path.getsize(path) // 1024, "КБ")


banner(LANG)
