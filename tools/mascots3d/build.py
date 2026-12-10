"""
Jarvis mascots in 3D: models each character in Blender, lights it like a vinyl
toy in a studio and renders it at every head angle the app uses (33).

    blender -b -P tools/mascots3d/build.py -- --only fox --out tools/mascots3d/out

Per character and angle it renders three images (transparent background):
  tint   the body in white, light only: the app multiplies it by the user's colour
  gloss  the body's highlights only: added on top, so a coloured body still shines
  detail the parts with their own colours (muzzle, nose, horns…), the body held out
The eyes are not modelled: the app draws them live (they blink, follow the
mouse and change with the mood). pack.py turns the renders into sheets.

Units: R = 1 is the app's body unit. The head is a rounded box of half sizes
RX × RX × RY (a round cross-section, so the eyes the app places by angle land
on it), the camera is orthographic and frames ±SPAN/2 around the body centre.
"""

import json
import math
import os
import sys

import bpy
import bmesh
from mathutils import Vector

RX, RY = 1.14, 0.88
SPAN = 4.4  # the sprite covers 4.4 R
SIZE = 256
YAWS = [round(-1.0 + i * 0.0625, 4) for i in range(33)]


def args():
    a = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out = {"only": None, "out": os.path.join(os.path.dirname(__file__), "out"), "size": SIZE, "yaws": None, "preview": False}
    i = 0
    while i < len(a):
        k = a[i]
        if k == "--only":
            out["only"] = a[i + 1].split(",")
            i += 1
        elif k == "--out":
            out["out"] = a[i + 1]
            i += 1
        elif k == "--size":
            out["size"] = int(a[i + 1])
            i += 1
        elif k == "--yaws":
            out["yaws"] = [float(v) for v in a[i + 1].split(",")]
            i += 1
        elif k == "--preview":
            out["preview"] = True
        elif k == "--face-only":
            out["face_only"] = True
        elif k == "--acc":
            out["acc"] = a[i + 1].split(",") if i + 1 < len(a) and not a[i + 1].startswith("--") else list(ACCESSORIES)
            i += 1 if i + 1 < len(a) and not a[i + 1].startswith("--") else 0
        i += 1
    return out


# ── Scene ─────────────────────────────────────────────────────────────────────


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    for eng in ("BLENDER_EEVEE_NEXT", "BLENDER_EEVEE"):
        try:
            sc.render.engine = eng
            break
        except TypeError:
            continue
    ee = sc.eevee
    for k, v in (("taa_render_samples", 64), ("use_shadows", True), ("use_raytracing", True), ("shadow_ray_count", 2), ("shadow_step_count", 8)):
        if hasattr(ee, k):
            setattr(ee, k, v)
    if hasattr(ee, "ray_tracing_options"):
        ee.ray_tracing_options.resolution_scale = "1"
    sc.render.film_transparent = True
    sc.render.image_settings.file_format = "PNG"
    sc.render.image_settings.color_mode = "RGBA"
    sc.render.image_settings.color_depth = "8"
    sc.view_settings.view_transform = "Standard"
    sc.view_settings.look = "None"
    sc.view_settings.exposure = 0.0
    sc.render.resolution_percentage = 100

    world = bpy.data.worlds.new("studio")
    sc.world = world
    world.use_nodes = True
    bg = world.node_tree.nodes["Background"]
    bg.inputs[0].default_value = (0.62, 0.64, 0.7, 1)
    bg.inputs[1].default_value = 0.55

    cam = bpy.data.cameras.new("cam")
    cam.type = "ORTHO"
    cam.ortho_scale = SPAN
    co = bpy.data.objects.new("cam", cam)
    co.location = (0, -12, 0)
    co.rotation_euler = (math.pi / 2, 0, 0)
    sc.collection.objects.link(co)
    sc.camera = co

    def area(name, loc, energy, size, color=(1, 1, 1)):
        l = bpy.data.lights.new(name, "AREA")
        l.energy = energy
        l.shape = "DISK"
        l.size = size
        l.color = color
        o = bpy.data.objects.new(name, l)
        o.location = loc
        sc.collection.objects.link(o)
        d = Vector((0, 0, 0)) - Vector(loc)
        o.rotation_euler = d.to_track_quat("-Z", "Y").to_euler()
        return o

    # Key from the top left (as the app's 2D shading), soft fill, warm bounce, cool rim.
    area("key", (-4.5, -6, 5.5), 1500, 5)
    area("fill", (5, -6, 1), 380, 6, (0.92, 0.95, 1))
    area("bounce", (0, -3, -5), 160, 6, (1, 0.96, 0.9))
    area("rim", (4, 6, 3), 900, 3, (0.9, 0.95, 1))
    area("rim2", (-4, 5, 1), 400, 3)


def root():
    e = bpy.data.objects.get("root")
    if e is None:
        e = bpy.data.objects.new("root", None)
        bpy.context.scene.collection.objects.link(e)
    return e


TINT, DETAIL = [], []


def link(o, tint):
    bpy.context.scene.collection.objects.link(o) if o.name not in bpy.context.scene.collection.objects else None
    o.parent = root()
    (TINT if tint else DETAIL).append(o)
    return o


def smooth(o, levels=2):
    m = o.modifiers.new("sub", "SUBSURF")
    m.levels = levels
    m.render_levels = levels
    for p in o.data.polygons:
        p.use_smooth = True
    return o


def sgnpow(v, e):
    return math.copysign(abs(v) ** e, v)


def blob(name, size, loc=(0, 0, 0), e=0.82, rot=(0, 0, 0), tint=True, seg=48, shape=None):
    """A rounded box (superellipsoid): e=1 is an ellipsoid, lower is boxier.
    `shape(x, y, z)` may move each unit-sphere point before scaling."""
    me = bpy.data.meshes.new(name)
    bm = bmesh.new()
    bmesh.ops.create_uvsphere(bm, u_segments=seg, v_segments=seg // 2, radius=1)
    for v in bm.verts:
        x, y, z = v.co
        x, y, z = sgnpow(x, e), sgnpow(y, e), sgnpow(z, e)
        if shape:
            x, y, z = shape(x, y, z)
        v.co = Vector((x * size[0], y * size[1], z * size[2]))
    bm.to_mesh(me)
    bm.free()
    o = bpy.data.objects.new(name, me)
    o.location = loc
    o.rotation_euler = rot
    link(o, tint)
    for p in me.polygons:
        p.use_smooth = True
    return o


def cone(name, r, h, loc, rot=(0, 0, 0), flat=0.5, tint=True, round_tip=0.25):
    """An ear / horn: a cone flattened in depth, its tip rounded."""
    me = bpy.data.meshes.new(name)
    bm = bmesh.new()
    rings, segs = 16, 32
    verts = []
    for i in range(rings + 1):
        t = i / rings
        # Radius narrows to the tip, rounded at the end.
        rr = r * (1 - t) ** 0.85
        if t > 1 - round_tip:
            k = (t - (1 - round_tip)) / round_tip
            rr = max(rr, r * 0.18 * math.sqrt(max(0, 1 - k * k)))
        ring = []
        for j in range(segs):
            a = j / segs * math.pi * 2
            ring.append(bm.verts.new((math.cos(a) * rr, math.sin(a) * rr * flat, t * h)))
        verts.append(ring)
    for i in range(rings):
        for j in range(segs):
            bm.faces.new((verts[i][j], verts[i][(j + 1) % segs], verts[i + 1][(j + 1) % segs], verts[i + 1][j]))
    bm.faces.new(list(reversed(verts[0])))
    tip = bm.verts.new((0, 0, h + r * 0.02))
    for j in range(segs):
        bm.faces.new((verts[rings][j], verts[rings][(j + 1) % segs], tip))
    bm.to_mesh(me)
    bm.free()
    o = bpy.data.objects.new(name, me)
    o.location = loc
    o.rotation_euler = rot
    link(o, tint)
    for p in me.polygons:
        p.use_smooth = True
    return o


def tube(name, pts, radius, taper=None, tint=True):
    """A tail / tentacle / antenna: a bevelled curve through `pts`."""
    cu = bpy.data.curves.new(name, "CURVE")
    cu.dimensions = "3D"
    cu.bevel_depth = radius
    cu.bevel_resolution = 6
    cu.resolution_u = 24
    cu.use_fill_caps = True
    sp = cu.splines.new("NURBS")
    sp.points.add(len(pts) - 1)
    for p, c in zip(sp.points, pts):
        p.co = (c[0], c[1], c[2], 1)
        p.radius = c[3] if len(c) > 3 else 1
    sp.use_endpoint_u = True
    sp.order_u = 3
    o = bpy.data.objects.new(name, cu)
    link(o, tint)
    return o


def body_surface_y(body, x, z):
    """Where the front of the body is at (x, z): y of the first hit from the camera."""
    dg = bpy.context.evaluated_depsgraph_get()
    ev = body.evaluated_get(dg)
    mw = body.matrix_world
    inv = mw.inverted()
    o = inv @ Vector((x, -10, z))
    d = (inv.to_3x3() @ Vector((0, 1, 0))).normalized()
    ok, loc, _n, _i = ev.ray_cast(o, d)
    return (mw @ loc).y if ok else -RX


# ── Materials ────────────────────────────────────────────────────────────────


def principled(name, color, rough=0.42, spec=0.5, coat=0.0, sss=0.0, emission=None):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Roughness"].default_value = rough
    for k in ("Specular IOR Level", "Specular"):
        if k in b.inputs:
            b.inputs[k].default_value = spec
    if "Coat Weight" in b.inputs:
        b.inputs["Coat Weight"].default_value = coat
        b.inputs["Coat Roughness"].default_value = 0.18
    if sss and "Subsurface Weight" in b.inputs:
        b.inputs["Subsurface Weight"].default_value = sss
        b.inputs["Subsurface Radius"].default_value = (0.4, 0.3, 0.25)
        b.inputs["Subsurface Scale"].default_value = 0.08
    if emission:
        b.inputs["Emission Color"].default_value = (*emission, 1)
        b.inputs["Emission Strength"].default_value = 3
    return m


def holdout():
    m = bpy.data.materials.get("holdout")
    if m:
        return m
    m = bpy.data.materials.new("holdout")
    m.use_nodes = True
    nt = m.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    h = nt.nodes.new("ShaderNodeHoldout")
    nt.links.new(h.outputs[0], out.inputs[0])
    return m


def hexc(h):
    h = h.lstrip("#")
    srgb = [int(h[i : i + 2], 16) / 255 for i in (0, 2, 4)]
    return tuple(c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in srgb)


def masked(name, color, mask, rough=0.4, coat=0.3):
    """`color` only where `mask(nt, xyz)` (a node socket, 0…1, in the object's
    own coordinates) is on; see-through elsewhere. For decals that sit on a part."""
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    if hasattr(m, "surface_render_method"):
        m.surface_render_method = "BLENDED"
    nt = m.node_tree
    out = nt.nodes["Material Output"]
    b = nt.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*hexc(color), 1)
    b.inputs["Roughness"].default_value = rough
    if "Coat Weight" in b.inputs:
        b.inputs["Coat Weight"].default_value = coat
    tc = nt.nodes.new("ShaderNodeTexCoord")
    sep = nt.nodes.new("ShaderNodeSeparateXYZ")
    # Unit sphere → turned (the face looking up/down) → back: identity until set_look.
    m1 = nt.nodes.new("ShaderNodeMapping")
    m1.name = "look"
    m2 = nt.nodes.new("ShaderNodeMapping")
    m2.name = "unlook"
    nt.links.new(tc.outputs["Object"], m1.inputs["Vector"])
    nt.links.new(m1.outputs[0], m2.inputs["Vector"])
    nt.links.new(m2.outputs[0], sep.inputs[0])
    fac = mask(nt, sep.outputs)
    tr = nt.nodes.new("ShaderNodeBsdfTransparent")
    mix = nt.nodes.new("ShaderNodeMixShader")
    nt.links.new(fac, mix.inputs[0])
    nt.links.new(tr.outputs[0], mix.inputs[1])
    nt.links.new(b.outputs[0], mix.inputs[2])
    nt.links.new(mix.outputs[0], out.inputs[0])
    return m


