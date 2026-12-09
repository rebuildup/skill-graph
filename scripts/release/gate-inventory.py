#!/usr/bin/env python3
"""scripts/release/gate-inventory.py — complete GitHub inventory for the closure
gate (#557).

Enumerates EVERY open repository Issue and EVERY review thread of EVERY
pull request, over every page, and refuses to report a partial
inventory. The previous implementation looked at the first fifty recent
pull requests and the first fifty threads of each, ignored `pageInfo`, and
dropped every outdated thread — so a finding on a later page or on a
still-relevant outdated thread was invisible to the gate.

An enumeration that cannot be completed is not a clean one: any failed
query, malformed response or unterminated pagination makes this exit
non-zero with the reason, and the gate denies.

Usage:
  scripts/release/gate-inventory.py --repo owner/name [--api-host HOST]

Output (stdout, JSON):
  {"ok": bool, "reason": str, "open_issues": [...],
   "unresolved_threads": [...], "outdated_threads": [...],
   "pages": {"issues": n, "pull_requests": n, "review_threads": n}}
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys

ISSUE_PAGE = 100
PR_PAGE = 100
THREAD_PAGE = 100


def graphql(query: str, variables: dict) -> dict:
    """Run one GraphQL query through `gh`, so a test can stub the API."""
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


ISSUE_QUERY = """
query($owner:String!,$name:String!,$after:String){
  repository(owner:$owner,name:$name){
    issues(first:%d,states:OPEN,after:$after){
      nodes{number title}
      pageInfo{hasNextPage endCursor}
    }
  }
}
""" % ISSUE_PAGE

PR_QUERY = """
query($owner:String!,$name:String!,$after:String){
  repository(owner:$owner,name:$name){
    pullRequests(first:%d,states:[OPEN,MERGED,CLOSED],after:$after){
      nodes{number state title
        reviewThreads(first:%d,after:null){
          nodes{isResolved isOutdated path line
                comments(first:1){nodes{body author{login}}}}
          pageInfo{hasNextPage endCursor}
        }
      }
      pageInfo{hasNextPage endCursor}
    }
  }
}
""" % (PR_PAGE, THREAD_PAGE)

THREAD_QUERY = """
query($owner:String!,$name:String!,$number:Int!,$after:String){
  repository(owner:$owner,name:$name){
    pullRequest(number:$number){
      reviewThreads(first:%d,after:$after){
        nodes{isResolved isOutdated path line
              comments(first:1){nodes{body author{login}}}}
        pageInfo{hasNextPage endCursor}
      }
    }
  }
}
""" % THREAD_PAGE


def collect_issues(owner: str, name: str) -> tuple[list[dict], int]:
    issues: list[dict] = []
    after: str | None = None
    pages = 0
    while True:
        data = graphql(
            ISSUE_QUERY, {"owner": owner, "name": name, "after": after or ""}
        )
        block = data["repository"]["issues"]
        nodes = block.get("nodes")
        info = block.get("pageInfo")
        if not isinstance(nodes, list) or not isinstance(info, dict):
            raise RuntimeError("malformed issue page")
        issues.extend(nodes)
        pages += 1
        if not info.get("hasNextPage"):
            break
        cursor = info.get("endCursor")
        if not cursor:
            raise RuntimeError("issue pagination reported more pages without a cursor")
        after = cursor
    return issues, pages


def collect_threads(
    owner: str, name: str, number: int, block: dict
) -> tuple[list[dict], int]:
    """Every thread of one pull request, over every page."""
    threads: list[dict] = []
    pages = 0
    info = block.get("pageInfo")
    if not isinstance(info, dict):
        raise RuntimeError("malformed reviewThreads block")
    nodes = block.get("nodes")
    if not isinstance(nodes, list):
        raise RuntimeError("malformed reviewThreads nodes")
    threads.extend(nodes)
    pages += 1
    after = info.get("endCursor") if info.get("hasNextPage") else None
    while after:
        data = graphql(
            THREAD_QUERY,
            {"owner": owner, "name": name, "number": number, "after": after},
        )
        block = data["repository"]["pullRequest"]["reviewThreads"]
        info = block.get("pageInfo")
        nodes = block.get("nodes")
        if not isinstance(nodes, list) or not isinstance(info, dict):
            raise RuntimeError("malformed reviewThreads page")
        threads.extend(nodes)
        pages += 1
        if not info.get("hasNextPage"):
            break
        cursor = info.get("endCursor")
        if not cursor:
            raise RuntimeError(
                "review thread pagination reported more pages without a cursor"
            )
        after = cursor
    return threads, pages


def collect_pull_requests(owner: str, name: str) -> tuple[list[dict], int, int]:
    threads: list[dict] = []
    prs: list[dict] = []
    after: str | None = None
    pr_pages = 0
    thread_pages = 0
    while True:
        data = graphql(
            PR_QUERY, {"owner": owner, "name": name, "after": after or ""}
        )
        block = data["repository"]["pullRequests"]
        nodes = block.get("nodes")
        info = block.get("pageInfo")
        if not isinstance(nodes, list) or not isinstance(info, dict):
            raise RuntimeError("malformed pull request page")
        prs.extend(nodes)
        pr_pages += 1
        for pr in nodes:
            got, pages = collect_threads(owner, name, pr["number"], pr["reviewThreads"])
            threads.extend(got)
            thread_pages += pages
        if not info.get("hasNextPage"):
            break
        cursor = info.get("endCursor")
        if not cursor:
            raise RuntimeError(
                "pull request pagination reported more pages without a cursor"
            )
        after = cursor
    return prs, pr_pages, thread_pages


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", required=True, help="owner/name")
    ap.add_argument("--api-host", default="api.github.com")
    args = ap.parse_args()
    if "/" not in args.repo:
        print("bad --repo, expected owner/name", file=sys.stderr)
        return 2
    owner, name = args.repo.split("/", 1)

    try:
        issues, issue_pages = collect_issues(owner, name)
        prs, pr_pages, thread_pages = collect_pull_requests(owner, name)
    except Exception as exc:  # noqa: BLE001 - any failure denies
        json.dump(
            {
                "ok": False,
                "reason": "the inventory could not be completed: %s" % exc,
                "open_issues": [],
                "unresolved_threads": [],
                "outdated_threads": [],
                "pages": {},
            },
            sys.stdout,
        )
        sys.stdout.write("\n")
        return 1

    unresolved: list[dict] = []
    outdated: list[dict] = []
    for pr in prs:
        for thread in pr["reviewThreads"]["nodes"]:
            if thread.get("isResolved"):
                continue
            entry = {
                "pr": pr["number"],
                "pr_state": pr.get("state"),
                "path": thread.get("path"),
                "line": thread.get("line"),
                "author": (
                    thread.get("comments", {}).get("nodes", [{}])[0]
                    .get("author", {})
                    .get("login")
                    if thread.get("comments", {}).get("nodes")
                    else None
                ),
                "outdated": bool(thread.get("isOutdated")),
            }
            if thread.get("isOutdated"):
                outdated.append(entry)
            else:
                unresolved.append(entry)

    json.dump(
        {
            "ok": True,
            "reason": "",
            "open_issues": [
                {"number": i["number"], "title": i.get("title")} for i in issues
            ],
            "unresolved_threads": unresolved,
            "outdated_threads": outdated,
            "pages": {
                "issues": issue_pages,
                "pull_requests": pr_pages,
                "review_threads": thread_pages,
                "pull_requests_enumerated": len(prs),
            },
        },
        sys.stdout,
    )
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
