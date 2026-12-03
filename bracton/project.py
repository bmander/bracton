"""A project: the directory that holds bracton.toml, and every directory below it.

    use rules.fica

means rules/fica.brac under the project's root, from any file in the project. Nothing is searched
for: a name is one file. A file outside any project is used by its path, in quotes.

bracton.toml says what the project is. Every field is required, and no others are known:

    name = "payroll"                     # a name, as names are written in the language
    description = "What the firm owes"   # one line, for people
    bracton = "0.1"                      # the version of the language its files are written in
"""

from __future__ import annotations

import tomllib
from dataclasses import dataclass
from pathlib import Path

from . import __version__, names

MARKER = "bracton.toml"
SUFFIX = ".brac"
FIELDS = ("name", "description", "bracton")


class ProjectError(Exception):
    pass


@dataclass(frozen=True)
class Project:
    root: Path
    name: str
    description: str
    bracton: str                # "0.1": the language version the files are written in


def is_name(text: str) -> bool:
    return bool(text) and names.scan_name(text, 0) == len(text)


def parts_of(name: str) -> list | None:
    """rules.fica as its parts, or None if it is not a name of names."""
    parts = [names.normal(part) for part in name.split(".")]
    return parts if all(is_name(part) for part in parts) else None


def file(root: Path, parts) -> Path:
    """The one file a dotted name means, in the project with this root."""
    return root.joinpath(*parts[:-1], parts[-1] + SUFFIX)


def find_root(directory: Path) -> Path | None:
    """The nearest directory, from this one upward, that holds bracton.toml."""
    for d in (directory, *directory.parents):
        if (d / MARKER).is_file():
            return d
    return None


def version(text: str) -> tuple:
    return tuple(int(part) for part in text.split(".")[:2])


def read(root: Path) -> Project:
    path = root / MARKER
    try:
        data = tomllib.loads(path.read_text())
    except tomllib.TOMLDecodeError as e:
        raise ProjectError(f"{path}: {e}") from None
    unknown = sorted(set(data) - set(FIELDS))
    if unknown:
        raise ProjectError(f"{path}: {', '.join(unknown)} {'is' if len(unknown) == 1 else 'are'} not "
                           f"known here. The fields are {', '.join(FIELDS)}.")
    for field in FIELDS:
        value = data.get(field)
        if not isinstance(value, str) or not value.strip():
            raise ProjectError(f'{path}: {field} is required, as text in quotes: {field} = "..."')
    if not is_name(data["name"]):
        raise ProjectError(f"{path}: name is a name as the language writes them, of letters, digits "
                           f"and _; not {data['name']!r}")
    wanted = data["bracton"]
    parts = wanted.split(".")
    if len(parts) != 2 or not all(p.isascii() and p.isdigit() for p in parts):
        raise ProjectError(f'{path}: bracton is the version of the language, such as "0.1"; not {wanted!r}')
    if version(wanted) > version(__version__):
        raise ProjectError(f"{path}: this project is written in Bracton {wanted}, and this is "
                           f"Bracton {__version__}")
    return Project(root, data["name"], data["description"], wanted)
