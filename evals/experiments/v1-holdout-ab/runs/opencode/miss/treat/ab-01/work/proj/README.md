# taskflow

A small command-line task tracker. Tasks have a title, optional notes,
due time, and tags. State is stored as JSON at `~/.taskflow/tasks.json`
(override with `TASKFLOW_DB`).

## Usage

```sh
pip install -e .
taskflow add "write release notes" --due 2026-12-01T09:00 --tag docs
taskflow list
taskflow done <id>
taskflow remind
taskflow report
```

## Development

```sh
python -m pytest tests/
```
