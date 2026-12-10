"""Three launcher icon options in Dirt Town's colours (our own DT lettering, not the game's logo)."""
import math, random, sys
from PIL import Image, ImageDraw, ImageFont, ImageFilter

OUT = sys.argv[1]
S = 1024
YEL = (245, 194, 27, 255)
CREAM = (244, 231, 204, 255)
BROWN = (42, 26, 16, 255)
SKY_T, SKY_B = (86, 160, 230), (170, 214, 248)
DIRT, DIRT_D = (170, 82, 44, 255), (120, 52, 28, 255)
FONT = r"C:\Windows\Fonts\ariblk.ttf"


def banner(d, cx, cy, w, h, tilt, seed):
    """A yellow strip with torn short ends, tilted by `tilt` degrees."""
    rnd = random.Random(seed)
    pts = []
    # top edge left to right, right torn edge, bottom edge right to left, left torn edge
    for i in range(9):
        pts.append((-w / 2 + w * i / 8, -h / 2 + rnd.uniform(-h * 0.04, h * 0.04)))
    for i in range(1, 6):
        pts.append((w / 2 + rnd.uniform(-w * 0.03, w * 0.02), -h / 2 + h * i / 6))
    for i in range(9):
        pts.append((w / 2 - w * i / 8, h / 2 + rnd.uniform(-h * 0.04, h * 0.04)))
    for i in range(1, 6):
        pts.append((-w / 2 + rnd.uniform(-w * 0.02, w * 0.03), h / 2 - h * i / 6))
    a = math.radians(tilt)
    rot = [(cx + x * math.cos(a) - y * math.sin(a), cy + x * math.sin(a) + y * math.cos(a)) for x, y in pts]
    d.polygon(rot, fill=YEL)


def letters(img, text, cx, cy, size, tilt):
    """Thick cream letters, slanted, with a dark brown outline and a stepped drop shadow."""
    f = ImageFont.truetype(FONT, size)
    layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    l, t, r, b = d.textbbox((0, 0), text, font=f)
    x, y = S / 2 - (r - l) / 2 - l, S / 2 - (b - t) / 2 - t
    depth = max(2, size // 14)
    for k in range(depth, 0, -1):
        d.text((x + k, y + k), text, font=f, fill=BROWN, stroke_width=size // 22, stroke_fill=BROWN)
    d.text((x, y), text, font=f, fill=CREAM, stroke_width=size // 22, stroke_fill=BROWN)
    # slant (italic feel), then turn with the banner and move into place
    sh = 0.22
    layer = layer.transform((S, S), Image.AFFINE, (1, sh, -sh * S / 2, 0, 1, 0), resample=Image.BICUBIC)
    layer = layer.rotate(-tilt, resample=Image.BICUBIC, center=(S / 2, S / 2))
    img.alpha_composite(layer, (int(cx - S / 2), int(cy - S / 2)))


def rounded_tile(fill_fn):
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    tile = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    fill_fn(tile)
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle((24, 24, S - 24, S - 24), radius=190, fill=255)
    img.paste(tile, (0, 0), mask)
    ImageDraw.Draw(img).rounded_rectangle((24, 24, S - 24, S - 24), radius=190, outline=BROWN, width=26)
    return img


def option_a():
    # a brown shadow of the banner, then the banner
    sh = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    banner(ImageDraw.Draw(sh), S / 2 + 22, S / 2 + 30, 960, 560, -8, 1)
    r, g, b, a = sh.split()
    sh = Image.merge("RGBA", (r.point(lambda _: BROWN[0]), g.point(lambda _: BROWN[1]), b.point(lambda _: BROWN[2]), a))
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    img.alpha_composite(sh)
    banner(ImageDraw.Draw(img), S / 2, S / 2, 960, 560, -8, 1)
    letters(img, "DT", S / 2, S / 2, 470, -8)
    return img


def option_b():
    def fill(t):
        d = ImageDraw.Draw(t)
        for yy in range(S):
            k = yy / S
            d.line((0, yy, S, yy), fill=tuple(int(SKY_T[i] + (SKY_B[i] - SKY_T[i]) * k) for i in range(3)) + (255,))
        # a dirt hill along the bottom, with darker clods
        d.ellipse((-260, 640, S + 260, 1500), fill=DIRT)
        rnd = random.Random(4)
        for _ in range(60):
            x, y, r = rnd.uniform(0, S), rnd.uniform(720, S), rnd.uniform(10, 30)
            d.ellipse((x - r, y - r * 0.7, x + r, y + r * 0.7), fill=DIRT_D)
    img = rounded_tile(fill)
    banner(ImageDraw.Draw(img), S / 2, S * 0.44, 900, 380, -7, 2)
    letters(img, "DT", S / 2, S * 0.44, 330, -7)
    return img


def option_c():
    def fill(t):
        d = ImageDraw.Draw(t)
        d.rectangle((0, 0, S, S), fill=(66, 40, 24, 255))
        rnd = random.Random(7)
        for _ in range(140):
            x, y, r = rnd.uniform(0, S), rnd.uniform(0, S), rnd.uniform(6, 20)
            d.ellipse((x - r, y - r * 0.7, x + r, y + r * 0.7), fill=(92, 58, 34, 255))
    img = rounded_tile(fill)
    banner(ImageDraw.Draw(img), S / 2, S / 2, 940, 440, -8, 3)
    letters(img, "DT", S / 2, S / 2, 380, -8)
    return img


for name, fn in [("A_banner", option_a), ("B_sky", option_b), ("C_earth", option_c)]:
    im = fn()
    im.resize((512, 512), Image.LANCZOS).save(f"{OUT}/icon_{name}.png")
    # a strip at the sizes Windows shows (256 down to 16), for judging the small ones
    sizes = [256, 64, 48, 32, 24, 16]
    sheet = Image.new("RGBA", (sum(sizes) + 20 * len(sizes) + 20, 296), (236, 236, 236, 255))
    x = 20
    for s in sizes:
        sheet.alpha_composite(im.resize((s, s), Image.LANCZOS), (x, 20 + (256 - s) // 2))
        x += s + 20
    sheet.save(f"{OUT}/sizes_{name}.png")
print("ok")
