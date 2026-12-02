#!/usr/bin/env python3
"""skills tree invariant check/apply (#492).

Two restore-time invariants that `bunx skills update` /
`experimental_install --frozen-lockfile` silently break:

1. `keywords:` frontmatter augmentation (ADR-0006). The committed
   `.agents/skills/` copies carry project-side keywords that upstream
   does not have yet; a skills-CLI restore drops them and the eval
   corpus loses cross-lingual recall.
2. Per-skill symlinks: `skills/`, `.claude/skills/`, `.devin/skills/`
   must contain only symlinks into `.agents/skills/` (installMode
   "copy" replaces them with real files).

Usage:
    scripts/skills-tree.py check    # verify, exit 1 on drift
    scripts/skills-tree.py apply    # restore keywords + symlinks

`apply` moves unexpected real entries aside into
`.agents/skills-tree-quarantine/<timestamp>/` instead of deleting them.
"""

from __future__ import annotations

import shutil
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
AGENTS_SKILLS = ROOT / ".agents" / "skills"
QUARANTINE = AGENTS_SKILLS / "skills-tree-quarantine"

# Canonical augmentation (ADR-0006). Upstream tracking:
# rebuildup/aude-skills#203 (onboarding, quality-gate). diagnosing-bugs
# comes from mattpocock/skills, which cannot take this frontmatter, so
# the local augmentation is permanent for that skill.
KEYWORDS = {
    "diagnosing-bugs": [
        "crash", "regression", "deploy", "patch", "hotfix",
        "intermittent", "root cause", "reproduce",
    ],
    "onboarding": [
        "new teammate", "newcomer", "bootstrap", "startup",
        "repo", "repository", "runbook",
    ],
    "quality-gate": [
        "release verification", "checks", "repeatable checks",
        "clean machine",
    ],
}

# link dir -> symlink target prefix (relative to the link's parent dir)
LINK_DIRS = {
    "skills": "../.agents/skills",
    ".claude/skills": "../../.agents/skills",
    ".devin/skills": "../../.agents/skills",
}


def frontmatter_lines(text: str) -> tuple[list[str], int, int] | None:
    """Return (lines, start, end) of the --- fenced frontmatter."""
    lines = text.splitlines(keepends=True)
    if not lines or lines[0].strip() != "---":
        return None
    for i in range(1, len(lines)):
        if lines[i].strip() == "---":
            return lines, 0, i
    return None


def keywords_block_span(lines: list[str]) -> tuple[int, int] | None:
    """(start, end) line indexes of the `keywords:` block, or None."""
    in_fm = False
    start = None
    for i, line in enumerate(lines):
        if i == 0 and line.strip() == "---":
            in_fm = True
            continue
        if in_fm and line.strip() == "---":
            break
        if not in_fm:
            continue
        if line.startswith("keywords:"):
            start = i
            continue
        if start is not None:
            if line.startswith("  - ") or line.startswith("\t- "):
                continue
            return start, i
    if start is not None:
        # block runs to the closing fence
        for i in range(start + 1, len(lines)):
            if lines[i].strip() == "---":
                return start, i
    return None


def render_keywords(words: list[str]) -> list[str]:
    return ["keywords:\n"] + [f"  - {w}\n" for w in words]


def skill_keywords_status(skill: str) -> str:
    """'ok' | 'missing' | 'differs' for one skill's keywords block."""
    path = AGENTS_SKILLS / skill / "SKILL.md"
    if not path.exists():
        return "missing-file"
    text = path.read_text()
    fm = frontmatter_lines(text)
    if fm is None:
        return "no-frontmatter"
    lines, _, _ = fm
    span = keywords_block_span(lines)
    want = render_keywords(KEYWORDS[skill])
    if span is None:
        return "missing"
    have = lines[span[0]:span[1]]
    return "ok" if have == want else "differs"


def apply_keywords(skill: str) -> bool:
    path = AGENTS_SKILLS / skill / "SKILL.md"
    text = path.read_text()
    lines = text.splitlines(keepends=True)
    want = render_keywords(KEYWORDS[skill])
    span = keywords_block_span(lines)
    if span is not None and lines[span[0]:span[1]] == want:
        return False
    if span is not None:
        lines[span[0]:span[1]] = want
    else:
        # Insert right after the `description:` line, matching the
        # committed layout (keywords directly follow description).
        insert_at = None
        for i, line in enumerate(lines[:30]):
            if line.startswith("description:"):
                insert_at = i + 1
                break
        if insert_at is None:
            raise SystemExit(f"{skill}: no description line in frontmatter")
        lines[insert_at:insert_at] = want
    path.write_text("".join(lines))
    return True


