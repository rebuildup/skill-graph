#!/usr/bin/env python3
"""Regenerate README SVG assets from measured data.

Data sources (see docs/evidence/2026-11-27-v050-readme-perf-eval.md):
  - assets/data/perf-500.json  : `skill-graph perf` output (synthetic corpus)
  - assets/data/bench-eval.json: `skill-graph bench evals/dataset/cases.jsonl`
  - assets/data/memory.json    : RSS figures measured via
    `/usr/bin/time -v` (recorded in the evidence doc; not emitted by
    the CLI). Single source for BOTH this figure and the evidence
    doc's memory table — no hardcoded copies (#225 r5).

Outputs light + dark variants for GitHub `<picture>` theming:
  assets/{light,dark}/{perf-latency,perf-memory,eval-quality,usage-effect,architecture}.svg
"""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
DATA = ROOT / "assets/data"
OUT = ROOT / "assets"

FONT = "ui-sans-serif,system-ui,-apple-system,'Segoe UI',sans-serif"
MONO = "ui-monospace,'SF Mono',Menlo,Consolas,monospace"

THEMES = {
    "light": {
        "bg": "#ffffff",
        "panel": "#f6f8fa",
        "ink": "#1f2328",
        "muted": "#59636e",
        "faint": "#818b98",
        "grid": "#d1d9e0",
        "axis": "#818b98",
        "blue": "#0969da",
        "blue_tint": "#b6d4f5",
        "green": "#1a7f37",
        "green_tint": "#b8e6c4",
        "orange": "#bc4c00",
        "purple": "#8250df",
        "red": "#d1242f",
        "neg": "#8c959f",
        "on_bar": "#ffffff",
    },
    "dark": {
        "bg": "#0d1117",
        "panel": "#161b22",
        "ink": "#e6edf3",
        "muted": "#8b949e",
        "faint": "#6e7681",
        "grid": "#30363d",
        "axis": "#6e7681",
        "blue": "#58a6ff",
        "blue_tint": "#1f3a5f",
        "green": "#3fb950",
        "green_tint": "#1d3a24",
        "orange": "#d29922",
        "purple": "#bc8cff",
        "red": "#f85149",
        "neg": "#484f58",
        "on_bar": "#0d1117",
    },
}


def esc(s: str) -> str:
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def svg_open(w: int, h: int, t: dict) -> str:
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" '
        f'viewBox="0 0 {w} {h}" role="img" font-family="{FONT}">\n'
        f'<rect width="{w}" height="{h}" fill="{t["bg"]}" rx="8"/>\n'
    )


def text(x, y, s, size=11, fill=None, weight=None, anchor="start", mono=False, opacity=1.0):
    fam = MONO if mono else FONT
    attrs = (
        f'x="{x}" y="{y}" font-size="{size}" fill="{fill or "inherit"}" '
        f'text-anchor="{anchor}" font-family="{fam}" opacity="{opacity}"'
    )
    if weight:
        attrs += f' font-weight="{weight}"'
    return f"<text {attrs}>{esc(s)}</text>"


def line(x1, y1, x2, y2, stroke, w=1.0, dash=None, opacity=1.0):
    d = f' stroke-dasharray="{dash}"' if dash else ""
    return (
        f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" '
        f'stroke="{stroke}" stroke-width="{w}"{d} opacity="{opacity}"/>'
    )


def rect(x, y, w, h, fill, rx=3, opacity=1.0):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{fill}" opacity="{opacity}"/>'


def circle(cx, cy, r, fill, stroke=None, sw=0):
    s = f' stroke="{stroke}" stroke-width="{sw}"' if stroke else ""
    return f'<circle cx="{cx}" cy="{cy}" r="{r}" fill="{fill}"{s}/>'


def load_perf():
    d = json.loads((DATA / "perf-500.json").read_text())
    rows = {r["skills"]: r for r in d["results"]}
    sizes = sorted(rows)
    return sizes, rows


