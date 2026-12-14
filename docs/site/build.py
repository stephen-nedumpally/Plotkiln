#!/usr/bin/env python3
"""Builds the static documentation site in docs/*.html.

The Markdown files in the repository stay the single source; this script
turns them, and the CLI spec in docs/api/cli.json, into plain HTML pages
that GitHub Pages can serve from the /docs folder (docs/.nojekyll turns off
Jekyll so the files are served as they are). No dependencies beyond the
Python 3 standard library, so any agent can rebuild it:

    python3 docs/site/build.py          # writes docs/*.html
    python3 docs/site/build.py --check  # exits 1 if the pages are stale

Run it after changing any page source listed in PAGES below, and commit the
HTML with the change. The Markdown converter handles the subset these docs
use: headings, paragraphs, fenced code, tables, flat and nested lists,
inline code, bold, italics and links (links to .md files in the site are
rewritten to their .html page).
"""

import html
import json
import os
import re
import sys

DOCS = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ROOT = os.path.dirname(DOCS)
REPO_URL = "https://github.com/stephen-nedumpally/Plotkiln"

# (output file, title, sources relative to the repository root, nav label)
PAGES = [
    ("index.html", "Agent guide", ["docs/site/intro.md", "AGENTS.md"], "Agent guide"),
    ("architecture.html", "Architecture", ["docs/ARCHITECTURE.md"], "Architecture"),
    ("cli.html", "CLI reference", None, "CLI reference"),
    ("plan.html", "Planned vs built", ["docs/plan/STATUS.md"], "Planned vs built"),
    ("plan-phase-01.html", "Phase 1 plan", ["docs/plan/phase-01.md"], None),
    ("plan-phase-02.html", "Phase 2 plan", ["docs/plan/phase-02.md"], None),
    ("plan-phase-03.html", "Phase 3 plan", ["docs/plan/phase-03.md"], None),
    ("plan-phase-04.html", "Phase 4 plan", ["docs/plan/phase-04.md"], None),
    ("reviews.html", "Reviews: findings and fixes", ["docs/reviews/phase-01.md", "docs/reviews/phase-02-plan.md",
                                                     "docs/reviews/phase-02.md", "docs/reviews/phase-03-plan.md",
                                                     "docs/reviews/phase-03.md", "docs/reviews/phase-04-plan.md",
                                                     "docs/reviews/phase-04.md"],
     "Reviews"),
    ("benchmarks.html", "Benchmarks", ["docs/BENCHMARKS.md"], "Benchmarks"),
    ("known-issues.html", "Known issues", ["docs/KNOWN_ISSUES.md"], "Known issues"),
    ("changelog.html", "Changelog", ["CHANGELOG.md"], "Changelog"),
    ("roles.html", "Agent roles", [".agents/roles/README.md", ".agents/roles/planner.md", ".agents/roles/implementer.md",
                                   ".agents/roles/rust-reviewer.md", ".agents/roles/js-reviewer.md",
                                   ".agents/roles/bench-reviewer.md"], "Agent roles"),
    ("naming.html", "Naming", ["docs/NAMING.md"], None),
]

# where a repository path links to inside the site
SITE_LINKS = {
    "AGENTS.md": "index.html", "docs/ARCHITECTURE.md": "architecture.html", "docs/BENCHMARKS.md": "benchmarks.html",
    "docs/KNOWN_ISSUES.md": "known-issues.html", "CHANGELOG.md": "changelog.html", "docs/NAMING.md": "naming.html",
    "docs/plan/STATUS.md": "plan.html", "docs/plan/phase-01.md": "plan-phase-01.html",
    "docs/plan/phase-02.md": "plan-phase-02.html", "docs/plan/phase-03.md": "plan-phase-03.html",
    "docs/plan/phase-04.md": "plan-phase-04.html",
    "docs/reviews/phase-01.md": "reviews.html", "docs/reviews/phase-03-plan.md": "reviews.html",
    "docs/reviews/phase-02-plan.md": "reviews.html", "docs/reviews/phase-02.md": "reviews.html",
    "docs/reviews/phase-03.md": "reviews.html", "docs/reviews/phase-04-plan.md": "reviews.html",
    "docs/reviews/phase-04.md": "reviews.html",
    "docs/api/cli.json": "cli.html",
}

