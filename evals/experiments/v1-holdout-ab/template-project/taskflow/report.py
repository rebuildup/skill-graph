"""Weekly summary report generation."""

from __future__ import annotations

from collections import Counter
from datetime import datetime, timedelta

from .models import Task


def weekly_summary(tasks: list[Task], *, now: datetime | None = None) -> str:
    now = now or datetime.now()
    week_ago = now - timedelta(days=7)
    completed = [
        t
        for t in tasks
        if t.done and t.created_at >= week_ago
    ]
    still_open = [t for t in tasks if not t.done]
    tag_counts = Counter(tag for t in tasks for tag in t.tags)

    lines = [
        f"# Weekly report ({week_ago.date()} .. {now.date()})",
        "",
        f"Completed this week: {len(completed)}",
        f"Still open: {len(still_open)}",
    ]
    if tag_counts:
        lines.append("")
        lines.append("## Tags")
        for tag, count in tag_counts.most_common():
            lines.append(f"- {tag}: {count}")
    return "\n".join(lines) + "\n"