# ---------------------------------------------------------------- figure 1
def fig_latency(theme: str) -> str:
    t = THEMES[theme]
    sizes, rows = load_perf()
    W, H = 880, 330
    out = [svg_open(W, H, t)]
    out.append(f'<g fill="{t["ink"]}">')

    # figure-level caption + legend row (keeps panel bottoms clean)
    out.append(text(70, 20, "synthetic corpus · 30 iterations · 30 process samples · 2026-11-28", 9.5, t["faint"]))
    leg = [("cold discovery + graph build", t["blue_tint"], False),
           ("full process p95", t["blue"], False),
           ("warm recommend p95", t["green"], False)]
    lx = 810
    for lbl, col, _ in reversed(leg):
        lx -= 14 + len(lbl) * 5.4
        out.append(rect(lx, 12, 10, 10, col, rx=2))
        out.append(text(lx + 14, 21, lbl, 9.5, t["muted"]))
        lx -= 22

    panels = [
        # (title, subtitle, key cold, key proc, ymax, yticks, x0, pw)
        ("End-to-end latency", "full CLI process incl. spawn · p95 · corpus size (skills)", "cold_total_ms", "process_p95_ms", 16.0, [0, 4, 8, 12, 16], 70, 360),
        ("Recommendation core", "in-memory recommend · warm p95 · corpus size (skills)", None, "warm_recommend_p95_ms", 1.6, [0, 0.4, 0.8, 1.2, 1.6], 478, 360),
    ]

    for title, sub, k_cold, k_hot, ymax, yticks, x0, pw in panels:
        ph = 218  # plot height
        py = 66   # plot top
        px = x0
        # heading
        out.append(text(px, 34, title, 14, t["ink"], weight="600"))
        out.append(text(px, 52, sub, 10.5, t["muted"]))
        # frame + gridlines + y labels
        for v in yticks:
            gy = py + ph - (v / ymax) * ph
            out.append(line(px, gy, px + pw, gy, t["grid"], 1))
            lbl = f"{v:g}"
            out.append(text(px - 8, gy + 3.5, lbl, 10, t["muted"], anchor="end", mono=True))
        out.append(text(px - 8, py - 8, "ms", 9.5, t["faint"], anchor="end", mono=True))
        # baseline
        out.append(line(px, py + ph, px + pw, py + ph, t["axis"], 1.2))
        n = len(sizes)
        group_w = pw / n
        bar_gap = 4
        for i, s in enumerate(sizes):
            r = rows[s]
            gx = px + i * group_w + group_w * 0.5
            if k_cold:
                # grouped: cold (tint) + process/core (solid)
                bw = (group_w * 0.62) / 2 - bar_gap / 2
                v1 = r[k_cold] / ymax * ph
                v2 = r[k_hot] / ymax * ph
                bx1 = gx - bw - bar_gap / 2
                bx2 = gx + bar_gap / 2
                out.append(rect(bx1, py + ph - v1, bw, v1, t["blue_tint"], rx=2))
                out.append(rect(bx2, py + ph - v2, bw, v2, t["blue"], rx=2))
                out.append(text(bx1 + bw / 2, py + ph - v1 - 4, f'{r[k_cold]:.1f}', 9, t["muted"], anchor="middle", mono=True))
                out.append(text(bx2 + bw / 2, py + ph - v2 - 4, f'{r[k_hot]:.1f}', 9.5, t["ink"], anchor="middle", mono=True, weight="600"))
            else:
                bw = group_w * 0.42
                v = r[k_hot] / ymax * ph
                bx = gx - bw / 2
                out.append(rect(bx, py + ph - v, bw, v, t["green"], rx=2.5))
                out.append(text(bx + bw / 2, py + ph - v - 4, f'{r[k_hot]:.2f}', 9.5, t["ink"], anchor="middle", mono=True, weight="600"))
            out.append(text(gx, py + ph + 16, str(s), 10.5, t["muted"], anchor="middle", mono=True))
            out.append(text(gx, py + ph + 30, "skills", 9, t["faint"], anchor="middle"))

    out.append("</g>\n</svg>\n")
    return "".join(out)


# ---------------------------------------------------------------- figure 2
def load_memory():
    return json.loads((DATA / "memory.json").read_text())


