"""Converts assets/icon/stundo-foreground.svg (rects/circles in one scaled group) into
Android vector drawables: full-colour foreground, monochrome (themed icon) and the
notification small icon. Usage: svg2vd.py <svg> <res dir>"""
import re
import sys
import xml.etree.ElementTree as ET

svg_path, res = sys.argv[1], sys.argv[2]
NS = "{http://www.w3.org/2000/svg}"
root = ET.parse(svg_path).getroot()
group = root.find(NS + "g")
m = re.search(r"scale\(([\d.]+)\)", group.get("transform", ""))
scale = float(m.group(1)) if m else 1.0


def f(v):
    return ("%.3f" % v).rstrip("0").rstrip(".")


def rect_path(x, y, w, h, r):
    r = min(r, w / 2, h / 2)
    return (
        f"M{f(x + r)},{f(y)}h{f(w - 2 * r)}a{f(r)},{f(r)} 0,0 1,{f(r)},{f(r)}"
        f"v{f(h - 2 * r)}a{f(r)},{f(r)} 0,0 1,{f(-r)},{f(r)}"
        f"h{f(-(w - 2 * r))}a{f(r)},{f(r)} 0,0 1,{f(-r)},{f(-r)}"
        f"v{f(-(h - 2 * r))}a{f(r)},{f(r)} 0,0 1,{f(r)},{f(-r)}z"
    )


def circle_path(cx, cy, r):
    return (
        f"M{f(cx - r)},{f(cy)}a{f(r)},{f(r)} 0,1 0,{f(2 * r)},0"
        f"a{f(r)},{f(r)} 0,1 0,{f(-2 * r)},0z"
    )


shapes = []  # (path, fill, stroke, stroke_width, bbox)
for el in group:
    tag = el.tag.replace(NS, "")
    if tag == "rect":
        x, y, w, h = (float(el.get(k)) for k in ("x", "y", "width", "height"))
        d = rect_path(x, y, w, h, float(el.get("rx", 0)))
        bbox = (x, y, x + w, y + h)
    elif tag == "circle":
        cx, cy, r = (float(el.get(k)) for k in ("cx", "cy", "r"))
        d = circle_path(cx, cy, r)
        bbox = (cx - r, cy - r, cx + r, cy + r)
    else:
        continue
    shapes.append((d, el.get("fill"), el.get("stroke"), el.get("stroke-width"), bbox))

HEAD = (
    '<?xml version="1.0" encoding="utf-8"?>\n'
    "<!-- Generated from assets/icon/stundo-foreground.svg; do not edit by hand. -->\n"
    '<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
    '    android:width="{size}dp" android:height="{size}dp"\n'
    '    android:viewportWidth="108" android:viewportHeight="108">\n'
    '  <group android:pivotX="54" android:pivotY="54" android:scaleX="{s}" android:scaleY="{s}">\n'
)
TAIL = "  </group>\n</vector>\n"


def path_xml(d, fill, stroke=None, sw=None, even_odd=False):
    a = f'    <path android:pathData="{d}" android:fillColor="{fill}"'
    if stroke:
        a += f' android:strokeColor="{stroke}" android:strokeWidth="{sw}"'
    if even_odd:
        a += ' android:fillType="evenOdd"'
    return a + "/>\n"


# Full colour.
with open(f"{res}/drawable/ic_launcher_foreground.xml", "w") as out:
    out.write(HEAD.format(size=108, s=f(scale)))
    for d, fill, stroke, sw, _ in shapes:
        out.write(path_xml(d, fill, stroke, sw))
    out.write(TAIL)


# Silhouette: each card with its inner details cut out (even-odd), plus the free shapes.
def inside(inner, outer):
    return (
        inner[0] >= outer[0] and inner[1] >= outer[1] and inner[2] <= outer[2] and inner[3] <= outer[3]
        and inner != outer
    )


cards = [s for s in shapes if not any(inside(s[4], o[4]) for o in shapes)]
silhouette = []
for c in cards:
    holes = [s[0] for s in shapes if inside(s[4], c[4])]
    silhouette.append(("".join([c[0]] + holes), bool(holes)))


def write_mono(name, size, s, color):
    with open(f"{res}/drawable/{name}.xml", "w") as out:
        out.write(HEAD.format(size=size, s=f(s)))
        for d, eo in silhouette:
            out.write(path_xml(d, color, even_odd=eo))
        out.write(TAIL)


write_mono("ic_launcher_monochrome", 108, scale, "#FF000000")
# Notification icon: same silhouette scaled up to fill the canvas.
write_mono("ic_stat_stundo", 24, scale * 1.5, "#FFFFFFFF")
print(f"{len(shapes)} shapes, {len(cards)} silhouette parts, scale {scale}")
