"""
Packs the renders of build.py into sheets for the app:

    python tools/mascots3d/pack.py <renders dir> src/mochi/sprites

Per character (N head angles, YAWS in build.py):
  <name>.webp    the live sheet. Blocks, one under the other, each cropped to
                 what its layer ever covers (across every angle), N columns:
                   body   tint, gloss, detail   (the moving parts left out)
                   face   one row per look      (build.py LOOKS)
                   g0…    tint, gloss, detail   per moving part (tails, wings…)
  <name>_s.webp  a light one for the character picker: SMALL cells, every other
                 angle, tint, gloss, detail of everything at rest in one piece.
and meta.json: per character the angles, each block's place in the sheet and in
the cell, the looks, each part's animation and pivot, and the lights that blink.
The app composes a layer as colour × tint + gloss, then its detail over it.

    python tools/mascots3d/pack.py --acc <accessory renders dir> src/mochi/sprites
packs each accessory (build.py --acc: acc-<name>_NN.png, own colours) into
acc-<name>.webp, one row of cropped cells, and accessories.json.

    python tools/mascots3d/pack.py --check <renders dir> <name> <hex> <out.png>
composes every angle at rest the same way, to compare with the --preview render.
"""

import json
import sys
from pathlib import Path

from PIL import Image, ImageChops

SMALL = 128
PAD = 2


def frames(src: Path, name: str):
    n = 0
    while (src / f"{name}_tint_{n:02d}.png").exists():
        n += 1
    return n


def gloss_curve(v: int) -> int:
    """The highlights without the grey veil the sky's reflection leaves on the
    whole body (it would wash dark bodies out): below VEIL is nothing."""
    VEIL = 62
    return 0 if v <= VEIL else round(((v - VEIL) / (255 - VEIL)) ** 1.15 * 255)


def load(src: Path, name: str, kind: str, i: int) -> Image.Image:
    im = Image.open(src / f"{name}_{kind}_{i:02d}.png").convert("RGBA")
    if kind.endswith("tint") or kind.endswith("gloss"):
        # Grey is enough: keep the light, drop colour noise.
        g = im.convert("L")
        if kind.endswith("gloss"):
            g = g.point(gloss_curve)
        im = Image.merge("RGBA", (g, g, g, im.getchannel("A")))
    return im


def read_meta(src: Path, name: str):
    p = src / f"{name}.json"
    return json.loads(p.read_text()) if p.exists() else {}


def blocks(meta):
    """The sheet's blocks: (key, the render kinds in it)."""
    out = [("body", ["tint", "gloss", "detail"])]
    looks = meta.get("looks", [])
    if looks:
        out.append(("face", [f"face{i}" for i in range(len(looks))]))
    for gi in range(len(meta.get("groups", []))):
        out.append((f"g{gi}", [f"g{gi}tint", f"g{gi}gloss", f"g{gi}detail"]))
    return out


def at_rest(src: Path, name: str, i: int, meta) -> list:
    """tint, gloss, detail of the whole character at rest, the face looking ahead."""
    t, g, d = (load(src, name, k, i) for k in ("tint", "gloss", "detail"))
    looks = meta.get("looks", [])
    if looks:
        d.alpha_composite(load(src, name, f"face{looks.index(0.0)}", i))
    for gi in range(len(meta.get("groups", []))):
        t.alpha_composite(load(src, name, f"g{gi}tint", i))
        g.alpha_composite(load(src, name, f"g{gi}gloss", i))
        d.alpha_composite(load(src, name, f"g{gi}detail", i))
    return [t, g, d]


