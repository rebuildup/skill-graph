from datetime import datetime, timedelta

from taskflow.models import Task
from taskflow.reminders import due_soon, overdue, reminder_lines

NOW = datetime(2026, 11, 30, 12, 0, 0)


def task(tid, due, done=False):
    return Task(id=tid, title=f"task {tid}", done=done, due_at=due)


def test_overdue_lists_past_due():
    t = task("x", NOW - timedelta(hours=2))
    assert overdue([t], now=NOW) == [t]


def test_due_soon_window():
    soon = task("s", NOW + timedelta(hours=5))
    far = task("f", NOW + timedelta(days=3))
    past = task("p", NOW - timedelta(hours=1))
    assert due_soon([soon, far, past], now=NOW) == [soon]


def test_done_tasks_excluded():
    t = task("d", NOW - timedelta(hours=1), done=True)
    assert overdue([t], now=NOW) == []


def test_reminder_lines_format():
    lines = reminder_lines([task("x", NOW - timedelta(hours=1))], now=NOW)
    assert lines and lines[0].startswith("OVERDUE x:")
