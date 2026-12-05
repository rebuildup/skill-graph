"""Reminder computation for upcoming and overdue tasks."""

from __future__ import annotations

from datetime import datetime, timedelta

from .models import Task


def due_soon(tasks: list[Task], *, hours: int = 24, now: datetime | None = None) -> list[Task]:
    """Tasks due within `hours` that are not done."""
    now = now or datetime.now()
    horizon = now + timedelta(hours=hours)
    return [
        t
        for t in tasks
        if not t.done and t.due_at is not None and now <= t.due_at <= horizon
    ]


def overdue(tasks: list[Task], *, now: datetime | None = None) -> list[Task]:
    now = now or datetime.now()
    return [t for t in tasks if not t.done and t.due_at is not None and t.due_at < now]


def reminder_lines(tasks: list[Task], *, now: datetime | None = None) -> list[str]:
    lines = []
    for t in overdue(tasks, now=now):
        lines.append(f"OVERDUE {t.id}: {t.title} (due {t.due_at})")
    for t in due_soon(tasks, now=now):
        lines.append(f"DUE SOON {t.id}: {t.title} (due {t.due_at})")
    return lines
