# taskflow design notes

- Storage: single JSON file, atomic replace on write (`store.py`).
- Reminders are computed on demand; nothing is scheduled.
- The weekly report is a plain-text summary printed to stdout.
- CLI is argparse-based; no third-party runtime dependencies.
