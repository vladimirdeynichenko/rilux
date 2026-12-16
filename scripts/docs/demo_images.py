# Процедурные демо-изображения для скриншотов Rilux — без чужих фотографий.
# Запуск: python scripts/docs/demo_images.py <папка>   (нужны numpy и Pillow)
import sys, os, math
import numpy as np
from PIL import Image, TiffImagePlugin

OUT = sys.argv[1]
os.makedirs(OUT, exist_ok=True)
rng = np.random.default_rng(7)
W, H = 2400, 1600


def fbm1d(n, octaves=7, seed=0, rough=0.55):
    r = np.random.default_rng(seed)
    x = np.linspace(0, 1, n)
    y = np.zeros(n)
    amp, freq = 1.0, 2.0
    for _ in range(octaves):
        ph = r.uniform(0, 2 * np.pi, 3)
        y += amp * (np.sin(2 * np.pi * freq * x + ph[0]) * 0.6 + np.sin(2 * np.pi * freq * 1.7 * x + ph[1]) * 0.4)
        amp *= rough
        freq *= 2.1
    return y / np.abs(y).max()


def value_noise2d(h, w, cells, seed):
    r = np.random.default_rng(seed)
    g = r.random((cells + 2, cells + 2))
    ys = np.linspace(0, cells, h)
    xs = np.linspace(0, cells, w)
    y0 = ys.astype(int); x0 = xs.astype(int)
    fy = ys - y0; fx = xs - x0
    fy = fy * fy * (3 - 2 * fy); fx = fx * fx * (3 - 2 * fx)
    a = g[y0][:, x0]; b = g[y0][:, x0 + 1]; c = g[y0 + 1][:, x0]; d = g[y0 + 1][:, x0 + 1]
    top = a + (b - a) * fx[None, :]
    bot = c + (d - c) * fx[None, :]
    return top + (bot - top) * fy[:, None]


def lerp(a, b, t):
    return a + (b - a) * t


def grad(stops, t):
    t = np.clip(t, 0, 1)
    out = np.zeros(t.shape + (3,))
    for (p0, c0), (p1, c1) in zip(stops, stops[1:]):
        m = (t >= p0) & (t <= p1)
        k = ((t - p0) / max(p1 - p0, 1e-6))[..., None]
        out[m] = (np.array(c0) + (np.array(c1) - np.array(c0)) * k)[m]
    return out


def grain(img, s=4.0, seed=1):
    r = np.random.default_rng(seed)
    return np.clip(img + r.normal(0, s, img.shape), 0, 255)


def exif(date, gps=None, lens="Procedural 35 mm", exp=(1, 250), f=8.0, iso=100, focal=35):
    e = Image.Exif()
    e[0x010F] = "Rilux"
    e[0x0110] = "Demo render"
    e[0x0131] = "Rilux demo generator"
    e[0x0132] = date
    ex = e.get_ifd(0x8769)
    ex[0x9003] = date
    ex[0x829A] = TiffImagePlugin.IFDRational(*exp)
    ex[0x829D] = TiffImagePlugin.IFDRational(int(f * 10), 10)
    ex[0x8827] = iso
    ex[0x920A] = TiffImagePlugin.IFDRational(focal, 1)
    ex[0xA434] = lens
    if gps:
        lat, lon = gps
        def dms(v):
            v = abs(v); d = int(v); m = int((v - d) * 60); s = (v - d - m / 60) * 3600
            return (TiffImagePlugin.IFDRational(d, 1), TiffImagePlugin.IFDRational(m, 1), TiffImagePlugin.IFDRational(int(s * 100), 100))
        g = e.get_ifd(0x8825)
        g[1] = "N" if lat >= 0 else "S"; g[2] = dms(lat)
        g[3] = "E" if lon >= 0 else "W"; g[4] = dms(lon)
    return e


def save_jpg(arr, name, ex):
    Image.fromarray(arr.astype(np.uint8)).save(os.path.join(OUT, name), quality=93, exif=ex)


yy, xx = np.mgrid[0:H, 0:W]
ty = yy / H
tx = xx / W

