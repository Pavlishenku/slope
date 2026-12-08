from __future__ import annotations
from collections.abc import Callable, Sequence
from typing import TYPE_CHECKING, Any

if TYPE_CHECKING:
    from slope._entities import Entity
    from slope.results import Diagnostic
__all__ = [
    "SlopeError",
    "ModelError",
    "GeometryError",
    "UnknownKeyError",
    "NotFoundError",
    "IdKindError",
    "CancelledError",
    "UnitWarning",
]
GEOMETRY_FAMILIES: tuple[str, ...] = ("point.", "region.", "model.", "water.")
GEOMETRY_CODES: tuple[str, ...] = ("stage.geometry_invalid",)
NOT_GEOMETRY: tuple[str, ...] = ("model.tension_crack_invalid",)


class SlopeError(Exception): ...


class ModelError(SlopeError, ValueError):
    def __init__(self, message: str, *, diagnostics: Sequence[Diagnostic] = ()) -> None:
        super().__init__(message)
        self.diagnostics: tuple[Diagnostic, ...] = tuple(diagnostics)


class GeometryError(ModelError):
    def __init__(
        self,
        message: str,
        *,
        code: str,
        entities: Sequence[Entity] = (),
        diagnostics: Sequence[Diagnostic] = (),
    ) -> None:
        super().__init__(message, diagnostics=diagnostics)
        self.code = code
        self.entities: tuple[Entity, ...] = tuple(entities)


class UnknownKeyError(ModelError): ...


class NotFoundError(SlopeError, KeyError):
    def __init__(
        self, message: str, *, kind: str | None = None, id: int | str | None = None
    ) -> None:
        super().__init__(message)
        self.kind = kind
        self.id = id

    def __str__(self) -> str:
        return str(self.args[0]) if self.args else ""


class IdKindError(SlopeError, TypeError): ...


class CancelledError(SlopeError): ...


class UnitWarning(UserWarning): ...


def _geometric(code: str) -> bool:
    return (
        code.startswith(GEOMETRY_FAMILIES)
        and code not in NOT_GEOMETRY
        or code in GEOMETRY_CODES
    )


def _from_extension(
    e: BaseException,
    diagnostics_of: Callable[[Any], tuple[Diagnostic, ...]] | None = None,
    entity_of: Callable[[str, int], Entity] | None = None,
    *,
    entities_of: Callable[[dict[str, Any]], Sequence[Entity]] | None = None,
) -> BaseException:
    from slope import _slope as x

    if isinstance(e, SlopeError):
        return e
    msg = str(e.args[0]) if e.args else str(e)
    if isinstance(e, x._InvalidModelError):
        raw = list(getattr(e, "diagnostics", []))
        diags = diagnostics_of(raw) if diagnostics_of is not None else ()
        geo = [
            d
            for d in raw
            if d["level"] == "error"
            and (
                _geometric(str(d["code"]))
                or (
                    d.get("inner_code") is not None and _geometric(str(d["inner_code"]))
                )
            )
        ]
        if geo:
            first = geo[0]
            code = (
                str(first["inner_code"])
                if first.get("inner_code") is not None
                else str(first["code"])
            )
            if entities_of is not None:
                ents = list(entities_of(first))
            elif entity_of is not None:
                ents = [entity_of(str(k), int(i)) for k, i in first["entities"]]
            else:
                ents = []
            return GeometryError(msg, code=code, entities=ents, diagnostics=diags)
        return ModelError(msg, diagnostics=diags)
    if isinstance(e, x._NotFoundError):
        return NotFoundError(
            msg, kind=getattr(e, "kind", None), id=getattr(e, "id", None)
        )
    if isinstance(e, x._CancelledError):
        return CancelledError(msg)
    if isinstance(e, (x._RequestError, x._SpecError, x._InUseError)):
        return ModelError(msg)
    if isinstance(e, KeyError):
        return NotFoundError(msg)
    if isinstance(e, ValueError):
        return ModelError(msg)
    return e
