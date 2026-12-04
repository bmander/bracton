"""Where something was written, and what is said about it.

A place reads as it always did, `fica.brac:12`, and a message about it as `fica.brac:12: text`.
Both are text, and print as text; they also keep the file, so that nothing has to work out
which `fica.brac` was meant.
"""

from __future__ import annotations

from pathlib import Path


class Where(str):
    """A line of a file."""
    path: Path
    line: int                   # from 1

    def __new__(cls, path: Path, line: int):
        self = super().__new__(cls, f"{path.name}:{line}")
        self.path, self.line = path, line
        return self

    def __reduce__(self):                   # so that one can be sent to another process
        return (Where, (self.path, self.line))


class Said(str):
    """A message about a place: a warning, say. `where` is None if the place is not known."""
    where: Where | None
    text: str                   # the message without its place

    def __new__(cls, where, text: str):
        self = super().__new__(cls, f"{where}: {text}")
        self.where = where if isinstance(where, Where) else None
        self.text = text if self.where else str(self)
        self._made_of = (where, text)
        return self

    def __reduce__(self):                   # so that one can be sent to another process
        return (Said, self._made_of)