CSS = """
:root{--fg:#1d2330;--muted:#5b6578;--bg:#fff;--panel:#f5f7fa;--line:#dde2ea;--accent:#b4441d;--code:#f0f2f5}
@media (prefers-color-scheme:dark){:root{--fg:#e4e7ee;--muted:#9aa3b5;--bg:#14171d;--panel:#1b1f27;--line:#2c323d;--accent:#f08a5d;--code:#20252e}}
*{box-sizing:border-box}body{margin:0;font:16px/1.6 system-ui,-apple-system,"Segoe UI",sans-serif;color:var(--fg);background:var(--bg)}
.wrap{display:flex;min-height:100vh}nav{width:230px;flex:none;border-right:1px solid var(--line);padding:24px 18px;background:var(--panel);position:sticky;top:0;height:100vh;overflow:auto}
nav .brand{font-weight:700;font-size:20px;color:var(--accent);text-decoration:none;display:block;margin-bottom:4px}nav .tag{color:var(--muted);font-size:13px;margin-bottom:18px}
nav a.item{display:block;color:var(--fg);text-decoration:none;padding:5px 8px;border-radius:6px;font-size:15px}nav a.item:hover{background:var(--line)}nav a.cur{background:var(--accent);color:#fff}
nav .foot{margin-top:20px;font-size:12px;color:var(--muted)}nav .foot a{color:var(--muted)}
main{flex:1;min-width:0;padding:32px 48px;max-width:1040px}h1{font-size:30px;margin-top:0}h2{margin-top:36px;border-bottom:1px solid var(--line);padding-bottom:4px}h3{margin-top:26px}
a{color:var(--accent)}code{background:var(--code);padding:1px 5px;border-radius:4px;font:14px ui-monospace,SFMono-Regular,Menlo,monospace}
pre{background:var(--code);padding:14px 16px;border-radius:8px;overflow:auto;line-height:1.45}pre code{padding:0;background:none}
table{border-collapse:collapse;width:100%;margin:14px 0;font-size:14.5px;display:block;overflow-x:auto}th,td{border:1px solid var(--line);padding:6px 9px;text-align:left;vertical-align:top}th{background:var(--panel)}
.src{color:var(--muted);font-size:13px;margin:-6px 0 18px}.badge{display:inline-block;font-size:12px;padding:1px 8px;border-radius:10px;background:var(--panel);border:1px solid var(--line);color:var(--muted)}
.cmd{border:1px solid var(--line);border-radius:10px;padding:4px 20px 12px;margin:22px 0;background:var(--panel)}.sep{border:0;border-top:1px dashed var(--line);margin:40px 0}
@media (max-width:800px){.wrap{display:block}nav{width:auto;height:auto;position:static}main{padding:20px}}
"""


def inline(text, page_dir_rel):
    """Inline Markdown on one escaped line: code spans first, then links,
    bold and italics outside code spans."""
    parts = re.split(r"(`[^`]+`)", text)
    out = []
    for part in parts:
        if part.startswith("`") and part.endswith("`") and len(part) > 1:
            out.append("<code>" + html.escape(part[1:-1]) + "</code>")
            continue
        s = html.escape(part, quote=False)

        def link(m):
            label, url = m.group(1), m.group(2)
            return f'<a href="{html.escape(fix_url(url, page_dir_rel))}">{label}</a>'

        s = re.sub(r"\[([^\]]+)\]\(([^)\s]+)\)", link, s)
        s = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", s)
        s = re.sub(r"(?<![\w*])\*([^*\s][^*]*?)\*(?![\w*])", r"<em>\1</em>", s)
        out.append(s)
    return "".join(out)


def fix_url(url, page_dir_rel):
    if re.match(r"^[a-z]+:", url) or url.startswith("#"):
        return url
    path, _, frag = url.partition("#")
    repo_path = os.path.normpath(os.path.join(page_dir_rel, path)).replace(os.sep, "/")
    if repo_path in SITE_LINKS:
        return SITE_LINKS[repo_path] + ("#" + frag if frag else "")
    # anything else in the repository: link to it on GitHub
    return f"{REPO_URL}/blob/main/{repo_path}" + ("#" + frag if frag else "")