def fig_memory(theme: str) -> str:
    t = THEMES[theme]
    mem = load_memory()
    W, H = 880, 300
    out = [svg_open(W, H, t)]
    out.append(f'<g fill="{t["ink"]}">')
    out.append(text(70, 34, mem["headline"], 14, t["ink"], weight="600"))
    out.append(text(70, 52, mem["subheadline"], 10.5, t["muted"]))

    px, pw = 70, 740
    ph, py = 148, 70
    ymax = 10.0
    yticks = [0, 2, 4, 6, 8, 10]
    for v in yticks:
        gy = py + ph - (v / ymax) * ph
        out.append(line(px, gy, px + pw, gy, t["grid"], 1))
        out.append(text(px - 8, gy + 3.5, f"{v:g}", 10, t["muted"], anchor="end", mono=True))
    out.append(text(px - 8, py - 8, "MB", 9.5, t["faint"], anchor="end", mono=True))
    out.append(line(px, py + ph, px + pw, py + ph, t["axis"], 1.2))
    out.append(line(px, py, px, py + ph, t["axis"], 1.2))

    # points come from memory.json — the same file the evidence doc
    # cites, so figure and prose can never drift apart (#225 r5).
    pts = [
        (p["label"], str(p["skills"]), p["rss_mb"], p["kind"])
        for p in mem["points"]
    ]
    # x positions span the observed corpus-size range on a log scale:
    # sizes like 24→500 would imply a continuous trend under equal
    # spacing that does not exist
    import math
    lo = min(int(n) for _, n, _, _ in pts)
    hi = max(int(n) for _, n, _, _ in pts)
    xs = []
    for _, n, _, _ in pts:
        f = (math.log10(int(n)) - math.log10(lo)) / (math.log10(hi) - math.log10(lo))
        xs.append(130 + f * 620)
    ys = [py + ph - (mb / ymax) * ph for _, _, mb, _ in pts]
    kind_label = {"real": "real", "synthetic": "synthetic", "syn": "synthetic"}
    for (label, n, mb, kind), x, y in zip(pts, xs, ys):
        out.append(circle(x, y, 5.5, t["panel"], stroke=t["blue"], sw=2.2))
        out.append(circle(x, y, 2.2, t["blue"]))
        out.append(text(x - 12, y + 4, f"{mb:.1f} MB", 11, t["ink"], anchor="end", mono=True, weight="600"))
        out.append(text(x, py + ph + 20, label, 10.5, t["muted"], anchor="middle"))
        out.append(text(x, py + ph + 36, f"{n} skills · {kind_label.get(kind, kind)}", 10, t["muted"], anchor="middle"))

    for i, note in enumerate(mem.get("footnotes", [])):
        out.append(text(70, 276 + i * 18, note, 10, t["muted"]))
    out.append("</g>\n</svg>\n")
    return "".join(out)


# ---------------------------------------------------------------- figure 3
def fig_eval(theme: str) -> str:
    t = THEMES[theme]
    bench = json.loads((DATA / "bench-eval.json").read_text())
    s = bench["summary"]
    cases = bench["cases"]
    W, H = 880, 320
    out = [svg_open(W, H, t)]
    out.append(f'<g fill="{t["ink"]}">')

    out.append(text(70, 34, "Recommendation quality on the offline eval set", 14, t["ink"], weight="600"))
    out.append(text(70, 52, f'{s["cases"]} cases · synthetic corpus · `skill-graph bench` · {s["elapsed_ms"]} ms total', 10.5, t["muted"]))

    # headline stats
    stats = [
        (f'{s["required_recall_at3"] * 100:.0f}%', "Recall@3 — required skills", t["green"]),
        (f'{s["forbidden_hits"]}', "forbidden recommendations", t["ink"]),
        (f'{s["precision_acceptable"] * 100:.0f}%', f'precision · acceptable ({int(round(s["precision_acceptable"] * s["recommended_total"]))}/{s["recommended_total"]})', t["blue"]),
    ]
    sx = 70
    for val, lbl, col in stats:
        out.append(text(sx, 108, val, 34, col, weight="700", mono=True))
        out.append(text(sx, 126, lbl, 10.5, t["muted"]))
        sx += 250

    # per-case dot strip: required-hit dots + correctly-empty negatives
    out.append(text(70, 158, "per-case outcome", 11, t["muted"], weight="600"))
    n = len(cases)
    dx, dy, r, gap = 60, 194, 5.0, 12.5
    hits = empt = misses = 0
    neg_total = abstained = 0
    for c in cases:
        if c["required_total"] == 0:
            neg_total += 1
            if not c["recommended"]:
                abstained += 1
    for i, c in enumerate(cases):
        x = dx + i * gap
        if c["required_total"] > 0:
            # A required skill that was NOT ranked in the top 3 is a
            # miss, not a hit: the dot has to show what the case
            # actually did, or the figure asserts something the data
            # does not support (#210).
            if c.get("required_hits_at3", 0) >= c["required_total"]:
                hits += 1
                out.append(circle(x, dy, r, t["green"]))
            else:
                misses += 1
                out.append(circle(x, dy, r, t["bg"], stroke=t["red"], sw=1.6))
        else:
            empt += 1
            # hollow = "correctly empty" — reads in both themes
            out.append(circle(x, dy, r, t["bg"], stroke=t["neg"], sw=1.6))
    # inline legend below the strip
    lx = dx
    ly = 224
    out.append(circle(lx + r, ly - 3.5, r, t["green"]))
    out.append(text(lx + 2 * r + 8, ly, f"required skill in top-3 ({hits})", 10, t["muted"]))
    lx += 2 * r + 8 + len(f"required skill in top-3 ({hits})") * 5.6 + 26
    if misses:
        out.append(circle(lx + r, ly - 3.5, r, t["bg"], stroke=t["red"], sw=1.6))
        out.append(text(lx + 2 * r + 8, ly, f"required skill missed ({misses})", 10, t["muted"]))
        lx += 2 * r + 8 + len(f"required skill missed ({misses})") * 5.6 + 26
    out.append(circle(lx + r, ly - 3.5, r, t["bg"], stroke=t["neg"], sw=1.6))
    out.append(text(lx + 2 * r + 8, ly, f"negative case → correctly empty ({empt})", 10, t["muted"]))

    out.append(text(70, 252, f'{hits}/{s["required_total"]} required skills ranked in the top 3 · {s["forbidden_hits"]} forbidden hits · {abstained}/{neg_total} negative cases abstained', 11.5, t["ink"], weight="600"))
    out.append(text(70, 272, "offline evaluation on a synthetic corpus — measures ranking quality, not real-session outcomes", 10, t["muted"]))
    out.append(text(70, 290, "real-session effect is tracked separately via `observe --summary` funnel metrics", 10, t["muted"]))
    out.append("</g>\n</svg>\n")
    return "".join(out)