# 1. Горный закат
sky = grad([(0, (28, 34, 82)), (0.35, (98, 72, 140)), (0.55, (236, 128, 110)), (0.68, (255, 196, 128)), (1, (255, 220, 160))], ty / 0.7)
sun = np.array([0.63 * W, 0.56 * H])
d = np.hypot(xx - sun[0], yy - sun[1])
glow = np.exp(-(d / 420) ** 2)[..., None] * np.array([90, 60, 20]) + np.exp(-(d / 90) ** 2)[..., None] * 200
img = np.clip(sky + glow, 0, 255)
img[d < 62] = (255, 238, 205)
layers = [
    (0.50, 0.10, (152, 106, 150), 11, 0.6),
    (0.58, 0.12, (112, 76, 124), 12, 0.6),
    (0.67, 0.13, (76, 52, 96), 13, 0.55),
    (0.77, 0.14, (46, 34, 66), 14, 0.55),
    (0.88, 0.12, (24, 20, 40), 15, 0.5),
]
for base, amp, col, seed, rough in layers:
    ridge = (base - amp * (fbm1d(W, seed=seed, rough=rough) * 0.5 + 0.5)) * H
    m = yy > ridge[None, :]
    shade = np.clip((yy - ridge[None, :]) / (H * 0.25), 0, 1)[..., None]
    layer = np.array(col) * (1 - 0.25 * shade) + np.array([40, 20, 10]) * (1 - shade) * 0.3
    haze = np.exp(-((ridge[None, :] - yy) ** 2) / 300.0)[..., None] * 25
    img = np.where(m[..., None], layer + 0 * haze, img)
save_jpg(grain(img, 3.5), "Горный закат.jpg", exif("2026:08:14 20:41:07", gps=(43.3499, 42.4453), exp=(1, 320), f=11.0))

# 2. Северное сияние
sky = grad([(0, (4, 8, 22)), (0.6, (10, 22, 48)), (1, (18, 40, 62))], ty)
img = sky.copy()
stars = rng.random((H, W))
sm = stars > 0.9993
img[sm] = 255 * rng.uniform(0.5, 1, (sm.sum(), 1))
for k, (cy, amp, col, seed) in enumerate([(0.34, 0.08, (60, 255, 160), 21), (0.26, 0.06, (120, 255, 200), 22), (0.4, 0.05, (160, 90, 255), 23)]):
    center = (cy + amp * fbm1d(W, seed=seed, octaves=4)) * H
    streak = value_noise2d(1, W, 180, seed + 50)[0] * 0.7 + 0.3
    dy = yy - center[None, :]
    band = np.where(dy < 0, np.exp(-(dy / (H * 0.16)) ** 2), np.exp(-(dy / (H * 0.025)) ** 2))
    a = band * streak[None, :] * (0.9 if k == 0 else 0.55)
    img = img + a[..., None] * np.array(col) * 0.85
hor = 0.82 * H + 0.03 * H * fbm1d(W, seed=31, octaves=3)
trees = np.zeros(W)
for x0 in rng.integers(0, W, 260):
    hgt = rng.uniform(0.04, 0.12) * H
    wdt = hgt * 0.35
    xs = np.arange(max(0, int(x0 - wdt)), min(W, int(x0 + wdt)))
    trees[xs] = np.maximum(trees[xs], hgt * (1 - np.abs(xs - x0) / wdt))
ground = yy > (hor - trees)[None, :]
img[ground] = (3, 6, 12)
save_jpg(grain(np.clip(img, 0, 255), 3), "Северное сияние.jpg", exif("2026:02:03 23:12:44", gps=(68.9585, 33.0827), exp=(8, 1), f=2.8, iso=1600, focal=24, lens="Procedural 24 mm"))

# 3. Дюны
sky = grad([(0, (120, 170, 220)), (1, (250, 224, 190))], ty / 0.45)
img = sky.copy()
for k, (base, amp, col, seed) in enumerate([(0.48, 0.07, (236, 176, 120), 41), (0.6, 0.09, (222, 150, 96), 42), (0.74, 0.1, (206, 126, 76), 43), (0.9, 0.08, (180, 100, 60), 44)]):
    ridge = (base - amp * (np.sin(tx[0] * np.pi * (2 + k) + seed) * 0.6 + fbm1d(W, seed=seed, octaves=3, rough=0.4) * 0.4)) * H
    m = yy > ridge[None, :]
    slope = np.gradient(ridge)
    light = np.clip(0.75 - slope * 0.08, 0.45, 1.1)[None, :, None]
    depth = np.clip((yy - ridge[None, :]) / (H * 0.2), 0, 1)[..., None]
    layer = np.array(col) * light * (1 - 0.18 * depth)
    img = np.where(m[..., None], layer, img)
save_jpg(grain(np.clip(img, 0, 255), 3), "Дюны.jpg", exif("2026:05:21 07:58:13", gps=(24.1302, 55.8023), exp=(1, 500), f=8.0, iso=100, focal=50, lens="Procedural 50 mm"))

