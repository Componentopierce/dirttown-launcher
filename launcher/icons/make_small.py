"""The launcher icon's small frames (1.5.22): 16, 24 and 32 px drawn for their size, so DT reads in Explorer's lists,
the taskbar and the title bar on light and dark themes. The big frames (48 to 256) stay the DT badge from
make_icons.py. Writes launcher.ico (all seven sizes) from launcher_256.png and these.

    python make_small.py            (run in launcher/icons)
"""
from PIL import Image, ImageDraw, ImageFont

BROWN = (42, 26, 16, 255)
TILE = (74, 46, 26, 255)
YEL = (245, 194, 27, 255)
FONT = r"C:\Windows\Fonts\ariblk.ttf"

# 16 px: drawn by hand, pixel by pixel ("#" dark brown letters, on the yellow band)
D = ["####.",
     "#..##",
     "#...#",
     "#...#",
     "#...#",
     "#..##",
     "####."]
T = ["#####",
     "..#..",
     "..#..",
     "..#..",
     "..#..",
     "..#..",
     "..#.."]


def frame16():
    im = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, 15, 15), radius=3, fill=TILE, outline=BROWN)
    d.rectangle((0, 3, 15, 12), fill=YEL)            # the band, edge to edge
    d.line((0, 3, 0, 12), fill=BROWN)
    d.line((15, 3, 15, 12), fill=BROWN)
    for glyph, x0 in ((D, 2), (T, 9)):
        for y, row in enumerate(glyph):
            for x, c in enumerate(row):
                if c == "#":
                    im.putpixel((x0 + x, 4 + y), BROWN)
    # D's thicker left stem
    for y in range(7):
        im.putpixel((3, 4 + y), BROWN)
    return im


def frame(s):
    """24 and 32 px: the badge simplified, drawn 8x and scaled down."""
    k = 8
    S = s * k
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, S - 1, S - 1), radius=S // 5, fill=TILE, outline=BROWN, width=k)
    band = (int(S * 0.2), int(S * 0.8))
    d.rectangle((k, band[0], S - 1 - k, band[1]), fill=YEL)
    f = ImageFont.truetype(FONT, int(S * 0.56))
    l, t, r, b = d.textbbox((0, 0), "DT", font=f)
    d.text(((S - (r - l)) / 2 - l, (band[0] + band[1]) / 2 - (b - t) / 2 - t), "DT", font=f, fill=BROWN)
    return im.resize((s, s), Image.LANCZOS)


if __name__ == "__main__":
    big = Image.open("launcher_256.png").convert("RGBA")
    frames = {16: frame16(), 24: frame(24), 32: frame(32)}
    for s in (48, 64, 128, 256):
        frames[s] = big.resize((s, s), Image.LANCZOS)
    order = [frames[s] for s in (256, 128, 64, 48, 32, 24, 16)]
    order[0].save("launcher.ico", format="ICO", sizes=[(s, s) for s in (256, 128, 64, 48, 32, 24, 16)], append_images=order[1:])
    print("launcher.ico written")