# ---------------------------------------------------------------- figure 4
def fig_usage_effect(theme: str) -> str:
    """Hero figure: the single dominant measured effect (+233%).

    Two horizontal bars on a shared zero baseline make the
    ctrl/treat comparison readable at a glance; the large +233%
    headline, in-bar totals (36 vs 120 loads), and the
    tasks-per-arm / sessions denominator carry the meaning without
    footnote-sized text. Numbers come from
    assets/data/usage-effect.json, which mirrors
    docs/evidence/2026-11-29-v050-usage-effect-devin-ab-large.md —
    the README hero must not carry figures the evidence cannot
    reproduce (#318).
    """
    t = THEMES[theme]
    d = json.loads((DATA / "usage-effect.json").read_text())
    W, H = 880, 300
    out = [svg_open(W, H, t)]
    out.append(f'<g fill="{t["ink"]}">')

    # headline + denominator (the figure must stand alone at a
    # glance: what was measured, on how many sessions)
    out.append(text(48, 38, "Observed skill loads per session", 16, t["ink"], weight="600"))
    out.append(text(48, 60, f'{d["experiment"]} · {d["tasks_per_arm"]} tasks per arm · {d["total_sessions"]} sessions', 11, t["muted"]))
    out.append(text(48, 78, f'metric: {d["metric"]} — {d["measured"]}', 11, t["muted"]))

    # hero delta, top-right, paired with its comparison direction
    out.append(text(832, 46, f'+{d["relative_increase_pct"]}%', 46, t["green"], weight="700", anchor="end", mono=True))
    out.append(text(832, 68, "with skill-graph vs. without", 11.5, t["muted"], anchor="end"))

    # shared zero baseline; category labels left, value ticks below
    x0, x1, vmax = 230, 845, 2.4
    scale = (x1 - x0) / vmax
    top, bh, gap = 108, 40, 22
    rows = [
        ("Without skill-graph", d["ctrl_loads_per_session"], d["ctrl_total_loads"], t["muted"]),
        ("With skill-graph", d["treat_loads_per_session"], d["treat_total_loads"], t["green"]),
    ]
    axis_y = top + 2 * (bh + gap) - gap + 8
    for v in (0, 0.8, 1.6, 2.4):
        gx = x0 + v * scale
        out.append(line(gx, top - 12, gx, axis_y - 8, t["grid"], 1))
        out.append(text(gx, axis_y, f"{v:g}", 10, t["muted"], anchor="middle", mono=True))
    # horizontal baseline so the bars read as sitting on the axis, not
    # floating above the tick labels
    out.append(line(x0, axis_y - 8, x1, axis_y - 8, t["grid"], 1))
    out.append(text(x1, axis_y + 18, "loads per session", 10, t["faint"], anchor="end"))

    for i, (label, val, total, col) in enumerate(rows):
        y = top + i * (bh + gap)
        w = val * scale
        # arm total rides on the category label so the in-bar value can
        # stay unambiguously per-session (cold review #338: "36 loads"
        # inside the bar could be misread as a per-session figure)
        out.append(text(x0 - 12, y + bh / 2 + 4, f"{label} · {total} loads", 12, t["ink"], anchor="end", weight="600"))
        out.append(rect(x0, y, w, bh, col, rx=4))
        # value inside the bar, right-aligned; bar lengths are
        # proportional on the shared scale so the ~3.3x ratio is
        # honest rather than implied
        out.append(text(x0 + w - 10, y + bh / 2 + 4, f"{val:.3f}/session", 12, t["on_bar"], anchor="end", mono=True, weight="600"))

    # The conditions line is rendered from the data file, so the figure
    # and the prose cannot drift apart: the caveat recorded next to the
    # measurement is the one the figure shows.
    # The metric line, the note and the conditions come from the data
    # file, so the figure cannot drift away from what the prose says.
    caveat = d.get("caveat", "")
    if caveat:
        out.append(text(48, 250, f'Note: {caveat}', 10.5, t["muted"]))
    out.append(text(48, 268, f'Conditions: {d.get("conditions", "")}', 10.5, t["muted"]))
    out.append(text(48, 286, f'Method, denominators, and limits: {d["evidence"]}', 10, t["faint"], mono=True))
    out.append("</g>\n</svg>\n")
    return "".join(out)