# 4. Абстракция (мягкие пятна)
img = np.zeros((H, W, 3))
wsum = np.zeros((H, W, 1))
for c, (px, py, s) in zip([(255, 94, 120), (255, 180, 60), (80, 120, 255), (150, 80, 220), (40, 210, 200), (255, 120, 200)],
                          [(0.2, 0.3, 0.35), (0.75, 0.2, 0.3), (0.5, 0.75, 0.4), (0.15, 0.85, 0.3), (0.85, 0.7, 0.3), (0.5, 0.35, 0.25)]):
    wgt = np.exp(-(((tx - px) / s) ** 2 + ((ty - py) / s) ** 2))[..., None]
    img += wgt * np.array(c); wsum += wgt
img = img / (wsum + 1e-6)
save_jpg(grain(img, 2.5), "Абстракция.jpg", exif("2026:11:02 14:05:51"))

# 5. Фрактал (Мандельброт)
fw, fh = 2000, 1334
cx, cy, sc = -0.7436, 0.1318, 0.0062
x = np.linspace(cx - sc, cx + sc, fw)
y = np.linspace(cy - sc * fh / fw, cy + sc * fh / fw, fh)
C = x[None, :] + 1j * y[:, None]
Z = np.zeros_like(C)
it = np.zeros(C.shape)
alive = np.ones(C.shape, bool)
for i in range(400):
    Z[alive] = Z[alive] ** 2 + C[alive]
    esc = alive & (np.abs(Z) > 4)
    it[esc] = i + 1 - np.log2(np.log(np.abs(Z[esc])))
    alive &= ~esc
t = np.sqrt(it / it.max())
col = grad([(0, (5, 7, 30)), (0.25, (30, 60, 160)), (0.5, (240, 240, 255)), (0.7, (255, 170, 40)), (1, (120, 20, 10))], (t * 1.8) % 1)
col[alive] = (0, 0, 0)
Image.fromarray(col.astype(np.uint8)).save(os.path.join(OUT, "Фрактал.png"), optimize=True)

# 6. Прозрачный PNG (полупрозрачные круги)
s = 1200
yy2, xx2 = np.mgrid[0:s, 0:s]
rgba = np.zeros((s, s, 4))
for (px, py, c) in [(0.38, 0.4, (255, 80, 110)), (0.62, 0.4, (70, 160, 255)), (0.5, 0.62, (255, 200, 60))]:
    d = np.hypot(xx2 - px * s, yy2 - py * s)
    a = np.clip((0.26 * s - d) / 2.0, 0, 1) * 0.72
    src = np.dstack([np.full((s, s), v) for v in c] + [a * 255])
    sa = a[..., None]
    da = rgba[..., 3:4] / 255
    oa = sa + da * (1 - sa)
    rgba[..., :3] = np.where(oa > 0, (src[..., :3] * sa + rgba[..., :3] * da * (1 - sa)) / np.maximum(oa, 1e-6), 0)
    rgba[..., 3:4] = oa * 255
Image.fromarray(rgba.astype(np.uint8), "RGBA").save(os.path.join(OUT, "Прозрачность.png"), optimize=True)

# 7. Пиксель-арт 48×32
P = {".": (120, 190, 255), "s": (255, 230, 120), "m": (90, 110, 150), "w": (245, 245, 255), "g": (80, 170, 90), "G": (50, 130, 70),
     "h": (200, 90, 70), "r": (150, 60, 50), "d": (90, 60, 40), "y": (255, 220, 90), "t": (40, 100, 55), "b": (110, 80, 50)}
art = np.zeros((32, 48, 3), np.uint8)
art[:] = P["."]
for yv in range(32):
    for xv in range(48):
        if (xv - 38) ** 2 + (yv - 6) ** 2 <= 9:
            art[yv, xv] = P["s"]
        mh = 14 + abs((xv % 24) - 12) * 0.7
        if yv > mh:
            art[yv, xv] = P["m"]
        if yv > mh and yv < mh + 2 and (xv % 24) in range(9, 16):
            art[yv, xv] = P["w"]
        if yv >= 22:
            art[yv, xv] = P["g"] if (xv + yv) % 5 else P["G"]
for yv in range(17, 26):
    for xv in range(10, 20):
        art[yv, xv] = P["h"]
for k in range(6):
    art[16 - k, 9 + k:21 - k] = P["r"]
art[21:26, 13:16] = P["d"]
art[19:21, 17:19] = P["y"]
for tx0 in (30, 36, 42):
    art[24:27, tx0] = P["b"]
    for k in range(4):
        art[23 - k, tx0 - (3 - k):tx0 + (4 - k)] = P["t"]
Image.fromarray(art).save(os.path.join(OUT, "Пиксель-арт.png"))
print("ok", sorted(os.listdir(OUT)))