def _math(nt, op, a, b=None):
    n = nt.nodes.new("ShaderNodeMath")
    n.operation = op
    for i, v in enumerate((a, b)):
        if v is None:
            continue
        if isinstance(v, (int, float)):
            n.inputs[i].default_value = v
        else:
            nt.links.new(v, n.inputs[i])
    return n.outputs[0]


def _ramp(nt, v, lo, hi):
    """0 at `lo`, 1 at `hi` (smooth), clamped."""
    n = nt.nodes.new("ShaderNodeMapRange")
    n.interpolation_type = "SMOOTHSTEP"
    n.inputs["From Min"].default_value = lo
    n.inputs["From Max"].default_value = hi
    nt.links.new(v, n.inputs["Value"])
    return n.outputs[0]


def ellipses(spots, front=True, soft=0.12):
    """Mask: the union of ellipses (cx, cz, ax, az) seen from the front (x, z)."""

    def mask(nt, xyz):
        x, y, z = xyz[0], xyz[1], xyz[2]
        acc = None
        for cx, cz, ax, az in spots:
            dx = _math(nt, "DIVIDE", _math(nt, "SUBTRACT", x, cx), ax)
            dz = _math(nt, "DIVIDE", _math(nt, "SUBTRACT", z, cz), az)
            d = _math(nt, "ADD", _math(nt, "MULTIPLY", dx, dx), _math(nt, "MULTIPLY", dz, dz))
            inside = _ramp(nt, d, 1.0, 1.0 - soft)
            acc = inside if acc is None else _math(nt, "MAXIMUM", acc, inside)
        if front:
            acc = _math(nt, "MULTIPLY", acc, _ramp(nt, y, 0.15, -0.15))
        return acc

    return mask


def above(h0, h1, axis=2):
    """Mask: on above height h0 (fully at h1), along the part's own axis."""
    return lambda nt, xyz: _ramp(nt, xyz[axis], h0, h1)


SHELLS = [0]


def shell(src, name, mat, grow=None):
    """A copy of `src` a hair bigger, painted with `mat` (a decal that follows it).
    Each shell sits a little above the last, so stacked decals never fight."""
    if grow is None:
        SHELLS[0] += 1
        grow = 1.006 + 0.007 * SHELLS[0]
    o = bpy.data.objects.new(name, src.data)
    o.location = src.location
    o.rotation_euler = src.rotation_euler
    o.scale = tuple(v * grow for v in src.scale)
    link(o, False)
    o.data = src.data.copy()
    paint(o, mat)
    return o


def set_mat(o, m):
    o.data.materials.clear()
    o.data.materials.append(m)


# Per object: the material it has in the detail pass (its own colour).
OWN = {}


def paint(o, m):
    OWN[o.name] = m
    set_mat(o, m)
    return o


def vinyl(color, **kw):
    return principled(f"vinyl{color}", hexc(color), rough=kw.get("rough", 0.38), spec=0.5, coat=kw.get("coat", 0.35), sss=kw.get("sss", 0.0))


# ── Characters ───────────────────────────────────────────────────────────────

def white_body():
    return bpy.data.materials.get("tint_light") or principled("tint_light", (0.62, 0.62, 0.62), rough=0.5, spec=0.0)


GLOSS = {"slime": (0.14, 0.6, 0.5)}
CURRENT = [""]


def gloss_body():
    rough, spec, coat = GLOSS.get(CURRENT[0], (0.5, 0.28, 0.06))
    name = f"tint_gloss{rough}"
    return bpy.data.materials.get(name) or principled(name, (0, 0, 0), rough=rough, spec=spec, coat=coat)


def head(e=0.82, sx=1.02, sy=1.02, sz=0.98, shape=None):
    """The main body: what the eyes sit on. Tinted."""
    b = blob("body", (RX * sx, RX * sy, RY * sz), e=e, shape=shape)
    return b


def ear_pair(body, ang, r, h, lean, flat=0.45, tint=True, inner=None, tip=None, sink=0.18, mat=None, round_tip=0.25):
    out = []
    for sd in (-1, 1):
        x = math.sin(ang) * RX * 0.9 * sd
        # The top of the body there.
        z = top_z(body, x) - sink
        o = cone(f"ear{sd}", r, h, (x, 0.0, z), rot=(0, sd * lean, 0), flat=flat, tint=tint, round_tip=round_tip)
        if mat:
            paint(o, mat)
        out.append(o)
        if inner:
            i = cone(f"inner{sd}", r * 0.55, h * 0.66, (x + sd * 0.02, -r * flat * 0.62, z + 0.08), rot=(0, sd * lean, 0), flat=flat * 0.45, tint=False, round_tip=round_tip)
            paint(i, inner)
        if tip:
            t = cone(f"tip{sd}", r * 0.48, h * 0.36, (x + math.sin(sd * lean) * h * 0.66, 0.0, z + math.cos(lean) * h * 0.64), rot=(0, sd * lean, 0), flat=flat * 1.05, tint=False)
            paint(t, tip)
    return out


def top_z(body, x):
    dg = bpy.context.evaluated_depsgraph_get()
    ev = body.evaluated_get(dg)
    ok, loc, _n, _i = ev.ray_cast(Vector((x, 0, 10)), Vector((0, 0, -1)))
    return loc.z if ok else RY


def face_y(body, x, z, out=0.0):
    return body_surface_y(body, x, z) - out


# ── Helpers for the characters ───────────────────────────────────────────────


def mat(color, rough=0.38, coat=0.35, spec=0.5, sss=0.0, metal=0.0, emission=None, glass=False):
    m = principled(f"m{color}{rough}{metal}{emission}{glass}", hexc(color), rough=rough, spec=spec, coat=coat, sss=sss, emission=hexc(emission) if emission else None)
    b = m.node_tree.nodes["Principled BSDF"]
    if metal:
        b.inputs["Metallic"].default_value = metal
    if glass:
        b.inputs["Transmission Weight"].default_value = 1.0
        b.inputs["Alpha"].default_value = 0.45
        if hasattr(m, "surface_render_method"):
            m.surface_render_method = "BLENDED"
    return m


def on_face(body, x, z, push=0.0):
    """The front of the body at (x, z), pushed `push` out towards the camera."""
    return (x, body_surface_y(body, x, z) - push, z)


def part(name, size, loc, color=None, e=0.9, rot=(0, 0, 0), m=None, shape=None):
    """A detail blob in its own colour (color/m), or a tinted one (neither)."""
    tint = color is None and m is None
    o = blob(name, size, loc, e=e, rot=rot, tint=tint, shape=shape)
    if not tint:
        paint(o, m or mat(color))
    return o


def face_line(body, name, pts, r, color):
    """A thin line drawn on the face (a mouth, whiskers): a tube hugging the surface."""
    p3 = [(*on_face(body, x, z, -0.005), w) for (x, z, w) in pts]
    o = tube(name, p3, r * 1.3, tint=False)
    paint(o, mat(color, rough=0.5, coat=0.0))
    return o


def decal(body, name, color, spots, front=True, soft=0.12, alpha=1.0):
    m = masked(name, color, ellipses(spots, front=front, soft=soft))
    if alpha < 1:
        nt = m.node_tree
        mix = [n for n in nt.nodes if n.type == "MIX_SHADER"][0]
        src = mix.inputs[0].links[0].from_socket
        k = _math(nt, "MULTIPLY", src, alpha)
        nt.links.new(k, mix.inputs[0])
    return shell(body, name, m)


def bands(zs, soft=0.03):
    """Mask: horizontal bands (z0, z1) around the whole body."""

    def mask(nt, xyz):
        z = xyz[2]
        acc = None
        for z0, z1 in zs:
            b = _math(nt, "MULTIPLY", _ramp(nt, z, z0 - soft, z0 + soft), _ramp(nt, z, z1 + soft, z1 - soft))
            acc = b if acc is None else _math(nt, "MAXIMUM", acc, b)
        return acc

    return mask


def flat_shape(name, outline, thick, loc, rot, color=None, m=None):
    """A flat piece (a wing, a fin) from an outline in its own x/z plane."""
    me = bpy.data.meshes.new(name)
    bm = bmesh.new()
    vs = [bm.verts.new((x, 0, z)) for x, z in outline]
    bm.faces.new(vs)
    bm.to_mesh(me)
    bm.free()
    tint = color is None and m is None
    o = bpy.data.objects.new(name, me)
    o.location = loc
    o.rotation_euler = rot
    link(o, tint)
    so = o.modifiers.new("solid", "SOLIDIFY")
    so.thickness = thick
    so.offset = 0
    smooth(o, 2)
    if not tint:
        paint(o, m or mat(color))
    return o


