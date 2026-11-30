# Contributing

- Run `python -m pytest tests/` before opening a PR; all tests must pass.
- Keep the CLI dependency-free; do not add runtime dependencies without
  an ADR.
- Storage format changes must keep `tasks.json` backward compatible or
  ship a migration in the same change.
- Small, focused diffs. One concern per PR.
