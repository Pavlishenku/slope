from __future__ import annotations
from typing import Any
from slope._entities import Entity
from slope.params import Calculation, StageAction, _action

__all__ = ["Stage"]


class Stage(Entity):
    __slots__ = ()
    _sort = "stage"

    def _d(self) -> dict[str, Any]:
        d: dict[str, Any] = self._m._call(self._m._raw._stage, self.id)
        return d

    @property
    def name(self) -> str:
        return str(self._d()["name"])

    @property
    def actions(self) -> tuple[StageAction, ...]:
        return tuple((_action(self._m, a) for a in self._d().get("actions", [])))

    @property
    def calculation(self) -> Calculation | None:
        c = self._d().get("calculation")
        return None if c is None else Calculation._from_raw(c)

    def __repr__(self) -> str:
        d = self._d()
        return f"Stage({self.id}, {d['name']!r}, {len(d.get('actions', []))} action(s))"
