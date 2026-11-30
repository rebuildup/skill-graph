"""Task data model."""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime


@dataclass
class Task:
    id: str
    title: str
    notes: str = ""
    done: bool = False
    created_at: datetime = field(default_factory=datetime.now)
    due_at: datetime | None = None
    tags: list[str] = field(default_factory=list)

    def to_dict(self) -> dict:
        return {
            "id": self.id,
            "title": self.title,
            "notes": self.notes,
            "done": self.done,
            "created_at": self.created_at.isoformat(),
            "due_at": self.due_at.isoformat() if self.due_at else None,
            "tags": list(self.tags),
        }

    @classmethod
    def from_dict(cls, data: dict) -> "Task":
        return cls(
            id=data["id"],
            title=data["title"],
            notes=data.get("notes", ""),
            done=data.get("done", False),
            created_at=datetime.fromisoformat(data["created_at"]),
            due_at=(
                datetime.fromisoformat(data["due_at"]) if data.get("due_at") else None
            ),
            tags=list(data.get("tags", [])),
        )
