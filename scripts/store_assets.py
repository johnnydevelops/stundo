#!/usr/bin/env python3
"""Store listing images for the App Store and Google Play.

Takes raw screenshots (taken with the app's developer screenshot mode, demo data only) and
renders framed, captioned images in every required size, in English, German and every
language in docs/store/listings.json.

    assets/store/raw/android/<screen>.png   ->  assets/store/google-play/<lang>/NN-<screen>.png  (1080x1920)
    assets/store/raw/iphone/<screen>.png    ->  assets/store/app-store/iphone-6.9/<lang>/...       (1320x2868)
    assets/store/raw/ipad/<screen>.png      ->  assets/store/app-store/ipad-13/<lang>/...          (2064x2752)
    + google-play/feature-graphic.png (1024x500) and google-play/icon-512.png

German UI captures go into raw/<dir>-de (Android: `adb shell cmd locale set-app-locales
dev.johnnydevelops.stundo --locales de-DE`); otherwise the default capture is reused.

Raw screenshots: `STUNDO_SCREEN=<screen> STUNDO_NOW=10:20` (desktop / iOS Simulator via
SIMCTL_CHILD_*) or `adb shell setprop debug.stundo.screen <screen>` on Android, in a build with
the `demo` feature. Needs Pillow and the Inter font; Inkscape for the SVG renders.

    python3 scripts/store_assets.py
"""
import json
import os
import subprocess
import sys

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STORE = os.path.join(ROOT, "assets", "store")
FONT = os.environ.get("STUNDO_FONT", "/usr/local/share/fonts/i/Inter_VariableFont_opsz,wght.ttf")

# Order = order in the store listing. (screen, EN title, EN subtitle, DE title, DE subtitle)
SCREENS = [
    ("home", "Your day at a glance", "Next lessons, exams and school news",
     "Dein Tag auf einen Blick", "Nächste Stunden, Prüfungen und Schul-News"),
    ("week", "Changes, instantly", "Substitutions, cancellations and room changes",
     "Änderungen sofort sehen", "Vertretungen, Entfälle und Raumänderungen"),
    ("day", "Your day, lesson by lesson", "Swipe through days and weeks at 120 Hz",
     "Dein Tag, Stunde für Stunde", "Mit 120 Hz durch Tage und Wochen wischen"),
    ("lesson", "Every lesson in detail", "Lesson topics, homework and notes",
     "Jede Stunde im Detail", "Lehrstoff, Hausaufgaben und Notizen"),
    ("classreg", "Class register, in the app", "Finally no detour via the website",
     "Klassenbuch in der App", "Endlich ohne Umweg über die Website"),
    ("homework", "Tick off your homework", "With reminders before it's due",
     "Hausaufgaben abhaken", "Mit Erinnerung vor dem Abgabetermin"),
    ("calc", "What grade do I need?", "Averages and a grade calculator",
     "Welche Note brauche ich?", "Durchschnitt und Notenrechner"),
    ("settings", "Never miss an exam", "Reminders and change notifications, your way",
     "Keine Prüfung verpassen", "Erinnerungen und Benachrichtigungen nach Wunsch"),
]

TARGETS = [
    # (raw dir, output dir, size)
    ("android", os.path.join("google-play", "{lang}"), (1080, 1920)),
    ("iphone", os.path.join("app-store", "iphone-6.9", "{lang}"), (1320, 2868)),
    ("iphone", os.path.join("app-store", "iphone-6.3", "{lang}"), (1206, 2622)),
    ("ipad", os.path.join("app-store", "ipad-13", "{lang}"), (2064, 2752)),
]


