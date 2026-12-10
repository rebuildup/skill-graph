#!/usr/bin/env python3
"""gh stub for the closure gate tests.

Serves the GraphQL responses the gate reads, from environment knobs, so
every counter-example can be expressed without network access:

  SG_GATE_FAIL          api | malformed | nocursor  — the enumeration fails
  SG_GATE_ISSUE_PAGES   number of issue pages (default 1)
  SG_GATE_OPEN_ISSUES   comma-separated issue numbers on the first page
  SG_GATE_PR_PAGES      number of pull request pages (default 1)
  SG_GATE_PRS           total pull requests across those pages
  SG_GATE_THREAD_PAGES  number of thread pages per pull request (default 1)
  SG_GATE_UNRESOLVED    comma-separated "<pr>:<path>" threads left unresolved
  SG_GATE_OUTDATED      comma-separated "<pr>:<path>" threads left outdated
  SG_GATE_APPROVALS     JSON array of {author:{login},body} comments
  SG_GATE_OWNER         login the approval must come from
"""
from __future__ import annotations

import json
import os
import sys


def knob(name: str, default: str) -> str:
    return os.environ.get(name, default)


def list_of(name: str) -> list[str]:
    raw = knob(name, "").strip()
    return [x for x in raw.split(",") if x]


def parse_args(argv: list[str]) -> tuple[str, dict]:
    query = ""
    kv: dict[str, str] = {}
    i = 0
    while i < len(argv):
        arg = argv[i]
        if arg in ("-f", "-F") and i + 1 < len(argv):
            value = argv[i + 1]
            key, _, val = value.partition("=")
            if key == "query":
                query = val
            else:
                kv[key] = val
            i += 2
            continue
        i += 1
    return query, kv


def page(nodes: list, has_next: bool, cursor: str) -> dict:
    return {"nodes": nodes, "pageInfo": {"hasNextPage": has_next, "endCursor": cursor}}


def issue_response(after: str) -> dict:
    pages = int(knob("SG_GATE_ISSUE_PAGES", "1"))
    index = 0 if not after else int(after.rsplit("_", 1)[-1])
    if index >= pages:
        return {"data": {"repository": {"issues": page([], False, "")}}}
    nodes = []
    if index == 0:
        for number in list_of("SG_GATE_OPEN_ISSUES"):
            nodes.append({"number": int(number), "title": "issue %s" % number})
    return {
        "data": {
            "repository": {
                "issues": page(nodes, index + 1 < pages, "issues_%d" % (index + 1))
            }
        }
    }


def thread_nodes(pr_number: int) -> list:
    nodes = []
    for spec in list_of("SG_GATE_UNRESOLVED"):
        pr, _, path = spec.partition(":")
        if int(pr) == pr_number:
            nodes.append(
                {
                    "isResolved": False,
                    "isOutdated": False,
                    "path": path,
                    "line": 1,
                    "comments": {"nodes": [{"body": "finding", "author": {"login": "reviewer"}}]},
                }
            )
    for spec in list_of("SG_GATE_OUTDATED"):
        pr, _, path = spec.partition(":")
        if int(pr) == pr_number:
            nodes.append(
                {
                    "isResolved": False,
                    "isOutdated": True,
                    "path": path,
                    "line": 1,
                    "comments": {"nodes": [{"body": "stale finding", "author": {"login": "reviewer"}}]},
                }
            )
    return nodes


def pr_response(after: str) -> dict:
    pages = int(knob("SG_GATE_PR_PAGES", "1"))
    total = int(knob("SG_GATE_PRS", "1"))
    index = 0 if not after else int(after.rsplit("_", 1)[-1])
    if index >= pages:
        return {"data": {"repository": {"pullRequests": page([], False, "")}}}
    per_page = -(-total // pages)
    first = index * per_page
    last = min(total, first + per_page)
    nodes = []
    for number in range(first + 1, last + 1):
        nodes.append(
            {
                "number": number,
                "state": "MERGED",
                "title": "pr %s" % number,
                "reviewThreads": page(thread_nodes(number), False, ""),
            }
        )
    return {
        "data": {
            "repository": {
                "pullRequests": page(
                    nodes, index + 1 < pages, "prs_%d" % (index + 1)
                )
            }
        }
    }


def thread_response(kv: dict) -> dict:
    pr_number = int(kv.get("number", "0"))
    pages = int(knob("SG_GATE_THREAD_PAGES", "1"))
    after = kv.get("after", "")
    index = 0 if not after else int(after.rsplit("_", 1)[-1])
    if index >= pages:
        return {
            "data": {
                "repository": {
                    "pullRequest": {"reviewThreads": page([], False, "")}
                }
            }
        }
    # A later page carries the unresolved thread: the first page is empty
    # so a gate that only reads page one sees nothing.
    nodes = thread_nodes(pr_number) if index == pages - 1 else []
    return {
        "data": {
            "repository": {
                "pullRequest": {
                    "reviewThreads": page(
                        nodes, index + 1 < pages, "threads_%d" % (index + 1)
                    )
                }
            }
        }
    }


def comment_response(after: str) -> dict:
    pages = int(knob("SG_GATE_COMMENT_PAGES", "1"))
    index = 0 if not after else int(after.rsplit("_", 1)[-1])
    if index >= pages:
        return {
            "data": {
                "repository": {
                    "issueOrPullRequest": {"comments": page([], False, "")}
                }
            }
        }
    nodes = json.loads(knob("SG_GATE_APPROVALS", "[]")) if index == 0 else []
    return {
        "data": {
            "repository": {
                "issueOrPullRequest": {
                    "comments": page(
                        nodes, index + 1 < pages, "comments_%d" % (index + 1)
                    )
                }
            }
        }
    }


def main() -> int:
    query, kv = parse_args(sys.argv[1:])
    fail_mode = knob("SG_GATE_FAIL", "")
    if fail_mode == "api":
        print("gh: API unavailable", file=sys.stderr)
        return 1
    if fail_mode == "malformed":
        print("not json", file=sys.stdout)
        return 0
    after = kv.get("after", "")

    if "issues(first:" in query:
        payload = issue_response(after)
    elif "pullRequests(first:" in query:
        payload = pr_response(after)
    elif "pullRequest(number:" in query:
        payload = thread_response(kv)
    elif "issueOrPullRequest" in query:
        # `issueOrPullRequest` is a union, so the API refuses a selection
        # made directly on it. The stub refuses it the same way, so a
        # query that would be rejected by GitHub cannot pass here.
        if "on Issue" not in query and "on PullRequest" not in query:
            print(
                json.dumps(
                    {
                        "errors": [
                            {
                                "message": "Selections can't be made directly on "
                                "unions (see selections on IssueOrPullRequest)"
                            }
                        ]
                    }
                )
            )
            return 0
        payload = comment_response(after)
    else:
        print("gh stub: unsupported query", file=sys.stderr)
        return 2

    if fail_mode == "nocursor":
        # Claims another page but hands back no cursor: the enumeration
        # cannot continue, so it is incomplete.
        payload = json.loads(json.dumps(payload).replace('"endCursor": "', '"endCursor": ""'))
    json.dump(payload, sys.stdout)
    return 0


if __name__ == "__main__":
    sys.exit(main())