def slug(text):
    return re.sub(r"[^a-z0-9]+", "-", re.sub(r"<[^>]+>", "", text).lower()).strip("-")


def markdown(src, page_dir_rel):
    lines = src.split("\n")
    out, i = [], 0
    para = []

    def flush_para():
        if para:
            out.append("<p>" + inline(" ".join(para), page_dir_rel) + "</p>")
            para.clear()

    while i < len(lines):
        line = lines[i]
        if line.startswith("```"):
            flush_para()
            lang = line[3:].strip()
            i += 1
            code = []
            while i < len(lines) and not lines[i].startswith("```"):
                code.append(lines[i])
                i += 1
            i += 1
            cls = f' class="language-{html.escape(lang)}"' if lang else ""
            out.append(f"<pre><code{cls}>" + html.escape("\n".join(code)) + "</code></pre>")
            continue
        m = re.match(r"^(#{1,4})\s+(.*)$", line)
        if m:
            flush_para()
            level = len(m.group(1))
            body = inline(m.group(2), page_dir_rel)
            out.append(f'<h{level} id="{slug(body)}">{body}</h{level}>')
            i += 1
            continue
        if line.startswith("|") and i + 1 < len(lines) and re.match(r"^\|[\s:|-]+\|\s*$", lines[i + 1]):
            flush_para()

            def cells(row):
                row = row.strip().strip("|")
                return [c.strip() for c in re.split(r"(?<!\\)\|", row)]

            head = cells(line)
            i += 2
            rows = []
            while i < len(lines) and lines[i].startswith("|"):
                rows.append(cells(lines[i]))
                i += 1
            t = ["<table><thead><tr>" + "".join(f"<th>{inline(c, page_dir_rel)}</th>" for c in head) + "</tr></thead><tbody>"]
            for r in rows:
                t.append("<tr>" + "".join(f"<td>{inline(c, page_dir_rel)}</td>" for c in r) + "</tr>")
            t.append("</tbody></table>")
            out.append("".join(t))
            continue
        m = re.match(r"^(\s*)([-*]|\d+\.)\s+(.*)$", line)
        if m:
            flush_para()
            items, i = parse_list(lines, i, page_dir_rel)
            out.append(items)
            continue
        if not line.strip():
            flush_para()
            i += 1
            continue
        para.append(line.strip())
        i += 1
    flush_para()
    return "\n".join(out)


def parse_list(lines, i, page_dir_rel):
    """A list starting at lines[i]; nested lists by indentation; lines that
    continue an item are indented and are not list markers."""
    m = re.match(r"^(\s*)([-*]|\d+\.)\s+", lines[i])
    indent = len(m.group(1))
    tag = "ol" if m.group(2)[0].isdigit() else "ul"
    items = []
    while i < len(lines):
        m = re.match(r"^(\s*)([-*]|\d+\.)\s+(.*)$", lines[i])
        if not m or len(m.group(1)) < indent:
            break
        if len(m.group(1)) > indent:
            sub, i = parse_list(lines, i, page_dir_rel)
            items[-1][1].append(sub)
            continue
        text = [m.group(3)]
        i += 1
        while i < len(lines) and lines[i].strip() and not re.match(r"^\s*([-*]|\d+\.)\s+", lines[i]) \
                and len(lines[i]) - len(lines[i].lstrip()) > indent and not lines[i].lstrip().startswith("```"):
            text.append(lines[i].strip())
            i += 1
        items.append([inline(" ".join(text), page_dir_rel), []])
        # a blank line followed by a deeper item or a continuation keeps the list going
        if i + 1 < len(lines) and not lines[i].strip():
            nm = re.match(r"^(\s*)([-*]|\d+\.)\s+", lines[i + 1])
            if nm and len(nm.group(1)) >= indent:
                i += 1
    body = "".join(f"<li>{t}{''.join(subs)}</li>" for t, subs in items)
    return f"<{tag}>{body}</{tag}>", i


