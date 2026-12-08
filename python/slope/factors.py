from __future__ import annotations
from slope import _slope
from slope._guard import suggest
from slope.errors import UnknownKeyError
from slope.params import Factors

__all__ = ["catalog", "by_key", "keys"]


def catalog() -> dict[str, Factors]:
    return {str(k): Factors._from_raw(d) for k, d in _slope.factors_catalog()}


def keys() -> tuple[str, ...]:
    return tuple((str(k) for k, _ in _slope.factors_catalog()))


def by_key(key: str) -> Factors:
    cat = catalog()
    if key not in cat:
        raise UnknownKeyError(
            f"no partial-factor set {key!r} ({', '.join(cat)}){suggest(str(key), cat)}"
        )
    return cat[key]
