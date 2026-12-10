"""Contact sheet of preview renders: python contact.py <dir> <tag> <out.png> [cols]"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw

NAMES = ["mochi", "cat", "fox", "robot", "ghost", "slime", "owl", "bunny", "bear", "panda",
         "penguin", "frog", "dragon", "unicorn", "octopus", "bee", "alien", "chick", "dog", "mushroom"]

src, tag, out = Path(sys.argv[1]), sys.argv[2], sys.argv[3]
cols = int(sys.argv[4]) if len(sys.argv) > 4 else 5
ims = [(n, Image.open(src / f"{n}_beauty_{tag}.png")) for n in NAMES if (src / f"{n}_beauty_{tag}.png").exists()]
w, h = ims[0][1].size
rows = (len(ims) + cols - 1) // cols
sheet = Image.new("RGBA", (w * cols, (h + 18) * rows), (24, 26, 32, 255))
d = ImageDraw.Draw(sheet)
for i, (n, im) in enumerate(ims):
    x, y = (i % cols) * w, (i // cols) * (h + 18)
    sheet.alpha_composite(im, (x, y))
    d.text((x + 6, y + h + 2), n, fill=(200, 200, 210, 255))
sheet.save(out)