def expected_links() -> list[tuple[str, str, str]]:
    """(link_dir, skill, target) for every skill in .agents/skills."""
    out = []
    for skill_dir in sorted(AGENTS_SKILLS.iterdir()):
        if not skill_dir.is_dir() or skill_dir.name == "skills-tree-quarantine":
            continue
        for link_dir, prefix in LINK_DIRS.items():
            out.append((link_dir, skill_dir.name, f"{prefix}/{skill_dir.name}"))
    return out


def link_problems() -> list[str]:
    problems = []
    for link_dir, skill, target in expected_links():
        p = ROOT / link_dir / skill
        if not p.is_symlink():
            problems.append(f"{link_dir}/{skill}: not a symlink")
        elif os_readlink(p) != target:
            problems.append(f"{link_dir}/{skill}: -> {os_readlink(p)} (want {target})")
    return problems


def unexpected_link_entries() -> list[Path]:
    """Entries in link dirs that are not an expected skill symlink."""
    expected = {(ld, s) for ld, s, _ in expected_links()}
    out = []
    for link_dir in LINK_DIRS:
        d = ROOT / link_dir
        if not d.is_dir():
            continue
        for entry in sorted(d.iterdir()):
            if (link_dir, entry.name) not in expected:
                out.append(entry)
    return out


def os_readlink(p: Path) -> str:
    import os
    return os.readlink(p)


def apply_links() -> list[str]:
    actions = []
    ts = time.strftime("%Y%m%d-%H%M%S")
    for link_dir, skill, target in expected_links():
        p = ROOT / link_dir / skill
        p.parent.mkdir(parents=True, exist_ok=True)
        if p.is_symlink():
            if os_readlink(p) != target:
                p.unlink()
                p.symlink_to(target)
                actions.append(f"relink {link_dir}/{skill}")
            continue
        if p.exists() or p.is_symlink():
            qdir = QUARANTINE / ts / link_dir
            qdir.mkdir(parents=True, exist_ok=True)
            shutil.move(str(p), qdir / skill)
            actions.append(f"quarantined {link_dir}/{skill} -> {qdir.relative_to(ROOT)}/{skill}")
        p.symlink_to(target)
        actions.append(f"link {link_dir}/{skill}")
    for entry in unexpected_link_entries():
        rel = entry.relative_to(ROOT)
        qdir = QUARANTINE / ts / entry.parent.relative_to(ROOT)
        qdir.mkdir(parents=True, exist_ok=True)
        shutil.move(str(entry), qdir / entry.name)
        actions.append(f"quarantined stray {rel} -> {qdir.relative_to(ROOT)}/{entry.name}")
    return actions


def cmd_check() -> int:
    bad = []
    for skill in KEYWORDS:
        st = skill_keywords_status(skill)
        if st != "ok":
            bad.append(f"keywords {skill}: {st}")
    bad.extend(link_problems())
    bad.extend(f"{e.relative_to(ROOT)}: unexpected entry"
               for e in unexpected_link_entries())
    if bad:
        for b in bad:
            print(f"DRIFT: {b}", file=sys.stderr)
        print("run `scripts/skills-tree.py apply` (after `bunx skills` ops) "
              "or restore symlinks per docs/development.md", file=sys.stderr)
        return 1
    print("skills tree OK")
    return 0


def cmd_apply() -> int:
    changed = []
    for skill in KEYWORDS:
        if apply_keywords(skill):
            changed.append(f"keywords {skill}")
    actions = apply_links()
    for a in actions:
        print(a)
    print("applied:", ", ".join(changed + actions) if (changed or actions) else "nothing")
    return cmd_check()


def main() -> int:
    if len(sys.argv) != 2 or sys.argv[1] not in {"check", "apply"}:
        print(__doc__, file=sys.stderr)
        return 2
    return cmd_check() if sys.argv[1] == "check" else cmd_apply()


if __name__ == "__main__":
    sys.exit(main())
