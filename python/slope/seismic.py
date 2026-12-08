from __future__ import annotations
from collections.abc import Iterator, Mapping
from typing import Generic, TypeVar
from slope import _slope
from slope._enums import Choice, RetainingWall, Topography, coerce
from slope.errors import ModelError, NotFoundError

__all__ = [
    "R_SLOPE",
    "R_RETAINING",
    "TOPOGRAPHIC",
    "VERTICAL_RATIO_THRESHOLD",
    "KV_RATIO_HIGH",
    "KV_RATIO_LOW",
    "Table",
]
C = TypeVar("C", bound=Choice)


class Table(Mapping[C, float], Generic[C]):
    def __init__(
        self, choice: type[C], rows: list[tuple[str, float]], name: str
    ) -> None:
        self._choice = choice
        self._name = name
        self._by: dict[C, float] = {choice(str(k)): float(v) for k, v in rows}
        missing = set(choice) - set(self._by)
        if missing:
            raise NotFoundError(
                f"{name}: the kernel has no value for {sorted((m.value for m in missing))}"
            )

    def __getitem__(self, key: C | str) -> float:
        try:
            return self._by[
                coerce(self._choice, key, f"slope.seismic.{self._name}[...]")
            ]
        except ModelError as e:
            raise NotFoundError(
                str(e), kind=self._choice.__name__, id=str(key)
            ) from None

    def __iter__(self) -> Iterator[C]:
        return iter(self._by)

    def __len__(self) -> int:
        return len(self._by)

    def __repr__(self) -> str:
        return (
            f"<slope.seismic.{self._name}: "
            + ", ".join((f"{k.value}={v:g}" for k, v in self._by.items()))
            + ">"
        )


_T = _slope.seismic_tables()
R_SLOPE: float = float(_T["r_slope"])
R_RETAINING: Table[RetainingWall] = Table(
    RetainingWall, list(_T["r_retaining"]), "R_RETAINING"
)
TOPOGRAPHIC: Table[Topography] = Table(
    Topography, list(_T["topographic"]), "TOPOGRAPHIC"
)
VERTICAL_RATIO_THRESHOLD: float = float(_T["vertical_ratio_threshold"])
KV_RATIO_HIGH: float = float(_T["kv_ratio_high"])
KV_RATIO_LOW: float = float(_T["kv_ratio_low"])
del _T


def __dir__() -> list[str]:
    return sorted(__all__)