def round_ears(body, ang, r, inner=None, color=None, sink=0.1):
    for sd in (-1, 1):
        x = math.sin(ang) * RX * 0.88 * sd
        z = top_z(body, x) - sink
        part(f"ear{sd}", (r, r * 0.5, r), (x, 0.05, z), color=color, e=0.95)
        if inner:
            y = -r * 0.5 + 0.03
            part(f"earin{sd}", (r * 0.58, r * 0.2, r * 0.58), (x * 1.02, y + 0.02, z + 0.01), color=inner, e=0.95)


def nose(body, z, w, color="#1c1210", h=None, x=0.0):
    p = on_face(body, x, z, 0.0)
    return part("nose", (w, w * 0.7, h or w * 0.72), (p[0], p[1] + 0.012, p[2]), m=mat(color, rough=0.18, coat=1.0, spec=0.7), e=0.92)


def egg(k=0.14):
    """Shape: narrower towards the top."""
    return lambda x, y, z: (x * (1 - k * max(0.0, z)), y * (1 - k * max(0.0, z)), z)


# ── Characters ───────────────────────────────────────────────────────────────


def build_mochi():
    return head(e=2 / 2.7, sx=1, sy=1, sz=1)


def build_cat():
    b = head(e=0.82)
    ear_pair(b, 0.66, 0.4, 0.62, 0.26, flat=0.42, inner=mat("#ffa4b6", sss=0.3), round_tip=0.4)
    decal(b, "muzzle", "#ffffff", [(0, -0.5, 0.48, 0.3)], alpha=0.45)
    decal(b, "stripes", "#4b5563", [(-0.2, 0.78, 0.06, 0.22), (0, 0.8, 0.065, 0.26), (0.2, 0.78, 0.06, 0.22)], alpha=0.7, soft=0.3)
    nose(b, -0.3, 0.08, "#ff8aa0")
    face_line(b, "mouth", [(-0.1, -0.44, 1), (-0.05, -0.47, 1), (0, -0.42, 1), (0.05, -0.47, 1), (0.1, -0.44, 1)], 0.018, "#3a2a28")
    for sd in (-1, 1):
        for k in (-1, 0, 1):
            x0 = sd * 0.26
            z0 = -0.36 + k * 0.05
            p0 = on_face(b, x0, z0, -0.01)
            pts = [(*p0, 1), (x0 + sd * 0.35, p0[1] - 0.05, z0 + k * 0.04, 0.7), (x0 + sd * 0.7, p0[1] - 0.02, z0 + k * 0.12, 0.3)]
            paint(tube(f"wh{sd}{k}", pts, 0.012, tint=False), mat("#2a2422", rough=0.5, coat=0))
    tube("tail", [(0.35, 0.7, -0.6, 1.0), (0.85, 0.75, -0.45, 1.0), (1.05, 0.75, 0.05, 1.0), (0.9, 0.78, 0.55, 0.9), (0.65, 0.8, 0.65, 0.7)], 0.12)
    return b


def build_fox():
    b = head(e=0.82)
    WHITE = mat("#fff8ef", sss=0.2)
    ears = ear_pair(b, 0.6, 0.44, 0.74, 0.2, flat=0.4, inner=WHITE, round_tip=0.45)
    for e in ears:
        shell(e, e.name + "_tip", masked("foxtip", "#2e1d16", above(0.5, 0.56)), grow=1.03)
    decal(b, "muzzle", "#fff8ef", [(-0.34, -0.58, 0.46, 0.34), (0.34, -0.58, 0.46, 0.34), (0, -0.68, 0.36, 0.3)])
    nose(b, -0.28, 0.12, h=0.085)
    face_line(b, "mouth", [(-0.09, -0.44, 1), (-0.045, -0.47, 1), (0, -0.41, 1), (0.045, -0.47, 1), (0.09, -0.44, 1)], 0.018, "#3a2420")
    tube("tail", [(0.45, 0.65, -0.55, 1.2), (0.95, 0.7, -0.35, 2.4), (1.15, 0.7, 0.2, 2.6), (0.85, 0.75, 0.7, 1.4), (0.55, 0.8, 0.82, 0.2)], 0.2)
    paint(tube("tailtip", [(1.12, 0.69, 0.25, 0.1), (1.0, 0.72, 0.55, 2.0), (0.7, 0.76, 0.8, 1.2), (0.5, 0.8, 0.85, 0.1)], 0.2, tint=False), WHITE)
    return b


def build_robot():
    b = head(e=0.34, sx=0.92, sy=0.92, sz=1.0)
    # The screen: a dark glass panel set into the face.
    p = on_face(b, 0, -0.05)
    part("bezel", (0.86, 0.08, 0.5), (0, p[1] + 0.03, -0.05), color="#3b4252", e=0.3)
    part("screen", (0.8, 0.06, 0.45), (0, p[1] + 0.0, -0.05), m=mat("#0b1220", rough=0.08, coat=1.0, spec=1.0), e=0.28)
    part("led", (0.13, 0.02, 0.022), (0, p[1] - 0.05, -0.37), m=mat("#5eead4", emission="#5eead4"), e=0.4)
    # Antenna with a light, and side bolts.
    t = top_z(b, 0)
    paint(tube("ant", [(0, 0, t - 0.05, 1), (0, 0, t + 0.2, 1), (0, 0, t + 0.33, 1)], 0.03, tint=False), mat("#64748b", metal=0.8, rough=0.3))
    part("bulb", (0.09, 0.09, 0.09), (0, 0, t + 0.38), m=mat("#f87171", emission="#ef4444"), e=1.0)
    part("socket", (0.11, 0.11, 0.05), (0, 0, t), color="#475569")
    for sd in (-1, 1):
        part(f"bolt{sd}", (0.1, 0.16, 0.18), (sd * 1.05, 0, -0.02), color="#475569", e=0.4)
    return b


def build_ghost():
    def hem(x, y, z):
        # A sheet: round on top, falling straight and opening a little like a
        # skirt below, the bottom cut flat with a wavy hem (no pinched point).
        if z < 0:
            a = math.atan2(x, -y)
            r = math.sqrt(x * x + y * y)
            d = -z
            # Sides go down instead of curving in: keep the radius of the equator.
            rr = max(r, 0.92) * (1 + 0.16 * d ** 1.4)
            if r > 1e-6:
                x, y = x / r * rr, y / r * rr
            z = -d * 0.95 - 0.1 * d ** 3 + 0.07 * math.sin(a * 6) * d ** 4
            return x, y, z
        return x, y, z

    b = head(e=0.9, sx=0.98, sy=0.98, sz=1.0, shape=hem)
    decal(b, "mouth", "#3b1f33", [(0, -0.46, 0.1, 0.12)], soft=0.1)
    return b


def build_slime():
    def drop(x, y, z):
        if z > 0:
            k = 1 - 0.3 * z ** 1.6
            return x * k, y * k, z * 1.08
        return x * 1.08, y * 1.08, z * 0.82

    # Its bubbles rise live in the app.
    return head(e=0.85, sx=1.0, sy=1.0, sz=1.0, shape=drop)


def build_owl():
    b = head(e=0.8, sx=0.94, sy=0.94, sz=1.06, shape=egg(0.14))
    cream = "#f6e7cf"
    decal(b, "discs", cream, [(-0.42, -0.08, 0.36, 0.36), (0.42, -0.08, 0.36, 0.36)])
    decal(b, "belly", cream, [(0, -0.72, 0.62, 0.45)])
    face_line(b, "feathers", [(-0.2, -0.6, 1), (-0.1, -0.66, 1), (0, -0.6, 1), (0.1, -0.66, 1), (0.2, -0.6, 1)], 0.014, "#a47148")
    beak = cone("beak", 0.1, 0.2, on_face(b, 0, -0.18, -0.02), rot=(math.pi * 0.62, 0, 0), flat=0.7, tint=False)
    paint(beak, mat("#f59e0b", rough=0.3))
    ear_pair(b, 0.56, 0.2, 0.42, 0.36, flat=0.5, round_tip=0.2)
    for sd in (-1, 1):
        part(f"wing{sd}", (0.22, 0.42, 0.52), (sd * 0.98, 0.1, -0.12), rot=(0, sd * 0.25, 0), e=0.9)
    return b


def build_bunny():
    b = head(e=0.82)
    ear_pair(b, 0.36, 0.28, 0.9, 0.12, flat=0.58, inner=mat("#ff94ab", sss=0.3), round_tip=0.55)
    decal(b, "muzzle", "#ffffff", [(0, -0.5, 0.42, 0.3)], alpha=0.5)
    nose(b, -0.3, 0.07, "#ff8aa0")
    face_line(b, "mouth", [(-0.08, -0.42, 1), (-0.04, -0.45, 1), (0, -0.39, 1), (0.04, -0.45, 1), (0.08, -0.42, 1)], 0.016, "#5a3a40")
    p = on_face(b, 0, -0.5, 0.0)
    part("teeth", (0.06, 0.03, 0.05), (0, p[1] - 0.005, -0.5), color="#ffffff", e=0.5)
    part("cotton", (0.22, 0.22, 0.22), (0.5, 0.9, -0.5), color="#ffffff", e=1.0)
    return b


def build_bear():
    b = head(e=0.82)
    round_ears(b, 0.62, 0.25, inner="#e8c9a8")
    p = on_face(b, 0, -0.4)
    part("snout", (0.36, 0.2, 0.25), (0, p[1] + 0.1, -0.4), color="#ead2b5", e=0.9)
    nose(b, -0.3, 0.1, h=0.07)
    p2 = on_face(b, 0, -0.3, 0)
    for o in [o for o in DETAIL if o.name == "nose"]:
        o.location.y = p[1] - 0.06
    face_line(b, "mouth", [(-0.08, -0.47, 1), (-0.04, -0.5, 1), (0, -0.44, 1), (0.04, -0.5, 1), (0.08, -0.47, 1)], 0.016, "#3a2420")
    for o in DETAIL:
        if o.name == "mouth":
            o.location.y -= 0.1
    return b


