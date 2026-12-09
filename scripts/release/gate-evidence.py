#!/usr/bin/env python3
"""scripts/release/gate-evidence.py — strict validation of the closure evidence
(#557).

Two documents carry the closure's claims, and both were previously
accepted on self-reported labels:

  * the findings ledger (`quality/release-findings.json`) — an empty list
    passed, and any non-empty proof string passed;
  * the proof index's G01–G08 rows — a `PASS*` or `NOT_APPLICABLE*`
    prefix passed, whatever the reason or evidence said, and duplicate
    rows passed.

Both are now bound to the candidate that is being promoted, and both
are verified on their RESULT rather than on the existence of a file:

  * a proof must be a repository-relative link that resolves inside the
    candidate's tree — a bare HTTP(S) URL or a fragment is not proof;
  * a finding must additionally state the literal its evidence carries,
    and that literal must be present in the cited file AS IT IS IN THE
    CANDIDATE, so a finding fixed elsewhere does not pass here;
  * a gate row must cite evidence that resolves in the candidate, and a
    NOT_APPLICABLE row must carry a rationale;
  * both documents must declare the subject they describe, and that
    subject must belong to this line of work — an ancestor of the
    candidate, not a commit from another branch.

Usage:
  scripts/release/gate-evidence.py ledger --findings PATH --candidate SHA
  scripts/release/gate-evidence.py proof-index --proof-index PATH --candidate SHA

Output (stdout, JSON): {"ok": bool, "reason": str, ...}
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys

STATUSES = ("PASS", "NOT_APPLICABLE", "PENDING")
LEDGER_STATUSES = ("resolved", "unresolved")
LINK_RE = re.compile(r"\[[^\]]*\]\(([^)]+)\)")
SHA_RE = re.compile(r"^[0-9a-f]{40}$")
SUBJECT_RE = re.compile(r"(?m)^Subject:\s*([0-9a-f]{40})\s*$")


def fail(reason: str, **extra) -> int:
    payload = {"ok": False, "reason": reason}
    payload.update(extra)
    json.dump(payload, sys.stdout)
    sys.stdout.write("\n")
    return 1


def ok(**extra) -> int:
    payload = {"ok": True, "reason": ""}
    payload.update(extra)
    json.dump(payload, sys.stdout)
    sys.stdout.write("\n")
    return 0


def repo_relative_links(text: str) -> list[str]:
    """Links that point into this repository (not a bare URL, not a fragment)."""
    out = []
    for link in LINK_RE.findall(text):
        target = link.split("#", 1)[0].strip()
        if not target:
            continue
        if target.startswith(("http://", "https://", "mailto:", "//")):
            continue
        out.append(target)
    return out


def resolve(repo_root: str, base_dir: str, link: str) -> str | None:
    """The path of a repository-relative link, if it exists in the tree."""
    target = link.split("#", 1)[0].strip()
    if not target:
        return None
    root = os.path.abspath(repo_root)
    # A link may be relative to the document it sits in, or to the
    # repository root — the ledger and the proof index use the latter.
    for base in (base_dir, root):
        candidate = os.path.normpath(os.path.join(base, target))
        # Path containment, not a string prefix: a sibling directory that
        # merely starts with the root's characters is outside the
        # candidate, and its content is not evidence about it.
        try:
            if os.path.commonpath([candidate, root]) != root:
                continue
        except ValueError:
            continue
        if os.path.exists(candidate):
            return candidate
    return None


def in_this_line_of_work(repo_root: str, sha: str, candidate: str) -> bool:
    """True when `sha` is the candidate or one of its ancestors."""
    if sha == candidate:
        return True
    proc = subprocess.run(
        ["git", "merge-base", "--is-ancestor", sha, candidate],
        cwd=repo_root,
        capture_output=True,
    )
    return proc.returncode == 0


def check_ledger(path: str, candidate: str, repo_root: str) -> int:
    if not os.path.exists(path):
        return fail("findings ledger not found: %s" % path)
    try:
        data = json.load(open(path, encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001
        return fail("findings ledger is not readable JSON: %s" % exc)

    findings = data.get("findings")
    if not isinstance(findings, list):
        return fail("findings ledger has no findings list")
    if not findings:
        return fail(
            "findings ledger is empty — an empty inventory is not a "
            "substantiated one"
        )

    subject = data.get("subject")
    if not subject or not SHA_RE.match(str(subject)):
        return fail("findings ledger declares no usable subject")
    if not in_this_line_of_work(repo_root, str(subject), candidate):
        return fail(
            "findings ledger describes subject %s, which is not this line of "
            "work (candidate %s)" % (subject, candidate)
        )

    base = os.path.dirname(os.path.abspath(path))
    seen: set[str] = set()
    for entry in findings:
        if not isinstance(entry, dict):
            return fail("findings ledger holds a malformed entry")
        ident = entry.get("id")
        if not ident:
            return fail("a findings entry has no id")
        if ident in seen:
            return fail("findings ledger repeats the id %s" % ident)
        seen.add(ident)

        status = entry.get("status")
        if status not in LEDGER_STATUSES:
            return fail(
                "finding %s has status %r, expected one of %s"
                % (ident, status, ", ".join(LEDGER_STATUSES))
            )
        if status != "resolved":
            return fail(
                "finding %s is %s — every known finding must be resolved"
                % (ident, status)
            )

        proof = (entry.get("proof") or "").strip()
        if not proof:
            return fail("finding %s has no proof reference" % ident)
        links = repo_relative_links(proof)
        if not links:
            return fail(
                "finding %s cites no repository-relative evidence — a bare URL "
                "or a fragment is not proof" % ident
            )
        resolved = None
        for link in links:
            path_hit = resolve(repo_root, base, link)
            if path_hit:
                resolved = path_hit
                break
        if resolved is None:
            return fail(
                "finding %s cites evidence that does not resolve inside the "
                "candidate: %s" % (ident, ", ".join(links))
            )

        # The RESULT, not the file's existence: the cited file must carry
        # the literal the finding claims, in the candidate's tree.
        expect = entry.get("expect")
        if not expect:
            return fail(
                "finding %s states no expected result — the evidence must "
                "carry the literal the fix produced" % ident
            )
        content = open(resolved, encoding="utf-8", errors="replace").read()
        if expect not in content:
            return fail(
                "finding %s is not resolved in this candidate: %s does not "
                "contain %r"
                % (ident, os.path.relpath(resolved, repo_root), expect)
            )

    # The conditions are the external work the release still waits on.
    # They are tracked in the corrective issue, and each one has to be
    # satisfied — with its own evidence — before a final promotion.
    conditions = data.get("conditions")
    if not isinstance(conditions, list) or not conditions:
        return fail("findings ledger declares no conditions — the outstanding work must be listed")
    for condition in conditions:
        if not isinstance(condition, dict):
            return fail("a condition entry is malformed")
        ident = condition.get("id")
        if not ident:
            return fail("a condition has no id")
        status = condition.get("status")
        if status not in ("outstanding", "satisfied"):
            return fail(
                "condition %s has status %r, expected outstanding or satisfied"
                % (ident, status)
            )
        if not (condition.get("tracker") or "").strip():
            return fail("condition %s names no tracking issue" % ident)
        if status == "outstanding":
            return fail(
                "condition %s is outstanding (tracked in %s) — the gate "
                "requires every condition"
                % (ident, condition.get("tracker"))
            )
        expect = condition.get("expect")
        if not expect:
            return fail("condition %s states no expected evidence" % ident)
        links = repo_relative_links(condition.get("proof") or "")
        hit = None
        for link in links:
            path_hit = resolve(repo_root, base, link)
            if path_hit:
                hit = path_hit
                break
        if hit is None:
            return fail("condition %s cites no evidence that resolves here" % ident)
        content = open(hit, encoding="utf-8", errors="replace").read()
        if expect not in content:
            return fail(
                "condition %s is not satisfied by the candidate: %s does not "
                "contain %r" % (ident, os.path.relpath(hit, repo_root), expect)
            )
    return ok(findings=len(findings), conditions=len(conditions))


def check_proof_index(path: str, candidate: str, repo_root: str) -> int:
    if not os.path.exists(path):
        return fail("proof index not found: %s" % path)
    text = open(path, encoding="utf-8").read()
    base = os.path.dirname(os.path.abspath(path))

    match = SUBJECT_RE.search(text)
    if not match:
        return fail(
            "the proof index declares no subject — the evidence cannot be "
            "bound to the candidate"
        )
    if not in_this_line_of_work(repo_root, match.group(1), candidate):
        return fail(
            "the proof index describes subject %s, which is not this line of "
            "work (candidate %s)" % (match.group(1), candidate)
        )

    rows: dict[str, list[tuple[str, str]]] = {}
    for line in text.split("\n"):
        if not line.startswith("|"):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) < 3:
            continue
        ident = re.match(r"^(G0[1-8])\b", cells[0])
        if not ident:
            continue
        rows.setdefault(ident.group(1), []).append((cells[1], cells[2]))

    missing = [f"G0{n}" for n in range(1, 9) if f"G0{n}" not in rows]
    if missing:
        return fail("the proof index has no row for %s" % ", ".join(missing))
    for gid, entries in rows.items():
        if len(entries) > 1:
            return fail("the proof index repeats the row for %s" % gid)

    for gid in sorted(rows):
        status_cell, evidence = rows[gid][0]
        status = status_cell.strip("*").strip()
        if status not in STATUSES:
            return fail(
                "%s has status %r, expected one of %s"
                % (gid, status, ", ".join(STATUSES))
            )
        if status == "PENDING":
            return fail("%s is PENDING — the gate requires every condition" % gid)
        if status == "NOT_APPLICABLE" and not evidence.strip():
            return fail("%s is NOT_APPLICABLE without a rationale" % gid)
        links = repo_relative_links(evidence)
        if not links:
            return fail(
                "%s cites no repository-relative evidence — a bare URL or a "
                "fragment is not proof" % gid
            )
        if not any(resolve(repo_root, base, link) for link in links):
            return fail(
                "%s cites evidence that does not resolve inside the candidate: %s"
                % (gid, ", ".join(links))
            )
    return ok(rows=len(rows))


def main() -> int:
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="mode", required=True)

    ledger = sub.add_parser("ledger")
    ledger.add_argument("--findings", required=True)
    ledger.add_argument("--candidate", required=True)
    ledger.add_argument("--repo-root", default=".")

    index = sub.add_parser("proof-index")
    index.add_argument("--proof-index", required=True)
    index.add_argument("--candidate", required=True)
    index.add_argument("--repo-root", default=".")

    args = ap.parse_args()
    if args.mode == "ledger":
        return check_ledger(args.findings, args.candidate, args.repo_root)
    return check_proof_index(args.proof_index, args.candidate, args.repo_root)


if __name__ == "__main__":
    sys.exit(main())
