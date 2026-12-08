from __future__ import annotations
import enum
from typing import Any, TypeVar
from slope._guard import suggest
from slope.errors import ModelError

E = TypeVar("E", bound="Choice")
__all__ = [
    "Choice",
    "Method",
    "SituationKind",
    "LoadNature",
    "PoreKind",
    "InterSliceFunction",
    "SurfaceKind",
    "RadiiKind",
    "ReinforcementKind",
    "Governing",
    "Level",
    "DrawdownProcedure",
    "GridQuantity",
    "PileLimit",
    "RetainingWall",
    "Topography",
    "MechanismKind",
]


class Choice(str, enum.Enum):
    def __str__(self) -> str:
        return str(self.value)

    @classmethod
    def _missing_(cls, value: object) -> Any:
        if isinstance(value, str):
            for m in cls:
                if m.value.lower() == value.lower():
                    return m
        return None


def coerce(cls: type[E], value: Any, where: str) -> E:
    if isinstance(value, cls):
        return value
    if isinstance(value, str):
        try:
            return cls(value)
        except ValueError:
            pass
    allowed = [m.value for m in cls]
    hint = suggest(value, allowed) if isinstance(value, str) else ""
    raise ModelError(
        f"{where}: {value!r} is not a {cls.__name__} ({', '.join(allowed)}){hint}"
    )


class Method(Choice):
    FELLENIUS = "fellenius"
    BISHOP = "bishop"
    JANBU = "janbu"
    SPENCER = "spencer"
    MORGENSTERN_PRICE = "morgenstern_price"
    FELLENIUS_MODIFIED = "fellenius_modified"
    PERTURBATIONS = "perturbations"

    @property
    def label(self) -> str:
        return {
            "fellenius": "Fellenius",
            "bishop": "Bishop",
            "janbu": "Janbu",
            "spencer": "Spencer",
            "morgenstern_price": "Morgenstern-Price",
            "fellenius_modified": "Modified Fellenius",
            "perturbations": "Perturbations",
        }[self.value]


class SituationKind(Choice):
    DURABLE = "durable"
    TRANSIENT = "transient"
    ACCIDENTAL = "accidental"
    SEISMIC = "seismic"


class LoadNature(Choice):
    PERMANENT = "permanent"
    VARIABLE = "variable"


class PoreKind(Choice):
    DRY = "dry"
    LINE = "line"
    RU = "ru"
    GRID = "grid"


class InterSliceFunction(Choice):
    CONSTANT = "constant"
    HALF_SINE = "half_sine"


class SurfaceKind(Choice):
    CIRCLE = "circle"
    POLYLINE = "polyline"


class MechanismKind(Choice):
    LOG_SPIRAL = "log_spiral"
    MULTI_WEDGE = "multi_wedge"


class RadiiKind(Choice):
    AUTO = "auto"
    TANGENT = "tangent"
    THROUGH = "through"
    RANGE = "range"


class ReinforcementKind(Choice):
    NAIL = "nail"
    ANCHOR = "anchor"
    GEOSYNTHETIC = "geosynthetic"
    PILE = "pile"


class Governing(Choice):
    TENSILE = "tensile"
    PULL_OUT = "pull_out"
    SHEAR = "shear"


class GridQuantity(Choice):
    PRESSURE = "pressure"
    HEAD = "head"


class PileLimit(Choice):
    SOIL_PRESSURE = "soil_pressure"
    SHEAR = "shear"
    BENDING = "bending"


class Level(Choice):
    INFO = "info"
    WARNING = "warning"
    ERROR = "error"


class DrawdownProcedure(Choice):
    THREE_STAGE = "three_stage"
    TWO_STAGE = "two_stage"


class RetainingWall(Choice):
    FREE_GRAVITY_WALL = "free_gravity_wall"
    FREE_GRAVITY_WALL_LESS_TOLERANT = "free_gravity_wall_less_tolerant"
    RESTRAINED_WALL = "restrained_wall"


class Topography(Choice):
    ISOLATED_SLOPE = "isolated_slope"
    RIDGE_15_30 = "ridge_15_30"
    RIDGE_ABOVE_30 = "ridge_above_30"