def build_panda():
    b = head(e=0.8, sx=1.05, sy=1.05, sz=0.98)
    round_ears(b, 0.6, 0.26, color="#1f1f23")
    decal(b, "patches", "#08080a", [(-0.42, -0.12, 0.22, 0.27), (0.42, -0.12, 0.22, 0.27), (-0.48, -0.24, 0.16, 0.17), (0.48, -0.24, 0.16, 0.17)], soft=0.08)
    nose(b, -0.31, 0.09, h=0.06)
    face_line(b, "mouth", [(-0.06, -0.43, 1), (0, -0.4, 1), (0.06, -0.43, 1)], 0.016, "#2a2a2e")
    for sd in (-1, 1):
        part(f"arm{sd}", (0.24, 0.3, 0.34), (sd * 0.98, -0.1, -0.5), color="#1f1f23", rot=(0, sd * 0.4, 0))
    return b


def build_penguin():
    b = head(e=0.8, sx=0.94, sy=0.94, sz=1.06, shape=egg(0.14))
    decal(b, "belly", "#fbfbfd", [(0, -0.5, 0.66, 0.6)], soft=0.08)
    decal(b, "facewhite", "#fbfbfd", [(-0.34, -0.06, 0.27, 0.27), (0.34, -0.06, 0.27, 0.27), (0, -0.22, 0.4, 0.28)], soft=0.06)
    beak = cone("beak", 0.12, 0.18, on_face(b, 0, -0.26, -0.03), rot=(math.pi / 2, 0, 0), flat=0.55, tint=False)
    paint(beak, mat("#fb923c", rough=0.3))
    for sd in (-1, 1):
        part(f"foot{sd}", (0.2, 0.18, 0.07), (sd * 0.34, -0.25, -0.98), color="#fb923c", e=0.8)
        part(f"flipper{sd}", (0.12, 0.3, 0.5), (sd * 1.0, 0.05, -0.2), rot=(0, sd * 0.35, 0), e=0.85)
    return b


def build_frog():
    b = head(e=0.76, sx=1.1, sy=1.1, sz=0.9)
    for sd in (-1, 1):
        part(f"dome{sd}", (0.36, 0.34, 0.34), (sd * 0.35, -0.42, 0.42), e=0.95)
    decal(b, "belly", "#d9f99d", [(0, -0.82, 0.62, 0.3)], alpha=0.9, soft=0.08)
    face_line(b, "smile", [(-0.36, -0.14, 1), (-0.18, -0.26, 1), (0, -0.29, 1), (0.18, -0.26, 1), (0.36, -0.14, 1)], 0.02, "#1f3a10")
    for sd in (-1, 1):
        part(f"nostril{sd}", (0.025, 0.015, 0.018), on_face(b, sd * 0.07, 0.02, -0.005), color="#1f3a10")
        part(f"foot{sd}", (0.24, 0.2, 0.08), (sd * 0.42, -0.3, -0.8), e=0.8)
    return b


def build_dragon():
    b = head(e=0.82)
    ivory = mat("#f5ead2", rough=0.35)
    for sd in (-1, 1):
        x = sd * 0.42
        z = top_z(b, x) - 0.12
        paint(cone(f"horn{sd}", 0.12, 0.45, (x, 0.0, z), rot=(0, sd * 0.35, 0), flat=0.9, tint=False, round_tip=0.1), ivory)
        wing = [(0, 0), (0.25, 0.55), (0.85, 0.6), (0.72, 0.32), (0.6, 0.38), (0.5, 0.12), (0.36, 0.2), (0.24, -0.05)]
        flat_shape(f"wing{sd}", [(sd * px, pz) for px, pz in wing], 0.05, (sd * 0.8, 0.45, 0.05), (0, sd * -0.15, sd * 0.35), m=mat("#5b21b6", rough=0.45))
    decal(b, "belly", "#fde9b8", [(0, -0.64, 0.4, 0.3)], soft=0.08)
    face_line(b, "plates", [(-0.26, -0.68, 1), (0, -0.72, 1), (0.26, -0.68, 1)], 0.01, "#c9a25a")
    for sd in (-1, 1):
        part(f"nostril{sd}", (0.03, 0.015, 0.02), on_face(b, sd * 0.08, -0.3, -0.005), color="#2e1065")
    face_line(b, "mouth", [(-0.13, -0.4, 1), (0, -0.45, 1), (0.13, -0.4, 1)], 0.018, "#2e1065")
    fang = cone("fang", 0.03, 0.07, on_face(b, 0.07, -0.43, 0.0), rot=(math.pi, 0, 0), flat=0.6, tint=False)
    paint(fang, mat("#ffffff"))
    tube("tail", [(0.4, 0.7, -0.6, 1.4), (0.9, 0.75, -0.45, 1.1), (1.1, 0.78, -0.05, 0.8), (1.0, 0.8, 0.3, 0.5)], 0.14)
    spade = flat_shape("spade", [(0, 0.2), (0.14, 0), (0, -0.08), (-0.14, 0)], 0.04, (1.0, 0.8, 0.36), (0, 0.4, 0), m=mat("#5b21b6"))
    return b


def build_unicorn():
    b = head(e=0.82)
    ear_pair(b, 0.72, 0.18, 0.36, 0.3, flat=0.5, inner=mat("#ffa4b6", sss=0.3), round_tip=0.3)
    gold = mat("#f5c84b", rough=0.22, metal=0.85)
    t = top_z(b, 0)
    horn = cone("horn", 0.14, 0.72, (0, -0.05, t - 0.14), rot=(-0.12, 0, 0), flat=1.0, tint=False, round_tip=0.06)
    paint(horn, gold)
    tw = horn.modifiers.new("twist", "SIMPLE_DEFORM")
    tw.deform_method = "TWIST"
    tw.angle = math.radians(220)
    tw.deform_axis = "Z"
    mane = ["#f9a8d4", "#c4b5fd", "#93c5fd", "#86efac", "#fde68a", "#fdba74"]
    for i, c in enumerate(mane):
        a = -0.1 - i * 0.28
        x = math.sin(a) * RX * 0.86
        z = top_z(b, x) - 0.02 - max(0, i - 2) * 0.08
        r = 0.24 - i * 0.012
        part(f"mane{i}", (r, r, r), (x, 0.25, z), m=mat(c, rough=0.45, sss=0.2), e=1.0)
    decal(b, "cheeks", "#fb7185", [(-0.55, -0.35, 0.14, 0.09), (0.55, -0.35, 0.14, 0.09)], alpha=0.45, soft=0.6)
    face_line(b, "mouth", [(-0.08, -0.36, 1), (0, -0.4, 1), (0.08, -0.36, 1)], 0.016, "#7a3a55")
    return b


def build_octopus():
    def dome(x, y, z):
        return (x, y, z * 1.12) if z > 0 else (x * 0.92, y * 0.92, z * 0.72)

    b = head(e=0.85, sx=0.98, sy=0.98, sz=1.0, shape=dome)
    decal(b, "spots", "#ffffff", [(-0.55, 0.45, 0.1, 0.1), (0.5, 0.55, 0.12, 0.12), (0.2, 0.85, 0.07, 0.07), (-0.25, 0.75, 0.06, 0.06), (0.75, 0.15, 0.08, 0.08)], front=False, alpha=0.4)
    face_line(b, "mouth", [(-0.08, -0.36, 1), (0, -0.41, 1), (0.08, -0.36, 1)], 0.016, "#6b1d40")
    for i in range(6):
        a = (i / 6) * math.pi * 2 + math.pi / 6
        x, y = math.sin(a) * 0.62, -math.cos(a) * 0.62
        out = Vector((x, y, 0)).normalized()
        pts = [(x, y, -0.45, 1.6), (x + out.x * 0.25, y + out.y * 0.25, -0.8, 1.2), (x + out.x * 0.55, y + out.y * 0.55, -0.95, 0.8), (x + out.x * 0.75, y + out.y * 0.75, -0.8, 0.5), (x + out.x * 0.68, y + out.y * 0.68, -0.66, 0.25)]
        tube(f"tent{i}", pts, 0.13)
    return b


def build_bee():
    b = head(e=0.82)
    shell(b, "stripes", masked("stripes", "#3b2a12", bands([(-0.4, -0.2), (-0.76, -0.58)], soft=0.05)))
    pearl = mat("#eef6ff", rough=0.12, coat=1.0, spec=0.8, sss=0.3)
    for sd in (-1, 1):
        lobe = [(math.cos(a) * 0.3, 0.42 + math.sin(a) * 0.44) for a in [i / 32 * math.pi * 2 for i in range(32)]]
        flat_shape(f"wing{sd}", lobe, 0.03, (sd * 0.42, 0.55, 0.5), (0.3, sd * 0.75, 0), m=pearl)
        x = sd * 0.3
        z = top_z(b, x) - 0.04
        paint(tube(f"ant{sd}", [(x, -0.1, z, 1), (x + sd * 0.08, -0.15, z + 0.25, 1), (x + sd * 0.22, -0.12, z + 0.42, 1)], 0.025, tint=False), mat("#2a1d0c"))
        part(f"antball{sd}", (0.075, 0.075, 0.075), (x + sd * 0.22, -0.12, z + 0.44), color="#2a1d0c", e=1)
    st = cone("stinger", 0.08, 0.25, (0, 1.0, -0.4), rot=(-math.pi / 2, 0, 0), flat=1, tint=False)
    paint(st, mat("#2a1d0c"))
    face_line(b, "mouth", [(-0.08, -0.36, 1), (0, -0.41, 1), (0.08, -0.36, 1)], 0.016, "#5a3d0c")
    return b


def build_alien():
    def bighead(x, y, z):
        k = 1 + 0.06 * z if z > 0 else 1 + 0.2 * z
        return x * k, y * k, z

    b = head(e=0.8, sx=0.98, sy=0.98, sz=1.04, shape=bighead)
    glow = mat("#d9f99d", emission="#a3e635")
    for sd in (-1, 1):
        x = sd * 0.36
        z = top_z(b, x) - 0.05
        tube(f"ant{sd}", [(x, 0, z, 1), (x + sd * 0.05, -0.02, z + 0.3, 1), (x + sd * 0.22, 0, z + 0.55, 0.8)], 0.035)
        part(f"orb{sd}", (0.1, 0.1, 0.1), (x + sd * 0.22, 0, z + 0.6), m=glow, e=1)
    face_line(b, "mouth", [(-0.06, -0.42, 1), (0, -0.45, 1), (0.06, -0.42, 1)], 0.014, "#365314")
    return b