def pack(src: Path, out: Path):
    out.mkdir(parents=True, exist_ok=True)
    names = sorted({p.name.split("_tint_")[0] for p in src.glob("*_tint_00.png") if "_g" not in p.name.split("_tint_")[0]})
    all_meta = {}
    for name in names:
        n = frames(src, name)
        size = Image.open(src / f"{name}_tint_00.png").size[0]
        meta = read_meta(src, name)
        bl = blocks(meta)
        # Each block cropped to what it ever covers.
        imgs, boxes = {}, {}
        for key, kinds in bl:
            box = None
            for kind in kinds:
                for i in range(n):
                    im = load(src, name, kind, i)
                    imgs[(kind, i)] = im
                    b = im.getchannel("A").point(lambda v: 255 if v > 2 else 0).getbbox()
                    if b:
                        box = b if box is None else (min(box[0], b[0]), min(box[1], b[1]), max(box[2], b[2]), max(box[3], b[3]))
            box = box or (0, 0, 1, 1)
            boxes[key] = (max(0, box[0] - PAD), max(0, box[1] - PAD), min(size, box[2] + PAD), min(size, box[3] + PAD))
        width = max((b[2] - b[0]) * n for b in boxes.values())
        height = sum((boxes[k][3] - boxes[k][1]) * len(kinds) for k, kinds in bl)
        sheet = Image.new("RGBA", (width, height), (0, 0, 0, 0))
        y = 0
        place = {}
        for key, kinds in bl:
            x0, y0, x1, y1 = boxes[key]
            w, h = x1 - x0, y1 - y0
            place[key] = {"y": y, "x0": x0, "y0": y0, "w": w, "h": h}
            for r, kind in enumerate(kinds):
                for i in range(n):
                    sheet.paste(imgs[(kind, i)].crop((x0, y0, x1, y1)), (i * w, y + r * h))
            y += h * len(kinds)
        path = out / f"{name}.webp"
        sheet.save(path, "WEBP", quality=88, alpha_quality=90, method=6)

        # The picker's: every other angle, small, at rest.
        idx = list(range(0, n, 2))
        small = Image.new("RGBA", (SMALL * len(idx), SMALL * 3), (0, 0, 0, 0))
        for c, i in enumerate(idx):
            for r, im in enumerate(at_rest(src, name, i, meta)):
                small.paste(im.resize((SMALL, SMALL), Image.LANCZOS), (c * SMALL, r * SMALL))
        spath = out / f"{name}_s.webp"
        small.save(spath, "WEBP", quality=88, alpha_quality=90, method=6)

        groups = [{"anim": g["anim"], "pivot": g["pivot"], "box": place[f"g{gi}"]} for gi, g in enumerate(meta.get("groups", []))]
        all_meta[name] = {
            "angles": n,
            "cell": size,
            "body": place["body"],
            "face": place.get("face"),
            "looks": meta.get("looks", []),
            "groups": groups,
            "blink": meta.get("blink", []),
            "smallAngles": len(idx),
        }
        mb = width * height * 4 / 1e6
        print(f"{name}: {n} angles, {width}x{height} ({mb:.0f} MB decoded), {path.stat().st_size // 1024} KB + {spath.stat().st_size // 1024} KB")
    (out / "meta.json").write_text(json.dumps(all_meta, separators=(",", ":")))


def pack_acc(src: Path, out: Path):
    out.mkdir(parents=True, exist_ok=True)
    names = sorted({p.name[4:].rsplit("_", 1)[0] for p in src.glob("acc-*_00.png")})
    all_meta = {}
    for name in names:
        n = 0
        while (src / f"acc-{name}_{n:02d}.png").exists():
            n += 1
        ims = [Image.open(src / f"acc-{name}_{i:02d}.png").convert("RGBA") for i in range(n)]
        size = ims[0].size[0]
        box = None
        for im in ims:
            b = im.getchannel("A").point(lambda v: 255 if v > 2 else 0).getbbox()
            if b:
                box = b if box is None else (min(box[0], b[0]), min(box[1], b[1]), max(box[2], b[2]), max(box[3], b[3]))
        box = box or (0, 0, 1, 1)
        x0, y0, x1, y1 = max(0, box[0] - PAD), max(0, box[1] - PAD), min(size, box[2] + PAD), min(size, box[3] + PAD)
        w, h = x1 - x0, y1 - y0
        sheet = Image.new("RGBA", (w * n, h), (0, 0, 0, 0))
        for i, im in enumerate(ims):
            sheet.paste(im.crop((x0, y0, x1, y1)), (i * w, 0))
        path = out / f"acc-{name}.webp"
        sheet.save(path, "WEBP", quality=90, alpha_quality=92, method=6)
        all_meta[name] = {"angles": n, "cell": size, "box": {"y": 0, "x0": x0, "y0": y0, "w": w, "h": h}}
        print(f"acc {name}: {n} angles, {w * n}x{h}, {path.stat().st_size // 1024} KB")
    (out / "accessories.json").write_text(json.dumps(all_meta, separators=(",", ":")))


def compose(src: Path, name: str, color: str, idx: int):
    rgb = tuple(int(color.lstrip("#")[i : i + 2], 16) for i in (0, 2, 4))
    t, g, d = at_rest(src, name, idx, read_meta(src, name))
    body = ImageChops.multiply(t.convert("RGB"), Image.new("RGB", t.size, rgb))
    body = ImageChops.add(body, g.convert("RGB"))
    body.putalpha(t.getchannel("A"))
    body.alpha_composite(d)
    return body


if __name__ == "__main__":
    if sys.argv[1] == "--acc":
        pack_acc(Path(sys.argv[2]), Path(sys.argv[3]))
    elif sys.argv[1] == "--check":
        src, name, color, out = Path(sys.argv[2]), sys.argv[3], sys.argv[4], sys.argv[5]
        n = frames(src, name)
        ims = [compose(src, name, color, i) for i in range(n)]
        w = ims[0].size[0]
        sheet = Image.new("RGBA", (w * n, w), (24, 26, 32, 255))
        for i, im in enumerate(ims):
            sheet.alpha_composite(im, (i * w, 0))
        sheet.save(out)
    else:
        pack(Path(sys.argv[1]), Path(sys.argv[2]))
