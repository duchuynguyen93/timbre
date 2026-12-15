"""Vẽ icon Timbre: 5 cột sóng âm màu san hô trên nền graphite bo góc.
Chạy: python3 scripts/make_icon.py (cần Pillow). Ra crates/app/assets/icon/timbre.ico + timbre-512.png."""
import os
from PIL import Image, ImageDraw

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates", "app", "assets", "icon")
os.makedirs(OUT, exist_ok=True)
S = 1024
BG, BG2, CORAL = (22, 24, 29, 255), (14, 15, 18, 255), (255, 107, 74, 255)

img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle([0, 0, S - 1, S - 1], radius=230, fill=BG2)
d.rounded_rectangle([34, 34, S - 35, S - 35], radius=200, fill=BG, outline=(38, 42, 49, 255), width=6)
heights = [260, 520, 680, 440, 200]
w, gap = 96, 52
total = len(heights) * w + (len(heights) - 1) * gap
x = (S - total) // 2
for h in heights:
    d.rounded_rectangle([x, S // 2 - h // 2, x + w, S // 2 + h // 2], radius=w // 2, fill=CORAL)
    x += w + gap
img.resize((512, 512), Image.LANCZOS).save(os.path.join(OUT, "timbre-512.png"))
img.save(os.path.join(OUT, "timbre.ico"), format="ICO",
         sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("ok")