def available():
    """Pages whose sources exist (a phase's plan appears once it is written)."""
    return [p for p in PAGES if p[2] is None or any(os.path.exists(os.path.join(ROOT, r)) for r in p[2])]


def page(title, body, current):
    nav = []
    for fname, _, _, label in available():
        if label:
            cls = "item cur" if fname == current else "item"
            nav.append(f'<a class="{cls}" href="{fname}">{label}</a>')
    return f"""<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{html.escape(title)} · Plotkiln</title><link rel="stylesheet" href="assets/style.css"></head>
<body><div class="wrap"><nav><a class="brand" href="index.html">Plotkiln</a><div class="tag">Plotly figures to SVG, PNG and PDF without a browser</div>
{''.join(nav)}
<div class="foot">Generated from the repository's Markdown by <code>docs/site/build.py</code>. Edit the sources, not this page.<br><a href="{REPO_URL}">Repository</a></div></nav>
<main>{body}</main></div></body></html>
"""


def render_md_page(sources):
    blocks = []
    for k, rel in enumerate(sources):
        path = os.path.join(ROOT, rel)
        if not os.path.exists(path):
            continue
        with open(path, encoding="utf-8") as f:
            src = f.read()
        if k:
            blocks.append('<hr class="sep">')
        blocks.append(f'<div class="src">Source: <a href="{REPO_URL}/blob/main/{rel}">{html.escape(rel)}</a></div>' if k else "")
        blocks.append(markdown(src, os.path.dirname(rel)))
        if not k:
            blocks.append(f'<div class="src">Source: <a href="{REPO_URL}/blob/main/{rel}">{html.escape(rel)}</a></div>')
    return "\n".join(blocks)


def esc(x):
    return html.escape(str(x)) if x is not None else ""


