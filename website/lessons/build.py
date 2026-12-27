#!/usr/bin/env python3
"""Writes the lesson pages, and the row of lessons on the front page, from lessons.json.

Run `python3 website/lessons/build.py` after a change to lessons.json, then commit what changed.

Clips appear by themselves: `--published` first fills each empty "youtube" with the channel's
public clip whose title says "สอน ARutGIS ตอนที่ N". The Pages workflow builds the site that way,
and `--new` tells lesson-clips.yml whether there is a clip the live site doesn't have yet. An id
written in lessons.json is never replaced.
"""
import json
import pathlib
import re
import sys
import urllib.request
from html import escape as h

HERE = pathlib.Path(__file__).resolve().parent
HOME = HERE.parent / "index.html"
SITE = "https://alexrut99.github.io/ARutGIS/home/"
CHANNEL = "https://www.youtube.com/@arutgis_th"
UPLOADS = "UUZn0LaD1yW62Q1LoLtH8s4Q"  # the channel's list of public videos
LEVELS = [("ระดับ 1 เริ่มต้นใช้งาน", 1, 7), ("ระดับ 2 ทำแผนที่ให้สวย", 8, 14)]

LESSONS = json.loads((HERE / "lessons.json").read_text(encoding="utf-8"))
FRONT = HOME.read_text(encoding="utf-8")
ICON = re.search(r'<link rel="icon"[^>]*>', FRONT)[0]
FONTS = re.search(r'<link href="https://fonts\.googleapis\.com[^>]*>', FRONT)[0]
LOGO = re.search(r'<a class="brand".*?(<svg.*?</svg>)', FRONT, re.S)[1]


def page(title, about, path, up, body):
    """A whole page; `up` is the way from it to website/."""
    return f"""<!doctype html>
<html lang="th">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{h(title)}</title>
<meta name="description" content="{h(about)}">
<meta name="theme-color" content="#060b16">
<link rel="canonical" href="{SITE}{path}">
{ICON}
<meta property="og:type" content="website">
<meta property="og:locale" content="th_TH">
<meta property="og:site_name" content="ARutGIS">
<meta property="og:title" content="{h(title)}">
<meta property="og:description" content="{h(about)}">
<meta property="og:url" content="{SITE}{path}">
<meta property="og:image" content="{SITE}img/social-globe.jpg">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta name="twitter:card" content="summary_large_image">
<link rel="preconnect" href="https://fonts.googleapis.com">
{FONTS}
<link rel="stylesheet" href="{up}lessons/lessons.css">
</head>
<body>
<!-- Written by website/lessons/build.py from lessons.json: change those, not this file. -->
<header><nav aria-label="เมนูหลัก">
<a class="brand" href="{up}">{LOGO}ARutGIS</a>
<a class="l" href="{up}lessons/">คลิปสอน</a>
<a class="cta" href="{up}../?lang=th">เปิดโปรแกรม</a>
</nav></header>
<main>
{body}
</main>
<footer class="band"><div class="in">
<span>ARutGIS · ฟรีและโอเพนซอร์ส · Apache-2.0 · <a href="{up}">หน้าแรก</a></span>
<span>ข้อมูลในภาพ: © <a href="https://www.openstreetmap.org/copyright">OpenStreetMap contributors</a> และ OpenFreeMap · <a href="https://docs.overturemaps.org/attribution">Overture Maps Foundation</a> · USGS · Natural Earth · NASA · ประชากรจากกรมการปกครอง · <a href="{up}#data">ที่มาของไฟล์ฝึก</a></span>
</div></footer>
<script src="{up}lessons/lessons.js"></script>
</body>
</html>
"""


def card(l, lessons):
    """A lesson's picture, number and title; `lessons` is the way to this folder."""
    n = l["n"]
    mark = '<span class="pl"></span>' if l["youtube"] else '<span class="tag">เร็ว ๆ นี้</span>'
    return (
        f'<a class="c{"" if l["youtube"] else " soon"}" href="{lessons}{n}/">'
        f'<div class="pic"><img src="{lessons}img/c{n}.webp" width="1080" height="608" loading="lazy" decoding="async" alt="">{mark}</div>'
        f'<div><small>ตอนที่ {n}</small><h3>{h(l["title"])}</h3><p>{h(l["sub"])}</p></div></a>'
    )