# ---------------------------------------------------------------- figure 5
def fig_arch(theme: str) -> str:
    t = THEMES[theme]
    W, H = 880, 300
    out = [svg_open(W, H, t)]
    out.append(f'<g fill="{t["ink"]}">')
    out.append(text(70, 34, "How a recommendation reaches the agent", 14, t["ink"], weight="600"))
    out.append(text(70, 52, "every call is a fresh process — no daemon, no cache, no index", 10.5, t["muted"]))

    nodes = [
        ("Agent prompt", "payload on stdin", t["panel"], t["ink"]),
        ("skill-graph hook", "thin CLI · fail-open", t["blue_tint"], t["blue"]),
        ("in-memory graph", "build + rank per call", t["blue_tint"], t["blue"]),
        ("skills + links", "full direct links", t["green_tint"], t["green"]),
        ("agent continues", "session proceeds", t["panel"], t["ink"]),
    ]
    bw, bh, gap = 132, 68, 34
    y0 = 92
    total = len(nodes) * bw + (len(nodes) - 1) * gap
    x0 = (W - total) / 2
    for i, (title, sub, fill, col) in enumerate(nodes):
        x = x0 + i * (bw + gap)
        out.append(rect(x, y0, bw, bh, fill, rx=8))
        out.append(f'<rect x="{x}" y="{y0}" width="{bw}" height="{bh}" rx="8" fill="none" stroke="{col}" stroke-width="1.4" opacity="0.55"/>')
        out.append(text(x + bw / 2, y0 + 29, title, 12.5, t["ink"], anchor="middle", weight="600"))
        out.append(text(x + bw / 2, y0 + 48, sub, 10, t["muted"], anchor="middle"))
        if i < len(nodes) - 1:
            ax = x + bw + 6
            out.append(line(ax, y0 + bh / 2, ax + gap - 12, y0 + bh / 2, t["axis"], 1.6))
            out.append(f'<path d="M {ax + gap - 12} {y0 + bh / 2} l -7 -4 v 8 z" fill="{t["axis"]}"/>')

    # infrastructure deliberately absent — centered group under the flow
    chips = ["daemon", "database", "index files", "resident process"]
    cws = [14 + len(c) * 6.4 for c in chips]
    cgap = 12
    ctotal = sum(cws) + cgap * (len(chips) - 1)
    cx = (W - ctotal) / 2
    cy = 206
    out.append(text(W / 2, cy - 12, "absent by design:", 10.5, t["muted"], anchor="middle"))
    for c, wch in zip(chips, cws):
        out.append(rect(cx, cy, wch, 24, t["panel"], rx=12))
        out.append(f'<rect x="{cx}" y="{cy}" width="{wch}" height="24" rx="12" fill="none" stroke="{t["red"]}" stroke-width="1" opacity="0.5"/>')
        out.append(text(cx + wch / 2, cy + 16.5, c, 10.5, t["muted"], anchor="middle"))
        cx += wch + cgap

    out.append(text(70, 270, "state: append-only event log + per-session dedup markers under SKILL_GRAPH_HOOK_STATE (NOSTATE=1 stores none) · prompt bodies hashed only", 10, t["muted"]))
    out.append(text(70, 290, "failure mode: hook always exits 0 — a broken graph can never block the agent", 10, t["muted"]))
    out.append("</g>\n</svg>\n")
    return "".join(out)


FIGS = {
    "perf-latency": fig_latency,
    "perf-memory": fig_memory,
    "eval-quality": fig_eval,
    "usage-effect": fig_usage_effect,
    "architecture": fig_arch,
}


def main():
    for name, fn in FIGS.items():
        for theme in THEMES:
            p = OUT / theme / f"{name}.svg"
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text(fn(theme))
            print(f"wrote {p.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