def render_cli():
    with open(os.path.join(DOCS, "api", "cli.json"), encoding="utf-8") as f:
        spec = json.load(f)
    schemas = {}
    for name in ("report-line.schema.json", "info.schema.json"):
        with open(os.path.join(DOCS, "api", name), encoding="utf-8") as f:
            schemas[name] = json.load(f)
    info = spec["info"]
    b = [f"<h1>CLI reference <span class='badge'>v{esc(info['version'])}</span></h1>",
         f"<p>{esc(info['description'])}</p>",
         f"<p><strong>Status:</strong> {esc(info['status'])}. Source of this page: "
         f"<a href='{REPO_URL}/blob/main/docs/api/cli.json'>docs/api/cli.json</a>.</p>",
         "<h2 id='interfaces'>Interfaces</h2><table><thead><tr><th>Interface</th><th>Status</th><th>Reference</th></tr></thead><tbody>"]
    for it in spec["interfaces"]:
        b.append(f"<tr><td>{esc(it['name'])}</td><td>{esc(it['status'])}</td><td>{esc(it['reference'])}</td></tr>")
    b.append("</tbody></table>")
    fi = spec["figure_input"]
    b.append(f"<h2 id='input'>Figure input</h2><p>{esc(fi['description'])}</p><p><strong>Size:</strong> {esc(fi['size_rule'])}</p>")

    def opt_rows(opts):
        rows = []
        for o in opts:
            if "ref" in o:
                rows.extend(opt_rows(spec[o["ref"]]))
                continue
            default = o.get("default")
            flags = esc(o["name"]) + (f" <code>{esc(o['value'])}</code>" if o.get("value") else "")
            extra = " (repeatable)" if o.get("repeatable") else ""
            extra += " <strong>required</strong>" if o.get("required") else ""
            rows.append(f"<tr><td><code>{flags}</code>{extra}</td><td>{esc(default) if default is not None else ''}</td><td>{esc(o['description'])}</td></tr>")
        return rows

    for c in spec["commands"]:
        b.append(f"<div class='cmd'><h2 id='{c['name']}'>plotkiln {esc(c['name'])}</h2><p>{esc(c['summary'])}</p>")
        b.append(f"<pre><code>{esc(c['usage'])}</code></pre>")
        if c["arguments"]:
            b.append("<h3>Arguments</h3><table><thead><tr><th>Name</th><th>Required</th><th>Description</th></tr></thead><tbody>")
            for a in c["arguments"]:
                b.append(f"<tr><td><code>{esc(a['name'])}</code></td><td>{'yes' if a['required'] else 'no'}</td><td>{esc(a['description'])}</td></tr>")
            b.append("</tbody></table>")
        b.append("<h3>Options</h3><table><thead><tr><th>Option</th><th>Default</th><th>Description</th></tr></thead><tbody>")
        b.extend(opt_rows(c["options"]))
        b.append("</tbody></table>")
        b.append(f"<p><strong>stdout:</strong> {esc(c['stdout'])}<br><strong>stderr:</strong> {esc(c['stderr'])}</p>")
        b.append("<h3>Exit codes</h3><table><thead><tr><th>Code</th><th>Meaning</th></tr></thead><tbody>")
        for code, meaning in c["exit_codes"].items():
            b.append(f"<tr><td><code>{esc(code)}</code></td><td>{esc(meaning)}</td></tr>")
        b.append("</tbody></table><h3>Examples</h3><pre><code>" + esc("\n".join(c["examples"])) + "</code></pre></div>")

    b.append("<h2 id='error-kinds'>Error kinds</h2><p>Stable names in <code>error_kind</code>; match on these, not on messages.</p>"
             "<table><thead><tr><th>Kind</th><th>From</th><th>Meaning</th></tr></thead><tbody>")
    for e in spec["error_kinds"]:
        b.append(f"<tr><td><code>{esc(e['kind'])}</code></td><td>{esc(e['source'])}</td><td>{esc(e['meaning'])}</td></tr>")
    b.append("</tbody></table>")

    for key, title in (("route_reasons", "Route reasons"), ("gate_reasons", "Gate reasons")):
        if key not in spec:
            continue
        b.append(f"<h2 id='{key.replace('_', '-')}'>{title}</h2><p>{esc(spec[key]['description'])}</p>"
                 "<table><thead><tr><th>Code</th><th>Meaning</th></tr></thead><tbody>")
        for code, meaning in spec[key]["codes"].items():
            b.append(f"<tr><td><code>{esc(code)}</code></td><td>{esc(meaning)}</td></tr>")
        b.append("</tbody></table>")

    for name, sch in schemas.items():
        b.append(f"<h2 id='{slug(name)}'>Schema: {esc(sch['title'])}</h2><p>{esc(sch['description'])} "
                 f"File: <a href='{REPO_URL}/blob/main/docs/api/{name}'>docs/api/{name}</a>.</p>")
        b.append("<table><thead><tr><th>Field</th><th>Type</th><th>Description</th></tr></thead><tbody>")
        for field, p in sch["properties"].items():
            t = p.get("type")
            t = " | ".join(t) if isinstance(t, list) else t
            if "enum" in p:
                t += "<br>" + ", ".join(f"<code>{esc(v)}</code>" for v in p["enum"] if v is not None)
            req = " <span class='badge'>required</span>" if field in sch.get("required", []) else ""
            b.append(f"<tr><td><code>{esc(field)}</code>{req}</td><td>{t}</td><td>{esc(p.get('description', ''))}</td></tr>")
        b.append("</tbody></table>")
    return "\n".join(b)


def build():
    pages = {}
    for fname, title, sources, _ in available():
        body = render_cli() if sources is None else render_md_page(sources)
        pages[fname] = page(title, body, fname)
    pages["assets/style.css"] = CSS.lstrip()
    pages[".nojekyll"] = ""
    return pages


def main():
    check = "--check" in sys.argv
    stale = []
    for rel, content in build().items():
        path = os.path.join(DOCS, rel)
        old = open(path, encoding="utf-8").read() if os.path.exists(path) else None
        if old != content:
            stale.append(rel)
            if not check:
                os.makedirs(os.path.dirname(path), exist_ok=True)
                with open(path, "w", encoding="utf-8") as f:
                    f.write(content)
    if check:
        if stale:
            print("stale pages: " + ", ".join(stale), file=sys.stderr)
            sys.exit(1)
        print("site is up to date")
    else:
        print(f"wrote {len(stale)} file(s): {', '.join(stale) or 'none changed'}")


if __name__ == "__main__":
    main()
