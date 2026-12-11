#!/usr/bin/env python3
"""Turn generic stand-in models (flat-coloured glb files, made with Modeler)
into Luau data a plugin's generators draw as pieces.

    scripts/art-to-luau.py art/city builtin/city/lib/art

Each `NAME.glb` in the source folder becomes `NAME.luau`:

    return { name, min, max, parts = { { color = "#rrggbb", points = {x, y, z, ...} } } }

`points` is a triangle list (three points a triangle, counter-clockwise seen
from outside) in the model's own frame: meters, Y up. Colours are the
materials' base colours in sRGB; textures are not read. Run it again after
changing a model; never edit the output by hand.
"""
import json
import math
import struct
import sys
from pathlib import Path

COMPONENTS = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}
FORMATS = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}


def read_glb(path):
    data = path.read_bytes()
    magic, _version, _length = struct.unpack_from("<III", data, 0)
    if magic != 0x46546C67:
        raise SystemExit(f"{path}: not a glb file")
    offset, doc, blob = 12, None, b""
    while offset < len(data):
        size, kind = struct.unpack_from("<II", data, offset)
        chunk = data[offset + 8 : offset + 8 + size]
        if kind == 0x4E4F534A:
            doc = json.loads(chunk)
        elif kind == 0x004E4942:
            blob = chunk
        offset += 8 + size
    return doc, blob


def accessor(doc, blob, index):
    a = doc["accessors"][index]
    view = doc["bufferViews"][a["bufferView"]]
    fmt = FORMATS[a["componentType"]]
    n = COMPONENTS[a["type"]]
    size = struct.calcsize("<" + fmt)
    stride = view.get("byteStride") or size * n
    start = view.get("byteOffset", 0) + a.get("byteOffset", 0)
    out = []
    for i in range(a["count"]):
        values = struct.unpack_from("<" + fmt * n, blob, start + i * stride)
        out.append(values if n > 1 else values[0])
    return out


def multiply(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(4)) for j in range(4)] for i in range(4)]


def local_matrix(node):
    if "matrix" in node:
        m = node["matrix"]
        return [[m[c * 4 + r] for c in range(4)] for r in range(4)]
    tx, ty, tz = node.get("translation", [0, 0, 0])
    x, y, z, w = node.get("rotation", [0, 0, 0, 1])
    sx, sy, sz = node.get("scale", [1, 1, 1])
    r = [
        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
    ]
    return [
        [r[0][0] * sx, r[0][1] * sy, r[0][2] * sz, tx],
        [r[1][0] * sx, r[1][1] * sy, r[1][2] * sz, ty],
        [r[2][0] * sx, r[2][1] * sy, r[2][2] * sz, tz],
        [0, 0, 0, 1],
    ]


def apply(m, p):
    return [sum(m[i][j] * p[j] for j in range(3)) + m[i][3] for i in range(3)]


def det3(m):
    return (
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    )


def srgb(c):
    c = max(0.0, min(1.0, c))
    s = c * 12.92 if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055
    return round(s * 255)


def colour(doc, material):
    if material is None:
        return "#b0b0b0"
    pbr = doc["materials"][material].get("pbrMetallicRoughness", {})
    r, g, b = pbr.get("baseColorFactor", [0.7, 0.7, 0.7, 1])[:3]
    return "#%02x%02x%02x" % (srgb(r), srgb(g), srgb(b))


def convert(path):
    doc, blob = read_glb(path)
    parts = {}
    scene = doc["scenes"][doc.get("scene", 0)]

    def visit(index, parent):
        node = doc["nodes"][index]
        m = multiply(parent, local_matrix(node))
        if "mesh" in node:
            flip = det3(m) < 0
            for prim in doc["meshes"][node["mesh"]]["primitives"]:
                if prim.get("mode", 4) != 4:
                    continue
                pos = [apply(m, p) for p in accessor(doc, blob, prim["attributes"]["POSITION"])]
                idx = accessor(doc, blob, prim["indices"]) if "indices" in prim else list(range(len(pos)))
                out = parts.setdefault(colour(doc, prim.get("material")), [])
                for t in range(0, len(idx) - 2, 3):
                    a, b, c = idx[t], idx[t + 1], idx[t + 2]
                    if flip:
                        b, c = c, b
                    out.append((pos[a], pos[b], pos[c]))
        for child in node.get("children", []):
            visit(child, m)

    identity = [[1 if i == j else 0 for j in range(4)] for i in range(4)]
    for root in scene["nodes"]:
        visit(root, identity)
    points = [p for tris in parts.values() for t in tris for p in t]
    lo = [min(p[i] for p in points) for i in range(3)]
    hi = [max(p[i] for p in points) for i in range(3)]
    return parts, lo, hi


def normal(t):
    a, b, c = t
    u = [b[i] - a[i] for i in range(3)]
    v = [c[i] - a[i] for i in range(3)]
    n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
    length = math.sqrt(sum(x * x for x in n))
    return [x / length for x in n] if length > 1e-12 else None