def all_lessons():
    out = ["""<section class="band top"><img src="../img/globe.webp" width="1600" height="1000" alt=""><div class="in">
<h1><span class="k">เรียนทำแผนที่</span><br><span class="k">ตอนละราว 1 นาที</span></h1>
<p>ดูคลิป ทำตามทีละขั้น ใช้ไฟล์ชุดเดียวกับในคลิป เริ่มจากศูนย์ได้เลย</p>
<div class="btns"><a class="btn p" href="1/">เริ่มตอนที่ 1</a><a class="btn" href="../data/lesson-data.zip" download>โหลดไฟล์ฝึก (.zip)</a></div>
</div></section>"""]
    for i, (name, a, b) in enumerate(LEVELS):
        some = LESSONS[a - 1 : b]
        ok = sum(1 for l in some if l["youtube"])
        if ok == len(some):
            state = f"{ok} ตอน"
        elif ok:
            state = f"มีคลิปแล้ว {ok} จาก {len(some)} ตอน"
        else:
            state = f"{len(some)} ตอน คลิปกำลังทยอยลง"
        cards = "\n".join(card(l, "") for l in some)
        out.append(
            f'<section class="band{" alt" if i % 2 else ""}"><div class="in"><div class="lv"><h2>{name}</h2>'
            f'<span class="mute">{state}</span></div>\n<div class="cards">\n{cards}\n</div></div></section>'
        )
    return "\n".join(out)


def lesson(l):
    n = l["n"]
    level = next(name for name, a, b in LEVELS if a <= n <= b)
    cover = f'<img src="../img/c{n}.webp" width="1080" height="608" alt="ภาพจากคลิปตอนที่ {n}">'
    if l["youtube"]:
        play = (
            f'<a class="play" href="https://www.youtube.com/watch?v={h(l["youtube"])}" data-youtube="{h(l["youtube"])}" '
            f'data-title="คลิปสอน ARutGIS ตอนที่ {n} {h(l["title"])}">{cover}<span class="go"><i></i><span>เล่นคลิป</span></span></a>'
        )
    else:
        play = (
            f'<a class="play" href="{CHANNEL}">{cover}<span class="go"><span>คลิปตอนนี้มาเร็ว ๆ นี้'
            "<small>ระหว่างรอ ทำตามขั้นตอนด้านล่างได้เลย หรือแตะเพื่อไปที่ช่อง YouTube</small></span></span></a>"
        )
    if l["files"]:
        files = "<ul>" + "".join(f'<li><b>{h(f["name"])}</b><span>{h(f["about"])}</span></li>' for f in l["files"]) + "</ul>"
        zipped = '<a class="btn p" href="../../data/lesson-data.zip" download>โหลดไฟล์ฝึก (.zip)</a>'
        note = '\n<p class="mute" style="font-size:15px">zip เดียวใช้ได้ทุกตอน แตก zip ก่อนแล้วค่อยเปิดไฟล์</p>'
    else:
        files, zipped, note = f'<p class="mute">{h(l["no_files"])}</p>', "", ""
    steps = "\n".join(
        f'<li><div class="w"><b>{i}</b><div><p>{h(s["text"])}</p>{"<p>" + h(s["more"]) + "</p>" if "more" in s else ""}</div></div>'
        f'<img src="../img/s{n}-{i}.webp" width="900" height="900" loading="lazy" decoding="async" alt="หน้าจอโปรแกรมในขั้นที่ {i}"></li>'
        for i, s in enumerate(l["steps"], 1)
    )
    tip = f'\n<p class="tip">{h(l["tip"])}</p>' if "tip" in l else ""
    near = ""
    if n > 1:
        near += f'<a href="../{n - 1}/"><small>ตอนก่อนหน้า</small><span>{n - 1}. {h(LESSONS[n - 2]["title"])}</span></a>'
    if n < len(LESSONS):
        near += f'<a href="../{n + 1}/"><small>ตอนต่อไป</small><span>{n + 1}. {h(LESSONS[n]["title"])}</span></a>'
    else:
        near += '<a href="../"><small>ครบทุกตอนแล้ว</small><span>กลับไปดูคลิปสอนทั้งหมด</span></a>'
    return f"""<section class="band" style="padding-top:14px"><div class="in">
<a class="back" href="../">‹ คลิปสอนทั้งหมด</a>
<div class="ttl"><span class="ep">{level} · ตอนที่ {n}</span><h1>{h(l["title"])}</h1><p class="mute">{h(l["intro"])}</p></div>
<div class="watch">
{play}
<div class="side"><h2>ไฟล์ที่ใช้</h2>
{files}
<div class="btns">{zipped}<a class="btn{"" if zipped else " p"}" href="../../../?lang=th">เปิดโปรแกรมบนเว็บ</a></div>{note}
</div></div></div></section>
<section class="band alt"><div class="in"><h2>ทำตามทีละขั้น</h2>
<ol class="steps">
{steps}
</ol>{tip}</div></section>
<section class="band"><div class="in nx">{near}</div></section>"""


