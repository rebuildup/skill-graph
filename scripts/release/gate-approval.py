#!/usr/bin/env python3
"""scripts/release/gate-approval.py — verify an owner's explicit approval for a
final release (#557).

A free-text dispatch input is not evidence: any string would pass it. The
approval must therefore be an actual decision by the repository owner,
recorded in a comment that binds the exact subject:

    APPROVE
    scope:    final-release | authorized-recovery
    candidate: <40-hex commit sha>
    manifest: <64-hex sha256 of the approved freeze manifest>
    proof:     <40-hex commit sha of the proof revision>

The comment must be authored by the repository owner. A missing approval,
one by anyone else, one that names a different candidate, manifest or proof
revision, or one that is only implied rather than stated, all deny.

Usage:
  scripts/release/gate-approval.py --repo owner/name --issue <number>
                           --candidate <sha> --manifest-sha256 <sha256>
                           --proof <sha> [--owner <login>]

Output (stdout, JSON): {"ok": bool, "reason": str, "approver": str, ...}
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys

COMMENT_QUERY = """
query($owner:String!,$name:String!,$number:Int!%(after_decl)s){
  repository(owner:$owner,name:$name){
    issueOrPullRequest(number:$number){
      ... on Issue { comments(first:100%(after_arg)s){%(fields)s} }
      ... on PullRequest { comments(first:100%(after_arg)s){%(fields)s} }
    }
  }
}
"""

COMMENT_FIELDS = """
        nodes{author{login} body createdAt}
        pageInfo{hasNextPage endCursor}
"""


def comment_query(with_after: bool) -> str:
    """The comments query, with or without a cursor.

    `issueOrPullRequest` is a UNION, so `comments` cannot be selected on
    it directly — the API answers "Selections can't be made directly on
    unions" and the approval could never be read. The selection therefore
    goes through an inline fragment per member. The cursor variable is
    declared only when it is used, because an unused variable is an error
    in its own right.
    """
    return COMMENT_QUERY % {
        "after_decl": ",$after:String" if with_after else "",
        "after_arg": ",after:$after" if with_after else "",
        "fields": COMMENT_FIELDS,
    }


def graphql(query: str, variables: dict) -> dict:
    cmd = ["gh", "api", "graphql", "-f", f"query={query}"]
    for key, value in variables.items():
        cmd += ["-F", f"{key}={value}"]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode != 0:
        raise RuntimeError(
            "gh api graphql failed: %s" % (proc.stderr.strip() or "no stderr")
        )
    try:
        payload = json.loads(proc.stdout)
    except json.JSONDecodeError as exc:
        raise RuntimeError("gh api graphql returned malformed JSON: %s" % exc)
    if payload.get("errors"):
        raise RuntimeError(
            "gh api graphql returned errors: %s"
            % json.dumps(payload["errors"], ensure_ascii=False)
        )
    return payload["data"]


def repo_owner(repo: str) -> str:
    owner = repo.split("/", 1)[0]
    proc = subprocess.run(
        ["gh", "api", f"repos/{repo}", "--jq", ".owner.login"],
        capture_output=True,
        text=True,
    )
    if proc.returncode == 0 and proc.stdout.strip():
        return proc.stdout.strip()
    return owner


def collect_comments(owner: str, name: str, number: int) -> list[dict]:
    comments: list[dict] = []
    after: str | None = None
    while True:
        variables = {"owner": owner, "name": name, "number": number}
        if after:
            variables["after"] = after
        data = graphql(comment_query(bool(after)), variables)
        block = data["repository"]["issueOrPullRequest"]["comments"]
        nodes = block.get("nodes")
        info = block.get("pageInfo")
        if not isinstance(nodes, list) or not isinstance(info, dict):
            raise RuntimeError("malformed comment page")
        comments.extend(nodes)
        if not info.get("hasNextPage"):
            break
        cursor = info.get("endCursor")
        if not cursor:
            raise RuntimeError(
                "comment pagination reported more pages without a cursor"
            )
        after = cursor
    return comments


def parse_approval(body: str) -> dict | None:
    """Extract an approval block, or None when the comment states none."""
    if not re.search(r"(?m)^\s*APPROVE\s*$", body):
        return None
    fields: dict[str, str] = {}
    scope = re.search(r"(?m)^\s*scope:\s*(final-release|authorized-recovery)\s*$", body)
    if not scope:
        return None
    fields["scope"] = scope.group(1)
    for key in ("candidate", "manifest", "proof"):
        match = re.search(r"(?m)^\s*%s:\s*([0-9a-f]{40,64})\s*$" % key, body)
        if not match:
            return None
        fields[key] = match.group(1)
    return fields


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", required=True)
    ap.add_argument(
        "--issue",
        required=True,
        help="the issue or pull request number, with or without a leading '#'",
    )
    ap.add_argument("--candidate", required=True)
    ap.add_argument("--manifest-sha256", required=True)
    ap.add_argument("--proof", required=True)
    ap.add_argument("--owner", default=None)
    ap.add_argument("--scope", default="final-release")
    args = ap.parse_args()

    number_text = str(args.issue).strip().lstrip("#")
    if not number_text.isdigit():
        print("bad --issue: expected a number, got %r" % args.issue, file=sys.stderr)
        return 2
    issue_number = int(number_text)

    if "/" not in args.repo:
        print("bad --repo, expected owner/name", file=sys.stderr)
        return 2
    owner_login, name = args.repo.split("/", 1)
    approver = args.owner or repo_owner(args.repo)

    result = {"ok": False, "reason": "", "approver": approver, "issue": issue_number}

    try:
        comments = collect_comments(owner_login, name, issue_number)
    except Exception as exc:  # noqa: BLE001 - any failure denies
        result["reason"] = "the approval could not be read: %s" % exc
        json.dump(result, sys.stdout)
        sys.stdout.write("\n")
        return 1

    owners = [c for c in comments if (c.get("author") or {}).get("login") == approver]
    approvals = []
    for comment in owners:
        parsed = parse_approval(comment.get("body") or "")
        if parsed:
            approvals.append((comment, parsed))

    if not approvals:
        result["reason"] = (
            "no approval by %s in issue or pull request #%s"
            % (approver, issue_number)
        )
        json.dump(result, sys.stdout)
        sys.stdout.write("\n")
        return 1

    for comment, parsed in reversed(approvals):
        if parsed["candidate"] != args.candidate:
            continue
        if parsed["manifest"] != args.manifest_sha256:
            continue
        if parsed["proof"] != args.proof:
            continue
        if parsed["scope"] != args.scope:
            continue
        result["ok"] = True
        result["reason"] = ""
        result["approval"] = {
            "candidate": parsed["candidate"],
            "manifest": parsed["manifest"],
            "proof": parsed["proof"],
            "createdAt": comment.get("createdAt"),
        }
        json.dump(result, sys.stdout)
        sys.stdout.write("\n")
        return 0

    latest = approvals[-1][1]
    result["reason"] = (
        "the approval in #%s does not bind this subject "
        "(candidate %s / manifest %s / proof %s)"
        % (
            issue_number,
            latest.get("candidate"),
            (latest.get("manifest") or "")[:12],
            latest.get("proof"),
        )
    )
    json.dump(result, sys.stdout)
    sys.stdout.write("\n")
    return 1


if __name__ == "__main__":
    sys.exit(main())