def overlap_2d(p, q):
    """Whether two triangles in a plane share area (separating axes)."""
    for tri in (p, q):
        for i in range(3):
            a, b = tri[i], tri[(i + 1) % 3]
            axis = (a[1] - b[1], b[0] - a[0])
            pa = [axis[0] * x[0] + axis[1] * x[1] for x in p]
            qa = [axis[0] * x[0] + axis[1] * x[1] for x in q]
            if max(pa) <= min(qa) + 1e-6 or max(qa) <= min(pa) + 1e-6:
                return False
    return True


def separate(parts, step=0.004):
    """Faces that lie in one plane, face the same way and overlap would
    z-fight: the smaller of each pair moves `step` meters (4 mm) out along its
    normal (a door on its wall, a panel on its casing)."""
    tris = [(color, i, t, normal(t)) for color, ts in parts.items() for i, t in enumerate(ts)]
    # By facing, then into planes: offsets within 2.5 mm are one plane (the
    # z-fight check counts faces 2 mm apart).
    facings = {}
    for color, i, t, n in tris:
        if n is None:
            continue
        d = sum(n[k] * t[0][k] for k in range(3))
        key = (round(n[0], 2), round(n[1], 2), round(n[2], 2))
        facings.setdefault(key, []).append((d, (color, i, t, n)))
    planes = {}
    for key, found in facings.items():
        found.sort(key=lambda x: x[0])
        start, last = None, None
        for d, item in found:
            if last is None or d - last > 0.0025:
                start = d
            planes.setdefault((key, start), []).append(item)
            last = d
    moved = 0
    for group in planes.values():
        if len(group) < 2:
            continue
        n = group[0][3]
        # Two axes in the plane.
        ref = [1, 0, 0] if abs(n[0]) < 0.9 else [0, 1, 0]
        e1 = [n[1] * ref[2] - n[2] * ref[1], n[2] * ref[0] - n[0] * ref[2], n[0] * ref[1] - n[1] * ref[0]]
        e2 = [n[1] * e1[2] - n[2] * e1[1], n[2] * e1[0] - n[0] * e1[2], n[0] * e1[1] - n[1] * e1[0]]
        flat = [[(sum(p[k] * e1[k] for k in range(3)), sum(p[k] * e2[k] for k in range(3))) for p in g[2]] for g in group]

        def area(f):
            return abs((f[1][0] - f[0][0]) * (f[2][1] - f[0][1]) - (f[2][0] - f[0][0]) * (f[1][1] - f[0][1])) / 2

        lift = [0] * len(group)
        for a in range(len(group)):
            for b in range(a + 1, len(group)):
                if lift[a] == lift[b] and overlap_2d(flat[a], flat[b]):
                    small = a if area(flat[a]) < area(flat[b]) else b
                    lift[small] += 1
        for g, up in zip(group, lift):
            if up:
                color, i, t, n = g
                parts[color][i] = tuple(tuple(p[k] + n[k] * step * up for k in range(3)) for p in t)
                moved += 1
    return moved


def number(x):
    text = f"{x:.3f}".rstrip("0").rstrip(".")
    return "0" if text in ("-0", "") else text


def write(name, parts, lo, hi, out):
    lines = [
        f"-- {name}: generated by scripts/art-to-luau.py from art/city/{name}.glb; do not edit.",
        "return {",
        f'\tname = "{name}",',
        "\tmin = { " + ", ".join(number(v) for v in lo) + " },",
        "\tmax = { " + ", ".join(number(v) for v in hi) + " },",
        "\tparts = {",
    ]
    count = 0
    for color, tris in sorted(parts.items()):
        flat = [number(v) for t in tris for p in t for v in p]
        count += len(tris)
        lines.append(f'\t\t{{ color = "{color}", points = {{ ' + ", ".join(flat) + " } },")
    lines += ["\t},", "}", ""]
    out.write_text("\n".join(lines))
    return count


def main():
    source, target = Path(sys.argv[1]), Path(sys.argv[2])
    target.mkdir(parents=True, exist_ok=True)
    for path in sorted(source.glob("*.glb")):
        parts, lo, hi = convert(path)
        # Faces down at the base stand on the ground and are never seen.
        for color in list(parts):
            parts[color] = [t for t in parts[color] if not (
                (n := normal(t)) is not None and n[1] < -0.99 and max(p[1] for p in t) < lo[1] + 0.005)]
            if not parts[color]:
                del parts[color]
        moved = separate(parts)
        count = write(path.stem, parts, lo, hi, target / f"{path.stem}.luau")
        size = [round(hi[i] - lo[i], 2) for i in range(3)]
        print(f"{path.stem}: {count} triangles, {len(parts)} colours, size {size}, base y {round(lo[1], 3)}, {moved} faces moved off others")


if __name__ == "__main__":
    main()
