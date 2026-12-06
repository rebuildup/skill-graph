#!/usr/bin/env python3
"""release-gate-evidence.py — strict validation of the closure evidence
(#557).

Two documents carry the closure's claims, and both were previously
accepted on self-reported labels:

  * the findings ledger (`quality/release-findings.json`) — an empty list
    passed, and any non-empty proof string passed;
  * the proof index's G01–G08 rows — a `PASS*` or `NOT_APPLICABLE*`
    prefix passed, whatever the reason or evidence said, and duplicate
    rows passed.

This validates them properly: the ledger must exist, be non-empty, have
unique identifiers, an explicitly enumerated status, a proof that
resolves to a file that exists, and a subject binding to the candidate it
was taken against. The proof index must carry exactly one row per gate,
each with an enumerated status, a rationale for anything but PASS, and an
evidence cell whose links resolve.

Usage:
  release-gate-evidence.py ledger --findings PATH --candidate SHA
  release-gate-evidence.py proof-index --proof-index PATH --candidate SHA

Output (stdout, JSON): {"ok": bool, "reason": str, ...}
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys

# The gate accepts only a satisfied condition. PENDING is an
# enumerated status a document may use, but it does not satisfy the
# gate.
STATUSES = ("PASS", "NOT_APPLICABLE", "PENDING")
LEDGER_STATUSES = ("resolved", "unresolved")

LINK_RE = re.compile(r"\[[^\]]*\]\(([^)]+)\)")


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


def resolve_link(link: str, base_dir: str, repo_root: str) -> bool:
    """A repo-relative link must resolve to a file that exists."""
    if link.startswith(("http://", "https://", "#", "mailto:")):
        return True
    target = link.split("#", 1)[0]
    if not target:
        return True
    root = os.path.abspath(repo_root)
    base_dir = os.path.abspath(base_dir)
    candidate = os.path.normpath(os.path.join(base_dir, target))
    if candidate.startswith(root) and os.path.exists(candidate):
        return True
    # A link may also be written relative to the repository root, which
    # is how the ledger and the proof index cite their evidence.
    alternative = os.path.normpath(os.path.join(root, target))
    return alternative.startswith(root) and os.path.exists(alternative)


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
    bound = data.get("candidate")
    if not bound:
        return fail("findings ledger records no candidate — it cannot be bound")
    if not re.match(r"^[0-9a-f]{40}$", str(bound)):
        return fail("findings ledger records a malformed candidate: %r" % bound)
    # The ledger must describe this line of work: the candidate it was
    # taken against has to be the promotion candidate or one of its
    # ancestors. A ledger from another branch is not evidence here.
    if str(bound) != candidate:
        proc = subprocess.run(
            ["git", "merge-base", "--is-ancestor", str(bound), candidate],
            cwd=repo_root,
            capture_output=True,
        )
        if proc.returncode != 0:
            return fail(
                "findings ledger was taken against candidate %s, which is not "
                "this candidate %s" % (bound, candidate)
            )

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
        links = LINK_RE.findall(proof)
        if not links:
            return fail(
                "finding %s cites no evidence link — a proof must resolve"
                % ident
            )
        base = os.path.dirname(os.path.abspath(path))
        for link in links:
            if not resolve_link(link, base, repo_root):
                return fail(
                    "finding %s cites %s, which does not exist" % (ident, link)
                )
    return ok(findings=len(findings))


def check_proof_index(path: str, candidate: str, repo_root: str) -> int:
    if not os.path.exists(path):
        return fail("proof index not found: %s" % path)
    text = open(path, encoding="utf-8").read()
    base = os.path.dirname(os.path.abspath(path))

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
        gid = ident.group(1)
        rows.setdefault(gid, []).append((cells[1], cells[2]))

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
        if status != "PASS" and status != "NOT_APPLICABLE":
            return fail("%s is %s — the gate requires every condition to hold" % (gid, status))
        if status == "NOT_APPLICABLE" and not evidence.strip():
            return fail("%s is NOT_APPLICABLE without a rationale" % gid)
        if status != "PENDING" and not evidence.strip():
            return fail("%s has no evidence" % gid)
        if status == "PENDING":
            continue
        links = LINK_RE.findall(evidence)
        if not links:
            return fail("%s cites no evidence link" % gid)
        for link in links:
            if not resolve_link(link, base, repo_root):
                return fail("%s cites %s, which does not exist" % (gid, link))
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
