"""Reminder computation for upcoming and overdue tasks."""

from __future__ import annotations

from datetime import datetime, timedelta, timezone

from .models import Task


def _as_utc(value: datetime) -> datetime:
    """Return an aware UTC datetime suitable for comparison.

    Naive values are interpreted as local wall-clock time (the same frame as
    ``datetime.now()``), so naive and offset-aware due times can be compared
    without raising ``TypeError``.
    """
    if value.tzinfo is None:
        value = value.astimezone()
    return value.astimezone(timezone.utc)


def _resolve_now(now: datetime | None) -> datetime:
    return _as_utc(now if now is not None else datetime.now())


def due_soon(tasks: list[Task], *, hours: int = 24, now: datetime | None = None) -> list[Task]:
    """Tasks due within `hours` that are not done."""
    current = _resolve_now(now)
    horizon = current + timedelta(hours=hours)
    return [
        t
        for t in tasks
        if not t.done and t.due_at is not None and current <= _as_utc(t.due_at) <= horizon
    ]


def overdue(tasks: list[Task], *, now: datetime | None = None) -> list[Task]:
    current = _resolve_now(now)
    return [
        t for t in tasks if not t.done and t.due_at is not None and _as_utc(t.due_at) < current
    ]


def reminder_lines(tasks: list[Task], *, now: datetime | None = None) -> list[str]:
    current = _resolve_now(now)
    lines = []
    for t in overdue(tasks, now=current):
        lines.append(f"OVERDUE {t.id}: {t.title} (due {t.due_at})")
    for t in due_soon(tasks, now=current):
        lines.append(f"DUE SOON {t.id}: {t.title} (due {t.due_at})")
    return lines
