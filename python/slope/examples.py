from __future__ import annotations
from slope import _slope
from slope._guard import count
from slope._model import Model
from slope.errors import NotFoundError

__all__ = ["titles", "load"]


def titles() -> tuple[str, ...]:
    return tuple((str(t) for t, _ in _slope.examples()))


def load(number: int) -> Model:
    n = count("examples.load", "number", number)
    found = _slope.examples()
    if n > len(found):
        raise NotFoundError(f"no example {n} (1 to {len(found)})", kind="example", id=n)
    return Model._wrap(found[n - 1][1])
