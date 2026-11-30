from datetime import datetime, timedelta, timezone

from taskflow.cli import main
from taskflow.models import Task
from taskflow.reminders import due_soon, overdue, reminder_lines

NOW = datetime(2026, 11, 30, 12, 0, 0)
UTC = timezone.utc
JST = timezone(timedelta(hours=9))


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


def test_overdue_with_offset_aware_due():
    now = datetime(2026, 11, 30, 3, 0, tzinfo=UTC)  # 12:00 JST
    due = datetime(2026, 11, 30, 11, 0, tzinfo=JST)  # 02:00 UTC -> past
    t = task("tz", due)
    assert overdue([t], now=now) == [t]
    assert due_soon([t], now=now) == []


def test_due_soon_with_offset_aware_due():
    now = datetime(2026, 11, 30, 3, 0, tzinfo=UTC)  # 12:00 JST
    due = datetime(2026, 11, 30, 13, 0, tzinfo=JST)  # 04:00 UTC -> within window
    t = task("tz", due)
    assert due_soon([t], now=now) == [t]
    assert overdue([t], now=now) == []


def test_naive_now_compares_with_offset_aware_due():
    # The reported CLI shape: a naive local "now" against a parsed --due with
    # an explicit offset. The due is far in the future, so there is nothing to
    # print -- but comparison must not raise TypeError.
    due = datetime.fromisoformat("2030-01-01T00:00:00+09:00")
    assert reminder_lines([task("tz", due)], now=NOW) == []


def test_mixed_naive_and_aware_due_times():
    now = datetime(2026, 11, 30, 3, 0, tzinfo=UTC)
    aware_past = task("aware", datetime(2026, 11, 30, 11, 0, tzinfo=JST))
    naive_past = task("naive", datetime(2026, 11, 20, 0, 0))
    naive_future = task("later", datetime(2027, 1, 1, 0, 0))
    tasks = [aware_past, naive_past, naive_future]
    assert overdue(tasks, now=now) == [aware_past, naive_past]
    assert due_soon(tasks, now=now) == []


def test_cli_remind_with_offset_due_does_not_crash(tmp_path, monkeypatch):
    monkeypatch.setenv("TASKFLOW_DB", str(tmp_path / "tasks.json"))
    assert main(["add", "tz task", "--due", "2030-01-01T00:00:00+09:00"]) == 0
    assert main(["remind"]) == 0


def test_cli_remind_shows_offset_aware_due(tmp_path, monkeypatch, capsys):
    monkeypatch.setenv("TASKFLOW_DB", str(tmp_path / "tasks.json"))
    due = (datetime.now().astimezone() + timedelta(hours=1)).replace(microsecond=0)
    assert main(["add", "soon tz", "--due", due.isoformat()]) == 0
    capsys.readouterr()
    assert main(["remind"]) == 0
    assert "DUE SOON" in capsys.readouterr().out
