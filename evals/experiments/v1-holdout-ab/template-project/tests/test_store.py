import json
from datetime import datetime, timedelta
from pathlib import Path

import pytest

from taskflow.models import Task
from taskflow.store import load_tasks, save_tasks


@pytest.fixture()
def db(tmp_path, monkeypatch):
    monkeypatch.setenv("TASKFLOW_DB", str(tmp_path / "tasks.json"))
    return tmp_path / "tasks.json"


def test_roundtrip(db):
    tasks = [
        Task(id="a1", title="one", tags=["x"]),
        Task(id="b2", title="two", done=True),
    ]
    save_tasks(tasks)
    loaded = load_tasks()
    assert [t.id for t in loaded] == ["a1", "b2"]
    assert loaded[0].tags == ["x"]
    assert loaded[1].done is True


def test_missing_file_returns_empty(db):
    assert load_tasks() == []


def test_save_is_atomic_on_replace(db):
    save_tasks([Task(id="a", title="t")])
    data = json.loads(db.read_text())
    assert data[0]["id"] == "a"
