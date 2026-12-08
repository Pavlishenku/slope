from __future__ import annotations
import difflib
import functools
import inspect
import math
import warnings
from collections.abc import Callable, Iterable
from typing import Any, TypeVar
from slope.errors import ModelError, UnitWarning

F = TypeVar("F", bound=Callable[..., Any])
_SMALL: dict[str, tuple[str, str, str]] = {
    "unit_weight": ("N/m³", "kN/m³", "e3"),
    "stress": ("Pa", "kPa", "e3"),
    "bond": ("Pa", "kPa", "e3"),
    "gradient": ("Pa/m", "kPa/m", "e3"),
    "line_force": ("N/m", "kN/m", "e3"),
    "force": ("N", "kN", "e3"),
}
_FLOOR = {
    "unit_weight": 100.0,
    "stress": 100.0,
    "bond": 1000.0,
    "gradient": 10.0,
    "line_force": 100.0,
    "force": 1000.0,
}


def suggest(word: str, known: Iterable[str]) -> str:
    known = list(known)
    for k in known:
        if k.lower() == word.lower():
            return f": did you mean '{k}'?"
    close = difflib.get_close_matches(word, known, n=1, cutoff=0.6)
    return f": did you mean '{close[0]}'?" if close else ""


def keywords(fn: F) -> F:
    sig = inspect.signature(fn)
    names = [
        p.name
        for p in sig.parameters.values()
        if p.kind in (p.POSITIONAL_OR_KEYWORD, p.KEYWORD_ONLY) and p.name != "self"
    ]
    takes_kwargs = any((p.kind is p.VAR_KEYWORD for p in sig.parameters.values()))

    @functools.wraps(fn)
    def wrapper(*args: Any, **kwargs: Any) -> Any:
        if not takes_kwargs:
            for k in kwargs:
                if k not in names:
                    raise TypeError(
                        f"{fn.__qualname__}() got an unexpected keyword argument '{k}'{suggest(k, names)}"
                    )
        return fn(*args, **kwargs)

    return wrapper


def checked_class(cls: type) -> type:
    for name, value in list(vars(cls).items()):
        if name.startswith("_") and name != "__init__":
            continue
        if inspect.isfunction(value):
            setattr(cls, name, keywords(value))
    return cls


def number(where: str, name: str, value: Any) -> float:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        try:
            import numpy as np

            if isinstance(value, np.generic) and np.issubdtype(type(value), np.number):
                value = float(value)
            else:
                raise TypeError
        except TypeError:
            raise ModelError(
                f"{where}: {name} must be a number, got {value!r}"
            ) from None
    v = float(value)
    if not math.isfinite(v):
        raise ModelError(f"{where}: {name} must be finite, got {v!r}")
    return v


def positive(where: str, name: str, value: Any) -> float:
    v = number(where, name, value)
    if not v > 0:
        raise ModelError(f"{where}: {name} must be > 0, got {v:g}")
    return v


def non_negative(where: str, name: str, value: Any) -> float:
    v = number(where, name, value)
    if v < 0:
        raise ModelError(f"{where}: {name} must be >= 0, got {v:g}")
    return v


def count(where: str, name: str, value: Any, minimum: int = 1) -> int:
    if isinstance(value, bool) or not isinstance(value, int):
        try:
            import numpy as np

            if isinstance(value, np.integer):
                value = int(value)
            else:
                raise TypeError
        except TypeError:
            raise ModelError(f"{where}: {name} must be an int, got {value!r}") from None
    if value < minimum:
        raise ModelError(f"{where}: {name} must be an int >= {minimum}, got {value!r}")
    return int(value)


def point(where: str, name: str, value: Any) -> tuple[float, float]:
    try:
        x, z = value
    except (TypeError, ValueError):
        raise ModelError(
            f"{where}: {name} must be two numbers (x, z), got {value!r}"
        ) from None
    return (number(where, name, x), number(where, name, z))


def unit_message(where: str, name: str, value: float, quantity: str) -> str | None:
    if quantity == "diameter":
        if value > 2.0:
            return f"{where}: {name} = {value:g} m is implausible for a diameter; slope works in SI (m): did you mean {value:g}e-3 ({value:g} mm)? (slope.units.mm)"
        return None
    unit, meant, factor = _SMALL[quantity]
    if value == 0 or abs(value) >= _FLOOR[quantity]:
        return None
    const = {
        "kN/m³": "kN_m3",
        "kPa": "kPa",
        "kPa/m": "kPa_m",
        "kN/m": "kN_m",
        "kN": "kN",
    }[meant]
    return f"{where}: {name} = {value:g} {unit} is implausible; slope works in SI ({unit}): did you mean {value:g}{factor} ({value:g} {meant})? (slope.units.{const})"


def unit_check(
    where: str, name: str, value: float, quantity: str, stacklevel: int = 3
) -> None:
    msg = unit_message(where, name, value, quantity)
    if msg:
        warnings.warn(msg, UnitWarning, stacklevel=stacklevel + 1)


def angle(
    where: str,
    name: str,
    value: Any,
    *,
    low: float,
    high: float,
    closed_high: bool = False,
) -> float:
    v = number(where, name, value)
    over = v > high if closed_high else v >= high
    if v < low or over:
        deg = 180.0 / math.pi
        hint = ""
        if low * deg <= v <= high * deg:
            hint = f": did you mean {v:g} * slope.units.deg?"
        bracket = "]" if closed_high else ")"
        raise ModelError(
            f"{where}: {name} = {v:g} rad is out of [{low * deg:g}°, {high * deg:g}°{bracket} (slope works in radians){hint}"
        )
    return v