def build_chick():
    b = head(e=0.84, sx=0.98, sy=0.98, sz=1.0)
    t = top_z(b, 0)
    for k in (-1, 0, 1):
        cone(f"tuft{k}", 0.07, 0.3 if k == 0 else 0.22, (k * 0.06, 0, t - 0.06), rot=(0, k * 0.5, 0), flat=0.6, round_tip=0.5)
    beak = cone("beak", 0.1, 0.14, on_face(b, 0, -0.2, -0.02), rot=(math.pi / 2, 0, 0), flat=0.6, tint=False)
    paint(beak, mat("#fb923c", rough=0.3))
    for sd in (-1, 1):
        part(f"wing{sd}", (0.14, 0.22, 0.3), (sd * 1.02, 0.0, -0.15), rot=(0, sd * 0.6, 0), e=0.85)
    decal(b, "cheeks", "#fb923c", [(-0.58, -0.32, 0.13, 0.08), (0.58, -0.32, 0.13, 0.08)], alpha=0.35, soft=0.6)

    # Half an eggshell up to a zigzag rim, built to it (a clean edge), low enough
    # that the chick shows above it.
    me = bpy.data.meshes.new("egg")
    bm = bmesh.new()
    segs, rings, teeth = 144, 24, 9
    ax, az, cz = RX * 1.06, 0.92, -0.22
    rows = []
    for i in range(rings + 1):
        row = []
        for j in range(segs):
            a = j / segs * math.pi * 2
            # The rim: zigzag (triangle wave) between −0.42 and −0.26.
            tri = abs(((a * teeth / math.pi) % 2) - 1)
            rim = -0.42 + 0.16 * tri
            t0 = math.asin(max(-1, min(1, (rim - cz) / az)))
            th = -math.pi / 2 + (t0 + math.pi / 2) * (i / rings)
            r = math.cos(th) * ax
            row.append(bm.verts.new((math.sin(a) * r, -math.cos(a) * r, cz + math.sin(th) * az)))
        rows.append(row)
    for i in range(rings):
        for j in range(segs):
            k = (j + 1) % segs
            bm.faces.new((rows[i][j], rows[i][k], rows[i + 1][k], rows[i + 1][j]))
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
    bm.to_mesh(me)
    bm.free()
    egg_o = bpy.data.objects.new("egg", me)
    link(egg_o, False)
    for p_ in me.polygons:
        p_.use_smooth = True
    so = egg_o.modifiers.new("solid", "SOLIDIFY")
    so.thickness = 0.05
    so.offset = 1
    paint(egg_o, mat("#f7f1e6", rough=0.55, coat=0.1))
    return b


def build_dog():
    b = head(e=0.82)
    brown = "#8b5a3c"
    for sd in (-1, 1):
        part(f"ear{sd}", (0.2, 0.12, 0.42), (sd * 1.0, -0.15, 0.2), color=brown, rot=(0, sd * -0.35, 0), e=0.9)
    decal(b, "patch", "#7a4a2e", [(0.4, -0.04, 0.24, 0.27)], soft=0.06)
    p = on_face(b, 0, -0.42)
    part("snout", (0.36, 0.22, 0.24), (0, p[1] + 0.1, -0.42), color="#f3e2c8", e=0.9)
    nose(b, -0.3, 0.13, h=0.09)
    for o in DETAIL:
        if o.name == "nose":
            o.location.y = p[1] - 0.09
    part("tongue", (0.07, 0.03, 0.08), (0, p[1] - 0.1, -0.6), color="#f4728e", e=0.9)
    face_line(b, "mouth", [(-0.09, -0.5, 1), (-0.045, -0.54, 1), (0, -0.47, 1), (0.045, -0.54, 1), (0.09, -0.5, 1)], 0.016, "#3a2420")
    for o in DETAIL:
        if o.name == "mouth":
            o.location.y -= 0.12
    tube("tail", [(0.4, 0.75, -0.5, 1.2), (0.75, 0.8, -0.3, 1.0), (0.85, 0.82, 0.1, 0.7)], 0.1)
    return b


def build_mushroom():
    # The cap is the tinted body; the face under it is cream.
    cap = blob("cap", (RX * 1.22, RX * 1.22, 0.62), (0, 0, 0.32), e=0.8, shape=lambda x, y, z: (x, y, z if z > 0 else z * 0.3))
    face = part("face", (RX * 0.88, RX * 0.88, 0.62), (0, 0, -0.3), m=mat("#fff3e0", sss=0.2), e=0.8)
    decal(cap, "spots", "#ffffff", [(0, 0.95, 0.16, 0.16), (-0.65, 0.65, 0.14, 0.14), (0.7, 0.62, 0.15, 0.15), (-1.05, 0.4, 0.09, 0.09), (1.08, 0.38, 0.1, 0.1), (0.35, 1.05, 0.08, 0.08)], front=False, soft=0.1)
    face_line(face, "mouth", [(-0.08, -0.4, 1), (0, -0.45, 1), (0.08, -0.4, 1)], 0.016, "#7a4a2a")
    decal(face, "cheeks", "#fb7185", [(-0.52, -0.3, 0.12, 0.08), (0.52, -0.3, 0.12, 0.08)], alpha=0.4, soft=0.6)
    return face


# ── Accessories (hats, glasses…) ─────────────────────────────────────────────
# Built on the plain head (Mochi's: the app's 2D head too), which only holds
# them out. Rendered in their own colours, one layer per angle; the app puts
# them over any character (glasses slide with the eyes).

EYE_X = math.sin(0.37) * math.cos(-0.12) * RX
EYE_Z = math.sin(-0.12) * RY


def ring_r(z):
    """The head's radius at height z (its superellipsoid)."""
    a = min(1.0, abs(z) / RY)
    return RX * (1 - a ** 2.7) ** (1 / 2.7)


def acc_mat(color, rough=0.45, coat=0.25, metal=0.0, sss=0.0):
    return mat(color, rough=rough, coat=coat, metal=metal, sss=sss)


def acc_part(name, size, loc, m, e=0.9, rot=(0, 0, 0), shape=None, seg=48):
    o = blob(name, size, loc, e=e, rot=rot, tint=False, shape=shape, seg=seg)
    paint(o, m)
    return o


def cut_below(o, z0):
    """Drop the vertices of `o` below its own height z0 (for caps that hug the head)."""
    bm = bmesh.new()
    bm.from_mesh(o.data)
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if v.co.z < z0], context="VERTS")
    bm.to_mesh(o.data)
    bm.free()
    return o


def thick(o, t=0.05, offset=1):
    so = o.modifiers.new("solid", "SOLIDIFY")
    so.thickness = t
    so.offset = offset
    return o


def skull(name, z0, m, grow=1.07, seg=96):
    """A cap hugging the head from height z0 up."""
    o = blob(name, (RX * grow, RX * grow, RY * grow), (0, 0, 0), e=2 / 2.7, tint=False, seg=seg)
    cut_below(o, z0)
    thick(o, 0.06)
    paint(o, m)
    smooth(o, 1)
    return o


def torus(name, R_, r, loc, m, rot=(0, 0, 0), sx=1.0, sy=1.0, seg=96, ring=24):
    me = bpy.data.meshes.new(name)
    bm = bmesh.new()
    rows = []
    for i in range(seg):
        a = i / seg * math.pi * 2
        row = []
        for j in range(ring):
            b = j / ring * math.pi * 2
            rr = R_ + r * math.cos(b)
            row.append(bm.verts.new((math.cos(a) * rr * sx, math.sin(a) * rr * sy, r * math.sin(b))))
        rows.append(row)
    for i in range(seg):
        for j in range(ring):
            bm.faces.new((rows[i][j], rows[(i + 1) % seg][j], rows[(i + 1) % seg][(j + 1) % ring], rows[i][(j + 1) % ring]))
    bm.to_mesh(me)
    bm.free()
    o = bpy.data.objects.new(name, me)
    o.location = loc
    o.rotation_euler = rot
    link(o, False)
    for p_ in me.polygons:
        p_.use_smooth = True
    paint(o, m)
    return o


def disc(name, r, h, loc, m, rot=(0, 0, 0), droop=0.0):
    """A hat brim: a flat rounded disc, its rim dropping by `droop`."""
    o = blob(name, (r, r, h), loc, e=0.35, rot=rot, tint=False, seg=96,
             shape=lambda x, y, z: (x, y, z - droop / h * (x * x + y * y) ** 1.5 if h else z))
    paint(o, m)
    return o


def pompom(name, r, loc, color):
    def fuzz(x, y, z):
        n = 1 + 0.06 * math.sin(x * 23 + y * 17) * math.sin(z * 19 + x * 11)
        return x * n, y * n, z * n

    return acc_part(name, (r, r, r), loc, acc_mat(color, rough=0.95, coat=0.0, sss=0.2), e=1.0, shape=fuzz, seg=64)


def tilt(objs, ang, pivot=(0, 0, RY)):
    """Lean the pieces forward (+) about a point on top of the head: seen a bit from above."""
    from mathutils import Matrix

    # Only a little: more and the head pokes through the hat.
    ang *= 0.25
    M = Matrix.Translation(pivot) @ Matrix.Rotation(ang, 4, "X") @ Matrix.Translation([-v for v in pivot])
    for o in objs:
        o.matrix_basis = M @ o.matrix_basis
    return objs


def acc_cap():
    red, white = acc_mat("#e5383b", rough=0.6, coat=0.1), acc_mat("#fbfbf8", rough=0.5)
    c = skull("cap", 0.36, red)
    v = disc("visor", 0.7, 0.06, (0, -1.05, 0.42), acc_mat("#b5171c", rough=0.55, coat=0.1), rot=(0.32, 0, 0), droop=0.1)
    v.scale = (1.0, 0.8, 1.0)
    b = acc_part("button", (0.08, 0.08, 0.05), (0, 0, RY * 1.07 + 0.02), red, e=1)
    zl = 0.66
    logo = acc_part("logo", (0.17, 0.03, 0.15), (0, -ring_r(zl) * 1.07 - 0.04, zl), white, e=1.0, rot=(-0.5, 0, 0))
    return tilt([c, v, b, logo], 0.2)


