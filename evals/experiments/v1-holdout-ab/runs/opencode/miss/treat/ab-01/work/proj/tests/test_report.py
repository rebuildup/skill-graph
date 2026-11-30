from datetime import datetime, timedelta

from taskflow.models import Task
from taskflow.report import weekly_summary

NOW = datetime(2026, 11, 30, 12, 0, 0)


def test_summary_counts():
    tasks = [
        Task(id="a", title="old done", done=True, created_at=NOW - timedelta(days=30)),
        Task(id="b", title="new open", created_at=NOW - timedelta(days=1), tags=["work"]),
    ]
    out = weekly_summary(tasks, now=NOW)
    assert "Still open: 1" in out
    assert "work: 1" in out