def fetch(url):
    ask = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0", "Referer": SITE})
    with urllib.request.urlopen(ask, timeout=30) as answer:
        return answer.read(5_000_000).decode("utf-8", "replace")


def clips_in(text):
    """{lesson: video id} from the player page of a YouTube list, its first clip of each lesson."""
    text = text.replace('\\"', '"')
    found = {}
    pairs = r'"title":\{"runs":\[\{"text":"([^"]*)"(?:(?!"title":).)*?"videoId":"([\w-]{11})"'
    for title, video in re.findall(pairs, text, re.S):
        n = re.search(r"สอน(?:ใช้)?\s*ARutGIS\s*ตอนที่\s*(\d+)(?!\d)", title)
        if n:
            found.setdefault(int(n[1]), video)
    return found


def on_youtube():
    return clips_in(fetch(f"https://www.youtube-nocookie.com/embed/videoseries?listType=playlist&list={UPLOADS}"))


def on_site():
    return {l["n"]: l["youtube"] for l in json.loads(fetch(SITE + "lessons/lessons.json")) if l["youtube"]}


def fill_in(lessons, *sources):
    """Fills the empty ids from the first source that has them; a source that fails is skipped."""
    for source in sources:
        try:
            clips = source()
        except (OSError, ValueError, KeyError, TypeError) as e:
            print(f"::warning::{source.__name__}: {e}")
            continue
        if not clips:
            print(f"::warning::{source.__name__}: no lesson clips found")
        for l in lessons:
            video = clips.get(l["n"], "")
            if not l["youtube"] and re.fullmatch(r"[\w-]{11}", video):
                l["youtube"] = video
                print(f"lesson {l['n']}: {video} ({source.__name__})")


def write():
    about = "คลิปสอนทำแผนที่ด้วย ARutGIS ภาษาไทย ตอนละราว 1 นาที มีขั้นตอนพร้อมภาพและไฟล์ฝึกให้โหลดฟรี"
    (HERE / "index.html").write_text(page("คลิปสอนทำแผนที่ภาษาไทย · ARutGIS", about, "lessons/", "../", all_lessons()), encoding="utf-8")
    for l in LESSONS:
        folder = HERE / str(l["n"])
        folder.mkdir(exist_ok=True)
        title = f'{l["title"]} · สอนใช้ ARutGIS ตอนที่ {l["n"]}'
        text = page(title, f'{l["sub"]} {l["intro"]}', f'lessons/{l["n"]}/', "../../", lesson(l))
        (folder / "index.html").write_text(text, encoding="utf-8")
    row = "\n".join("      " + card(l, "lessons/") for l in LESSONS)
    front, found = re.subn(
        r"(<!-- lessons: written by lessons/build\.py -->\n).*?( *<!-- /lessons -->)",
        lambda m: m[1] + row + "\n" + m[2], FRONT, flags=re.S,
    )
    if found != 1:
        raise SystemExit("website/index.html has no place for the row of lessons")
    HOME.write_text(front, encoding="utf-8")


def main(args):
    if args == ["--new"]:
        try:
            live, clips = on_site(), on_youtube()
        except (OSError, ValueError, KeyError, TypeError) as e:
            print(f"::warning::couldn't look for new clips: {e}", file=sys.stderr)
            live, clips = {}, {}
        print(" ".join(["new:"] + [str(n) for n in sorted(clips) if n <= len(LESSONS) and n not in live]))
    elif args == ["--published"]:
        # The live site second, so a clip stays up when YouTube doesn't answer.
        fill_in(LESSONS, on_youtube, on_site)
        text = json.dumps(LESSONS, ensure_ascii=False, indent=1) + "\n"
        (HERE / "lessons.json").write_text(text, encoding="utf-8")
        write()
    elif not args:
        write()
    else:
        raise SystemExit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