def acc_beanie():
    teal, cream = acc_mat("#2a9d8f", rough=0.85, coat=0.0, sss=0.1), "#f6efe2"
    c = skull("beanie", 0.22, teal, grow=1.08)
    # Knit ribs: a bumpy fold.
    fold = torus("fold", ring_r(0.28) * 1.12, 0.11, (0, 0, 0.28), teal)
    pompom("pom", 0.24, (0, 0, RY * 1.08 + 0.18), cream)
    return tilt([c, fold] + [o for o in DETAIL if o.name.startswith("pom")], 0.1)


def acc_crown():
    gold = acc_mat("#f4c542", rough=0.22, coat=0.4, metal=0.9)
    me = bpy.data.meshes.new("crown")
    bm = bmesh.new()
    segs, z0, R0 = 160, 0.72, ring_r(0.74) * 1.06
    lo, hi = [], []
    for j in range(segs):
        a = j / segs * math.pi * 2
        spike = max(0.0, math.cos(a * 5)) ** 3
        r = R0 * (1 + 0.03 * spike)
        lo.append(bm.verts.new((math.sin(a) * r, -math.cos(a) * r, z0)))
        hi.append(bm.verts.new((math.sin(a) * r * 1.06, -math.cos(a) * r * 1.06, z0 + 0.2 + 0.3 * spike)))
    for j in range(segs):
        k = (j + 1) % segs
        bm.faces.new((lo[j], lo[k], hi[k], hi[j]))
    bm.to_mesh(me)
    bm.free()
    o = bpy.data.objects.new("crown", me)
    link(o, False)
    for p_ in me.polygons:
        p_.use_smooth = True
    thick(o, 0.05)
    paint(o, gold)
    objs = [o]
    for j in range(5):
        a = j / 5 * math.pi * 2
        r = R0 * 1.06
        objs.append(acc_part(f"tipball{j}", (0.07, 0.07, 0.07), (math.sin(a) * r * 1.02, -math.cos(a) * r * 1.02, z0 + 0.53), gold, e=1))
    for j, col in enumerate(["#e63946", "#3a86ff", "#e63946", "#2ec4b6", "#3a86ff"]):
        a = (j + 0.5) / 5 * math.pi * 2
        r = R0 * 1.05
        objs.append(acc_part(f"gem{j}", (0.07, 0.04, 0.08), (math.sin(a) * r * 1.03, -math.cos(a) * r * 1.03, z0 + 0.11), acc_mat(col, rough=0.08, coat=1.0), e=0.8, rot=(0, 0, a)))
    return tilt(objs, 0.18)


def acc_party():
    pink, yellow = "#ff5d8f", "#ffd166"
    c = cone("party", 0.6, 1.3, (0.05, 0, RY - 0.16), rot=(0, 0.2, 0), flat=1.0, tint=False, round_tip=0.05)
    paint(c, masked("partystripe", yellow, bands([(0.12, 0.24), (0.42, 0.54), (0.72, 0.84)], soft=0.01)))
    base = cone("partybase", 0.6, 1.3, (0.05, 0, RY - 0.16), rot=(0, 0.2, 0), flat=1.0, tint=False, round_tip=0.05)
    base.scale = (0.995, 0.995, 0.995)
    paint(base, acc_mat(pink, rough=0.5))
    top = c.matrix_world @ Vector((0, 0, 1.0))
    bpy.context.view_layer.update()
    top = (0.05 + math.sin(0.2) * 1.3, 0, RY - 0.16 + math.cos(0.2) * 1.3)
    pompom("pom", 0.17, top, "#fff4d6")
    return tilt([c, base] + [o for o in DETAIL if o.name.startswith("pom")], 0.1)


def acc_santa():
    red, white = acc_mat("#d62839", rough=0.85, coat=0.0, sss=0.1), "#fbfbf8"
    c = skull("santa", 0.3, red, grow=1.08)
    t = tube("santatip", [(0, 0.05, RY * 1.0, 3.4), (0.2, 0.15, RY * 1.0 + 0.4, 2.5), (0.6, 0.2, RY + 0.45, 1.5), (0.95, 0.15, RY + 0.18, 0.6)], 0.14, tint=False)
    paint(t, red)
    fur = torus("fur", ring_r(0.32) * 1.13, 0.12, (0, 0, 0.32), acc_mat(white, rough=0.95, coat=0.0, sss=0.25))
    pompom("pom", 0.17, (1.0, 0.15, RY + 0.12), white)
    return tilt([c, t, fur] + [o for o in DETAIL if o.name.startswith("pom")], 0.1)


def acc_witch():
    purple, band = acc_mat("#3b2a5c", rough=0.7, coat=0.1), acc_mat("#9b5de5", rough=0.5)
    zb = 0.8
    brim = disc("brim", 1.55, 0.05, (0, 0, zb), purple, droop=0.08)
    c = cone("witch", 0.78, 1.3, (0, 0, zb - 0.05), rot=(0.0, -0.2, 0), flat=1.0, tint=False, round_tip=0.04)
    paint(c, purple)
    b = torus("band", 0.74, 0.07, (0, 0, zb + 0.1), band)
    buckle = acc_part("buckle", (0.15, 0.03, 0.1), (0, -0.8, zb + 0.1), acc_mat("#f4c542", rough=0.25, metal=0.9), e=0.4)
    return tilt([brim, c, b, buckle], 0.2)


def acc_tophat():
    black, band = acc_mat("#1c1c24", rough=0.35, coat=0.5), acc_mat("#c1121f", rough=0.5)
    zb = 0.8
    brim = disc("brim", 1.2, 0.05, (0, 0, zb), black, droop=0.04)
    tube_ = acc_part("tophat", (0.74, 0.74, 0.46), (0, 0, zb + 0.44), black, e=0.25, seg=96)
    b = acc_part("hatband", (0.755, 0.755, 0.09), (0, 0, zb + 0.12), band, e=0.25, seg=96)
    return tilt([brim, tube_, b], 0.2)


def acc_straw():
    straw, ribbon = acc_mat("#e9c46a", rough=0.8, coat=0.05), acc_mat("#e76f51", rough=0.5)
    zb = 0.8
    brim = disc("brim", 1.6, 0.05, (0, 0, zb), straw, droop=0.14)
    top = acc_part("strawtop", (0.8, 0.8, 0.4), (0, 0, zb + 0.08), straw, e=0.55, seg=96)
    b = acc_part("ribbon", (0.81, 0.81, 0.1), (0, 0, zb + 0.06), ribbon, e=0.4, seg=96)
    return tilt([brim, top, b], 0.22)


def acc_beret():
    red = acc_mat("#9d0208", rough=0.85, coat=0.0, sss=0.1)
    b = acc_part("beret", (1.1, 1.1, 0.26), (0.12, 0.05, RY + 0.02), red, e=0.75, rot=(0, 0.3, 0), seg=96)
    stem = acc_part("stem", (0.04, 0.04, 0.07), (0.2, 0.05, RY + 0.3), red, e=1)
    return tilt([b, stem], 0.12)


def acc_bunny():
    white, pink = acc_mat("#fbfbf8", rough=0.8, coat=0.0, sss=0.25), acc_mat("#ffa4b6", rough=0.6, sss=0.3)
    band = torus("band", ring_r(0.55) * 1.04, 0.04, (0, 0.05, 0.62), acc_mat("#ff8fab", rough=0.4), rot=(math.pi / 2, 0, 0), sx=1.0, sy=0.62)
    objs = [band]
    for sd in (-1, 1):
        # Long and rounded; the right one bends over a little.
        bend = (lambda x, y, z: (x + 0.18 * max(0.0, z) ** 2, y, z)) if sd > 0 else None
        e = acc_part(f"bear{sd}", (0.22, 0.11, 0.62), (sd * 0.36, 0, RY + 0.5), white, e=1.0, rot=(0, sd * 0.24, 0), shape=bend)
        i = acc_part(f"bin{sd}", (0.12, 0.05, 0.46), (sd * 0.36 - sd * 0.0, -0.08, RY + 0.52), pink, e=1.0, rot=(0, sd * 0.24, 0), shape=bend)
        objs += [e, i]
    return tilt(objs, 0.05)


def acc_headphones():
    dark, mint, cush = acc_mat("#2b2d42", rough=0.35, coat=0.4), acc_mat("#80ffdb", rough=0.4), acc_mat("#3d405b", rough=0.9, coat=0.0)
    band = tube("hpband", [(-1.08, 0, 0.25, 1), (-0.9, 0, 0.85, 1), (0, 0, RY + 0.2, 1), (0.9, 0, 0.85, 1), (1.08, 0, 0.25, 1)], 0.07, tint=False)
    paint(band, dark)
    objs = [band]
    for sd in (-1, 1):
        objs.append(acc_part(f"cup{sd}", (0.18, 0.34, 0.38), (sd * 1.16, 0, 0.05), dark, e=0.6))
        objs.append(acc_part(f"cush{sd}", (0.1, 0.3, 0.34), (sd * 1.04, 0, 0.05), cush, e=0.7))
        objs.append(acc_part(f"ring{sd}", (0.05, 0.22, 0.25), (sd * 1.33, 0, 0.05), mint, e=0.6))
    return objs


def acc_bow():
    pink = acc_mat("#ff5c8a", rough=0.45, coat=0.3)
    c = (0.58, -0.35, 0.86)
    objs = []
    for sd in (-1, 1):
        objs.append(acc_part(f"lobe{sd}", (0.36, 0.14, 0.24), (c[0] + sd * 0.32, c[1], c[2] + sd * 0.1), pink, e=0.7, rot=(0, -sd * 0.45 - 0.4, 0)))
    objs.append(acc_part("knot", (0.13, 0.15, 0.13), c, pink, e=0.8))
    return objs


