from __future__ import annotations
import contextlib
import contextvars
from collections.abc import Iterator
from typing import Any
from slope import _slope
from slope.errors import ModelError

__all__ = ["options", "Options", "CancelToken"]
_THREADS: contextvars.ContextVar[int | None] = contextvars.ContextVar(
    "slope_threads", default=None
)


def check_threads(n: Any) -> int:
    if isinstance(n, bool) or not isinstance(n, int) or n < 1:
        raise ModelError(f"threads must be an int >= 1, got {n!r}")
    return n


def threads_for(call: int | None) -> int | None:
    return check_threads(call) if call is not None else _THREADS.get()


class Options:
    @contextlib.contextmanager
    def __call__(self, *, threads: int | None = None) -> Iterator[None]:
        token = _THREADS.set(None if threads is None else check_threads(threads))
        try:
            yield
        finally:
            _THREADS.reset(token)

    @property
    def threads(self) -> int | None:
        return _THREADS.get()

    def __repr__(self) -> str:
        return f"<slope.options: threads={self.threads}>"


options = Options()


class CancelToken:
    __slots__ = ("_flag",)

    def __init__(self) -> None:
        self._flag = _slope.CancelFlag()

    def cancel(self) -> None:
        self._flag.set()

    @property
    def cancelled(self) -> bool:
        return bool(self._flag.is_set())

    def __repr__(self) -> str:
        return f"<slope.CancelToken: {('cancelled' if self.cancelled else 'active')}>"
