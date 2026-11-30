"""taskflow command line interface."""

from __future__ import annotations

import argparse
import sys
import uuid
from datetime import datetime

from .models import Task
from .reminders import reminder_lines
from .report import weekly_summary
from .store import load_tasks, save_tasks


def _parse_dt(value: str | None) -> datetime | None:
    if not value:
        return None
    return datetime.fromisoformat(value)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="taskflow")
    sub = parser.add_subparsers(dest="command", required=True)

    add = sub.add_parser("add", help="add a task")
    add.add_argument("title")
    add.add_argument("--notes", default="")
    add.add_argument("--due", dest="due_at", default=None)
    add.add_argument("--tag", action="append", default=[])

    sub.add_parser("list", help="list open tasks")

    done = sub.add_parser("done", help="mark a task done")
    done.add_argument("task_id")

    sub.add_parser("remind", help="show reminders")
    sub.add_parser("report", help="weekly summary")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    tasks = load_tasks()

    if args.command == "add":
        task = Task(
            id=uuid.uuid4().hex[:8],
            title=args.title,
            notes=args.notes,
            due_at=_parse_dt(args.due_at),
            tags=args.tag,
        )
        tasks.append(task)
        save_tasks(tasks)
        print(f"added {task.id}: {task.title}")
        return 0

    if args.command == "list":
        for t in tasks:
            if not t.done:
                due = f" due={t.due_at}" if t.due_at else ""
                print(f"{t.id}  {t.title}{due}")
        return 0

    if args.command == "done":
        for t in tasks:
            if t.id == args.task_id:
                t.done = True
                save_tasks(tasks)
                print(f"done {t.id}")
                return 0
        print(f"no such task: {args.task_id}", file=sys.stderr)
        return 1

    if args.command == "remind":
        for line in reminder_lines(tasks):
            print(line)
        return 0

    if args.command == "report":
        sys.stdout.write(weekly_summary(tasks))
        return 0

    return 2


if __name__ == "__main__":
    raise SystemExit(main())