def acc_flowers():
    petals = ["#ff8fab", "#ffd6a5", "#cdb4db", "#fdffb6", "#a0c4ff"]
    leaf = acc_mat("#52b788", rough=0.5)
    objs = []
    n = len(petals)
    for k, col in enumerate(petals):
        a = -1.3 + k * 2.6 / (n - 1)
        z = 0.72 + 0.05 * math.cos(a * 1.2)
        r = ring_r(z) * 1.06
        x, y = math.sin(a) * r, -math.cos(a) * r
        pm = acc_mat(col, rough=0.55, sss=0.2)
        for p in range(5):
            b = p / 5 * math.pi * 2
            objs.append(acc_part(f"pet{k}{p}", (0.17, 0.07, 0.17), (x + math.cos(b) * 0.17 * math.cos(a), y - 0.02 + math.cos(b) * 0.17 * math.sin(a), z + 0.1 + math.sin(b) * 0.17), pm, e=1.0, rot=(0, 0, a)))
        objs.append(acc_part(f"ctr{k}", (0.1, 0.07, 0.1), (x - 0.07 * math.sin(a), y - 0.07 * math.cos(a), z + 0.1), acc_mat("#ffb703", rough=0.5), e=1.0, rot=(0, 0, a)))
        objs.append(acc_part(f"leaf{k}", (0.13, 0.04, 0.06), (x + 0.2 * math.cos(a), y + 0.2 * math.sin(a), z - 0.02), leaf, e=0.9, rot=(0, -0.4, a)))
    return objs


def glasses(kind):
    frame = {"round": "#3c2a21", "sun": "#111114", "heart": "#ff4d6d"}[kind]
    fm = acc_mat(frame, rough=0.3, coat=0.6)
    objs = []
    y0 = -RX - 0.08
    for sd in (-1, 1):
        x = sd * EYE_X
        if kind == "round":
            objs.append(torus(f"rim{sd}", 0.25, 0.035, (x, y0 + 0.06, EYE_Z), fm, rot=(math.pi / 2, 0, sd * 0.3)))
            lens = acc_part(f"lens{sd}", (0.25, 0.01, 0.25), (x, y0 + 0.07, EYE_Z), mat("#dff3ff", rough=0.05, glass=True), e=1.0, rot=(0, 0, sd * 0.3))
            objs.append(lens)
        elif kind == "sun":
            objs.append(acc_part(f"lens{sd}", (0.3, 0.05, 0.23), (x, y0 + 0.08, EYE_Z), acc_mat("#14141c", rough=0.08, coat=1.0), e=0.55, rot=(0, 0, sd * 0.3)))
        else:
            heart = [(0, -0.2)] + [(0.3 * math.sin(t) ** 3, 0.24 * math.cos(t) - 0.1 * math.cos(2 * t) - 0.04 * math.cos(3 * t) - 0.015 * math.cos(4 * t)) for t in [i / 40 * math.pi * 2 for i in range(40)]]
            objs.append(flat_shape(f"heart{sd}", heart[1:], 0.06, (x, y0 + 0.08, EYE_Z), (0, 0, sd * 0.3), m=acc_mat("#ff4d6d", rough=0.2, coat=1.0)))
    objs.append(tube("bridge", [(-EYE_X + 0.24, y0 + 0.12, EYE_Z + 0.04, 1), (0, y0 + 0.04, EYE_Z + 0.08, 1), (EYE_X - 0.24, y0 + 0.12, EYE_Z + 0.04, 1)], 0.028, tint=False))
    paint(objs[-1], fm)
    for sd in (-1, 1):
        t = tube(f"arm{sd}", [(sd * (EYE_X + 0.26), y0 + 0.2, EYE_Z + 0.04, 1), (sd * (RX * 0.95), -0.3, EYE_Z + 0.08, 1), (sd * RX * 1.02, 0.2, EYE_Z + 0.08, 1)], 0.025, tint=False)
        paint(t, fm)
        objs.append(t)
    return objs


def acc_scarf():
    red, white = "#e63946", "#f1faee"
    z = -0.68
    s_ = torus("scarf", ring_r(z) * 1.08, 0.15, (0, 0, z), masked("scarfstripe", white, lambda nt, xyz: _ramp(nt, _math(nt, "SINE", _math(nt, "MULTIPLY", _math(nt, "ARCTAN2", xyz[0], xyz[1]), 8)), -0.2, 0.2)))
    base = torus("scarfbase", ring_r(z) * 1.08, 0.148, (0, 0, z), acc_mat(red, rough=0.9, coat=0.0, sss=0.1))
    tail = acc_part("scarftail", (0.17, 0.08, 0.3), (0.48, -ring_r(z) * 0.98, z - 0.22), acc_mat(red, rough=0.9, coat=0.0), e=0.6, rot=(0.15, 0, 0.3))
    return [s_, base, tail]


def acc_bowtie():
    navy = acc_mat("#2b4acb", rough=0.35, coat=0.5)
    z = -0.76
    y = -ring_r(z) - 0.07
    objs = []
    for sd in (-1, 1):
        objs.append(acc_part(f"tie{sd}", (0.27, 0.08, 0.17), (sd * 0.23, y, z), navy, e=0.6, rot=(0, sd * 0.22, sd * 0.15)))
    objs.append(acc_part("tieknot", (0.08, 0.09, 0.09), (0, y - 0.04, z), navy, e=0.8))
    return objs


ACCESSORIES = {
    "baseballCap": acc_cap, "beanie": acc_beanie, "crown": acc_crown, "partyHat": acc_party,
    "santaHat": acc_santa, "witchHat": acc_witch, "silkHat": acc_tophat, "sunHat": acc_straw,
    "beret": acc_beret, "bunnyEars": acc_bunny, "headphones": acc_headphones, "bow": acc_bow,
    "flowerCrown": acc_flowers, "roundGlasses": lambda: glasses("round"), "sunglasses": lambda: glasses("sun"),
    "heartGlasses": lambda: glasses("heart"), "scarf": acc_scarf, "bowtie": acc_bowtie,
}


SPECIES = {
    "mochi": build_mochi, "cat": build_cat, "fox": build_fox, "robot": build_robot, "ghost": build_ghost,
    "slime": build_slime, "owl": build_owl, "bunny": build_bunny, "bear": build_bear, "panda": build_panda,
    "penguin": build_penguin, "frog": build_frog, "dragon": build_dragon, "unicorn": build_unicorn,
    "octopus": build_octopus, "bee": build_bee, "alien": build_alien, "chick": build_chick, "dog": build_dog,
    "mushroom": build_mushroom,
}

PREVIEW_COLORS = {
    "mochi": "#f4f4f5", "cat": "#9ca3af", "fox": "#fb923c", "robot": "#94a3b8", "ghost": "#f8fafc", "slime": "#4ade80",
    "owl": "#a47148", "bunny": "#f9d3e2", "bear": "#a0714f", "panda": "#f5f5f4", "penguin": "#334155", "frog": "#65a30d",
    "dragon": "#7c3aed", "unicorn": "#fbcfe8", "octopus": "#f472b6", "bee": "#facc15", "alien": "#a3e635",
    "chick": "#fde047", "dog": "#d4a373", "mushroom": "#ef4444",
}

# The face: drawn with the eyes when the head looks up or down (named objects).
FACE = {
    "cat": ["muzzle", "nose", "mouth", "wh"], "fox": ["muzzle", "nose", "mouth"], "robot": ["led"],
    "ghost": ["mouth"], "owl": ["discs", "beak"], "bunny": ["muzzle", "nose", "mouth", "teeth"],
    "bear": ["snout", "nose", "mouth"], "panda": ["patches", "nose", "mouth"], "penguin": ["facewhite", "beak"],
    "frog": ["smile", "nostril"], "dragon": ["nostril", "mouth", "fang"], "unicorn": ["cheeks", "mouth"],
    "octopus": ["mouth"], "bee": ["mouth"], "alien": ["mouth"], "chick": ["beak", "cheeks"],
    "dog": ["patch", "snout", "nose", "tongue", "mouth"], "mushroom": ["mouth", "cheeks"],
}
# The face rendered at these looks (the app shifts between them with the eyes).
LOOKS = [round(-0.6 + 0.1 * i, 2) for i in range(13)]
# Parts the app moves: (objects, animation, pivot — a point or "obj:<name>").
GROUPS = {
    "cat": [(["tail"], "wag", (0.35, 0.7, -0.6))],
    "fox": [(["tail", "tailtip"], "wag", (0.45, 0.65, -0.55))],
    "dog": [(["tail"], "wag", (0.4, 0.75, -0.5)), (["ear-1"], "earL", (-0.95, -0.15, 0.5)), (["ear1"], "earR", (0.95, -0.15, 0.5))],
    "dragon": [(["tail", "spade"], "wag", (0.4, 0.7, -0.6)), (["wing-1"], "flapL", "obj:wing-1"), (["wing1"], "flapR", "obj:wing1")],
    "owl": [(["wing-1"], "flapL", (-0.9, 0.1, 0.25)), (["wing1"], "flapR", (0.9, 0.1, 0.25))],
    "penguin": [(["flipper-1"], "flapL", (-0.92, 0.05, 0.2)), (["flipper1"], "flapR", (0.92, 0.05, 0.2))],
    "chick": [(["wing-1"], "flapL", (-0.98, 0.0, 0.05)), (["wing1"], "flapR", (0.98, 0.0, 0.05))],
    "bee": [(["wing-1"], "buzzL", "obj:wing-1"), (["wing1"], "buzzR", "obj:wing1")],
    "bunny": [(["ear-1", "inner-1"], "earL", "obj:ear-1"), (["ear1", "inner1"], "earR", "obj:ear1")],
    "octopus": [([f"tent{i}" for i in range(6)], "wave", (0.0, 0.0, -0.45))],
}
# Lights the app makes blink: (object, colour, glow radius × R).
BLINK = {"robot": [("bulb", "#f87171", 0.26)], "alien": [("orb-1", "#bef264", 0.24), ("orb1", "#bef264", 0.24)]}

# Where the app draws the eyes (lifted for the frog), for the stand-ins in previews.
EYE_LIFT = {"frog": 0.74, "mushroom": -0.06}
EYE_SCALE = {"owl": 1.18, "alien": 1.38, "robot": 0.92, "panda": 0.92, "chick": 0.92}
# How much the body turns with the head (the app's faceYaw: a box turns less).
FACE_YAW = {"robot": 0.55, "ghost": 0.85, "slime": 0.85}
EYE_INK = {"panda": "#fafafc", "robot": "#5eead4"}


# ── Rendering ────────────────────────────────────────────────────────────────


def invisible():
    m = bpy.data.materials.get("invisible")
    if m:
        return m
    m = bpy.data.materials.new("invisible")
    m.use_nodes = True
    if hasattr(m, "surface_render_method"):
        m.surface_render_method = "BLENDED"
    nt = m.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    tr = nt.nodes.new("ShaderNodeBsdfTransparent")
    nt.links.new(tr.outputs[0], out.inputs[0])
    return m


HOLD = {}


def holdout_like(m):
    """The holdout version of a detail's material: a decal holds out only where
    it paints (its mask), a solid part everywhere."""
    if m is None:
        return holdout()
    mix = [n for n in m.node_tree.nodes if n.type == "MIX_SHADER"]
    if not mix:
        return holdout()
    if m.name not in HOLD:
        h = m.copy()
        h.name = m.name + "_hold"
        nt = h.node_tree
        mx = [n for n in nt.nodes if n.type == "MIX_SHADER"][0]
        ho = nt.nodes.new("ShaderNodeHoldout")
        nt.links.new(ho.outputs[0], mx.inputs[2])
        HOLD[m.name] = h
    return HOLD[m.name]


def base(o):
    return o.name.split(".")[0]


def named(names):
    return [o for o in TINT + DETAIL if any(base(o) == n or (n in ("wh", "nostril") and base(o).startswith(n)) for n in names)]


def render_layer(kind, path, show, hidden):
    """One pass of the objects in `show`; `hidden` are not there at all, the
    rest only hide what is behind them (holdout)."""
    for o in TINT:
        if o in hidden:
            set_mat(o, invisible())
        elif o in show and kind != "detail":
            set_mat(o, white_body() if kind == "tint" else gloss_body())
        else:
            set_mat(o, holdout())
    for o in DETAIL:
        if o in hidden or kind != "detail":
            set_mat(o, invisible())
        elif o in show:
            set_mat(o, OWN.get(o.name))
        else:
            set_mat(o, holdout_like(OWN.get(o.name)))
    sc = bpy.context.scene
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)


def half_size(o):
    vs = [v.co for v in o.data.vertices]
    return tuple(max(abs(v[k]) for v in vs) or 1.0 for k in range(3))


ORIG = {}


def save_face(objs):
    for o in objs:
        d = {"loc": o.location.copy(), "rot": o.rotation_euler.copy()}
        if o.type == "CURVE":
            d["pts"] = [[p.co.copy() for p in sp.points] for sp in o.data.splines]
        ORIG[o.name] = d


def set_look(objs, body, delta):
    """Turn the face `delta` up (+) or down (−) over the body, as the app's eyes
    do: on the body's own ellipsoid, each piece kept at its height over it."""
    from mathutils import Euler, Matrix

    c = body.location
    ax, ay, az = (v * s for v, s in zip(half_size(body), body.scale))
    cs, sn = math.cos(delta), math.sin(delta)

    def move(x, y, z):
        u, v, w = (x - c.x) / ax, (y - c.y) / ay, (z - c.z) / az
        w2 = -v * sn + w * cs
        z2 = c.z + w2 * az
        off = body_surface_y(body, x, z) - y
        return x, body_surface_y(body, x, z2) - off, z2

    turn = Matrix.Rotation(-delta, 3, "X")
    for o in objs:
        d = ORIG[o.name]
        m = OWN.get(o.name)
        look = m.node_tree.nodes.get("look") if m and m.node_tree else None
        if look:
            # A decal: turn its mask over the shell, not the shell.
            hx, hy, hz = half_size(o)
            look.inputs["Scale"].default_value = (1 / hx, 1 / hy, 1 / hz)
            look.inputs["Rotation"].default_value = (delta, 0, 0)
            m.node_tree.nodes["unlook"].inputs["Scale"].default_value = (hx, hy, hz)
            continue
        if o.type == "CURVE":
            for sp, pts in zip(o.data.splines, d["pts"]):
                for p, q in zip(sp.points, pts):
                    x, y, z = move(q.x + d["loc"].x, q.y + d["loc"].y, q.z + d["loc"].z)
                    p.co = (x - d["loc"].x, y - d["loc"].y, z - d["loc"].z, q.w)
            continue
        o.location = Vector(move(*d["loc"]))
        o.rotation_euler = (turn @ d["rot"].to_matrix()).to_euler()
    bpy.context.view_layer.update()


def project(p, yaw):
    """Where a point of the model is in the cell (0…1 across, 0…1 down) at `yaw`."""
    a = yaw
    x = p[0] * math.cos(a) - p[1] * math.sin(a)
    return [round(x / SPAN + 0.5, 4), round(0.5 - p[2] / SPAN, 4)]


def add_preview_eyes(body, name):
    """Stand-ins for the eyes the app draws live, only to judge the look."""
    ink = principled("pveye" + name, hexc(EYE_INK.get(name, "#1a1412")), rough=0.08, spec=1, coat=1, emission=hexc(EYE_INK[name]) if name in EYE_INK else None)
    k = EYE_SCALE.get(name, 1.0)
    pitch = -0.12 + EYE_LIFT.get(name, 0.0)
    for sd in (-1, 1):
        x = math.sin(sd * 0.37) * math.cos(pitch) * RX
        z = math.sin(pitch) * RY
        y = body_surface_y(body, x, z)
        o = blob(f"pveye{sd}", (0.125 * k, 0.04, 0.135 * k), (x, y + 0.02, z), e=0.95, rot=(0, 0, sd * 0.37), tint=False)
        paint(o, ink)


def preview(path):
    """One beauty render (body in its own colour) to judge the look."""
    for o in DETAIL:
        set_mat(o, OWN[o.name])
    sc = bpy.context.scene
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)


def main_acc(a):
    """Each accessory on the plain head: its own colours, the head held out."""
    yaws = a["yaws"] or YAWS
    for name in a["acc"]:
        reset()
        TINT.clear()
        DETAIL.clear()
        OWN.clear()
        SHELLS[0] = 0
        HOLD.clear()
        sc = bpy.context.scene
        sc.render.resolution_x = sc.render.resolution_y = a["size"]
        CURRENT[0] = "mochi"
        body = build_mochi()
        ACCESSORIES[name]()
        r = root()
        if a["preview"]:
            add_preview_eyes(body, "mochi")
        for k, yaw in enumerate(yaws):
            r.rotation_euler = (0, 0, yaw)
            if a["preview"]:
                set_mat(body, mat("#f4f4f5", sss=0.15))
                preview(os.path.join(a["out"], f"acc-{name}_beauty_{k:02d}.png"))
            else:
                render_layer("detail", os.path.join(a["out"], f"acc-{name}_{k:02d}.png"), set(DETAIL), set())
        print(f"[mascots3d] accessory {name}: {len(yaws)} angles", flush=True)


def main():
    a = args()
    os.makedirs(a["out"], exist_ok=True)
    if a.get("acc"):
        main_acc(a)
        return
    names = a["only"] or list(SPECIES)
    for name in names:
        reset()
        TINT.clear()
        DETAIL.clear()
        OWN.clear()
        SHELLS[0] = 0
        HOLD.clear()
        sc = bpy.context.scene
        sc.render.resolution_x = sc.render.resolution_y = a["size"]
        CURRENT[0] = name
        body = SPECIES[name]()
        # Body tint for the preview: its default colour.
        color = PREVIEW_COLORS.get(name, "#f4f4f5")
        yaws = a["yaws"] or YAWS
        r = root()
        if a["preview"]:
            add_preview_eyes(body, name)
        fy = FACE_YAW.get(name, 1.0)
        if a["preview"]:
            for yaw in yaws:
                r.rotation_euler = (0, 0, yaw * fy)
                for o in TINT:
                    set_mat(o, mat(color, sss=0.15))
                preview(os.path.join(a["out"], f"{name}_beauty_{yaws.index(yaw):02d}.png"))
            print(f"[mascots3d] {name}: preview", flush=True)
            continue

        face = named(FACE.get(name, []))
        groups = [(named(objs), anim, piv) for objs, anim, piv in GROUPS.get(name, [])]
        moving = [o for g in groups for o in g[0]]
        everything = set(TINT + DETAIL)
        still = everything - set(face) - set(moving)

        def at(spec):
            if isinstance(spec, str):
                o = bpy.data.objects[spec.split(":", 1)[1]]
                return tuple(o.location)
            return spec

        meta = {
            "looks": LOOKS if face else [],
            "groups": [{"anim": anim, "pivot": [project(at(piv), y * fy) for y in yaws]} for _objs, anim, piv in groups],
            "blink": [{"color": col, "r": rad, "pts": [project(tuple(bpy.data.objects[ob].location), y * fy) for y in yaws]} for ob, col, rad in BLINK.get(name, [])],
        }
        with open(os.path.join(a["out"], f"{name}.json"), "w") as f:
            json.dump(meta, f)

        for yaw in [] if a.get("face_only") else yaws:
            r.rotation_euler = (0, 0, yaw * fy)
            tag = f"{yaws.index(yaw):02d}"
            for kind in ("tint", "gloss", "detail"):
                render_layer(kind, os.path.join(a["out"], f"{name}_{kind}_{tag}.png"), still, set(face) | set(moving))
            for gi, (objs, _anim, _piv) in enumerate(groups):
                others = set(moving) - set(objs)
                for kind in ("tint", "gloss", "detail"):
                    render_layer(kind, os.path.join(a["out"], f"{name}_g{gi}{kind}_{tag}.png"), set(objs), others)
        if face:
            save_face(face)
            for li, look in enumerate(LOOKS):
                r.rotation_euler = (0, 0, 0)
                set_look(face, body, look)
                for yaw in yaws:
                    r.rotation_euler = (0, 0, yaw * fy)
                    render_layer("detail", os.path.join(a["out"], f"{name}_face{li}_{yaws.index(yaw):02d}.png"), set(face), set(moving))
        print(f"[mascots3d] {name}: {len(yaws)} angles, {len(groups)} moving parts, face {'yes' if face else 'no'}", flush=True)



if __name__ == "__main__":
    main()