def font(size, weight):
    f = ImageFont.truetype(FONT, size)
    try:
        f.set_variation_by_axes([min(32, max(14, size // 3)), weight])
    except Exception:
        pass
    return f


def background(w, h):
    """Dark brand gradient with a soft orange glow behind the headline."""
    img = Image.new("RGB", (w, h))
    top, bottom = (27, 31, 36), (5, 6, 7)
    px = img.load()
    for y in range(h):
        t = y / h
        c = tuple(int(top[i] * (1 - t) + bottom[i] * t) for i in range(3))
        for x in range(w):
            px[x, y] = c
    glow = Image.new("L", (w, h), 0)
    d = ImageDraw.Draw(glow)
    r = int(w * 0.75)
    d.ellipse((w // 2 - r, -int(r * 0.95), w // 2 + r, int(r * 0.55)), fill=70)
    glow = glow.filter(ImageFilter.GaussianBlur(w // 8))
    orange = Image.new("RGB", (w, h), (255, 106, 61))
    return Image.composite(orange, img, glow)


def wrap(draw, text, fnt, max_w):
    words, lines, cur = text.split(), [], ""
    for word in words:
        trial = (cur + " " + word).strip()
        if draw.textlength(trial, font=fnt) <= max_w or not cur:
            cur = trial
        else:
            lines.append(cur)
            cur = word
    if cur:
        lines.append(cur)
    return lines


def compose(raw_path, out_path, size, title, subtitle):
    w, h = size
    img = background(w, h)
    draw = ImageDraw.Draw(img)

    # Headline area
    margin = int(w * 0.08)
    title_f = font(int(w * 0.07), 800)
    sub_f = font(int(w * 0.036), 450)
    y = int(h * 0.055)
    for line in wrap(draw, title, title_f, w - 2 * margin):
        lw = draw.textlength(line, font=title_f)
        draw.text(((w - lw) / 2, y), line, font=title_f, fill=(255, 255, 255))
        y += int(title_f.size * 1.18)
    y += int(h * 0.008)
    for line in wrap(draw, subtitle, sub_f, w - 2 * margin):
        lw = draw.textlength(line, font=sub_f)
        draw.text(((w - lw) / 2, y), line, font=sub_f, fill=(176, 184, 192))
        y += int(sub_f.size * 1.3)
    top = y + int(h * 0.03)

    # Screenshot, scaled to the remaining space, with rounded corners and a shadow
    shot = Image.open(raw_path).convert("RGB")
    max_w, max_h = int(w * 0.86), h - top - int(h * 0.035)
    scale = min(max_w / shot.width, max_h / shot.height)
    sw, sh = int(shot.width * scale), int(shot.height * scale)
    shot = shot.resize((sw, sh), Image.LANCZOS)
    radius = int(min(sw, sh) * 0.06)
    mask = Image.new("L", (sw, sh), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, sw - 1, sh - 1), radius=radius, fill=255)
    sx = (w - sw) // 2

    shadow = Image.new("L", (w, h), 0)
    ImageDraw.Draw(shadow).rounded_rectangle(
        (sx, top + int(h * 0.01), sx + sw, top + sh + int(h * 0.01)), radius=radius, fill=150)
    shadow = shadow.filter(ImageFilter.GaussianBlur(int(w * 0.025)))
    img = Image.composite(Image.new("RGB", (w, h), (0, 0, 0)), img, shadow)

    border = Image.new("RGB", (sw + 4, sh + 4), (52, 58, 64))
    bmask = Image.new("L", (sw + 4, sh + 4), 0)
    ImageDraw.Draw(bmask).rounded_rectangle((0, 0, sw + 3, sh + 3), radius=radius + 2, fill=255)
    img.paste(border, (sx - 2, top - 2), bmask)
    img.paste(shot, (sx, top), mask)

    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    img.save(out_path, optimize=True)


# Captions of the other languages: docs/store/listings.json ("screenshots": [[screen, title,
# subtitle], …]). Only the languages listed in STUNDO_STORE_LANGS (comma-separated, default
# all) are rendered; English and German always.
LISTINGS = json.load(open(os.path.join(ROOT, "docs", "store", "listings.json"), encoding="utf-8"))
_only = [l for l in os.environ.get("STUNDO_STORE_LANGS", "").split(",") if l]
LANGS = ["en", "de"] + [l for l in LISTINGS if not _only or l in _only]


def caption(lang, screen, fallback):
    for s, title, sub in LISTINGS.get(lang, {}).get("screenshots", []):
        if s == screen:
            return title, sub
    return fallback


def render_svg(svg, out, w, h):
    subprocess.run(["inkscape", svg, "--export-type=png", f"--export-filename={out}",
                    "-w", str(w), "-h", str(h)], check=True, capture_output=True)


def main():
    made = 0
    for raw_dir, out_tpl, size in TARGETS:
        src = os.path.join(STORE, "raw", raw_dir)
        if not os.path.isdir(src):
            print(f"skip {raw_dir}: no raw screenshots in {src}")
            continue
        for lang in LANGS:
            n = 0
            for screen, en_t, en_s, de_t, de_s in SCREENS:
                # A per-language capture (raw/<dir>-de) wins over the default one.
                raw = os.path.join(f"{src}-{lang}", f"{screen}.png")
                if not os.path.exists(raw):
                    raw = os.path.join(src, f"{screen}.png")
                if not os.path.exists(raw):
                    continue
                n += 1
                title, sub = caption(lang, screen, (en_t, en_s) if lang == "en" else (de_t, de_s))
                out = os.path.join(STORE, out_tpl.format(lang=lang), f"{n:02d}-{screen}.png")
                compose(raw, out, size, title, sub)
                made += 1
        print(f"{raw_dir}: done")

    gp = os.path.join(STORE, "google-play")
    os.makedirs(gp, exist_ok=True)
    tmp = os.path.join(gp, ".banner.png")
    render_svg(os.path.join(ROOT, "assets", "banner", "banner.svg"), tmp, 1024, 512)
    Image.open(tmp).crop((0, 6, 1024, 506)).convert("RGB").save(os.path.join(gp, "feature-graphic.png"))
    os.remove(tmp)
    Image.open(os.path.join(ROOT, "assets", "icon", "stundo-icon-1024.png")).resize(
        (512, 512), Image.LANCZOS).save(os.path.join(gp, "icon-512.png"))
    print(f"{made} screenshots, feature graphic and icon written to {STORE}")


if __name__ == "__main__":
    sys.exit(main())
