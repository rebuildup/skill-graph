"""JSON-file persistence for tasks."""

from __future__ import annotations

import json
import os
import tempfile
from pathlib import Path

from .models import Task

DEFAULT_PATH = Path.home() / ".taskflow" / "tasks.json"


def _default_path() -> Path:
    override = os.environ.get("TASKFLOW_DB")
    return Path(override) if override else DEFAULT_PATH


def load_tasks(path: Path | None = None) -> list[Task]:
    p = path or _default_path()
    if not p.exists():
        return []
    data = json.loads(p.read_text())
    return [Task.from_dict(item) for item in data]


def save_tasks(tasks: list[Task], path: Path | None = None) -> None:
    p = path or _default_path()
    p.parent.mkdir(parents=True, exist_ok=True)
    payload = json.dumps([t.to_dict() for t in tasks], indent=2)
    fd, tmp = tempfile.mkstemp(dir=str(p.parent), suffix=".tmp")
    try:
        with os.fdopen(fd, "w") as f:
            f.write(payload)
        os.replace(tmp, p)
    except BaseException:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise
