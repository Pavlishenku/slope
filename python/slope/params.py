from __future__ import annotations
import dataclasses
import math
from collections.abc import Sequence
from typing import TYPE_CHECKING, Any, TypeVar, Union, cast
from slope import _guard as g
from slope._enums import InterSliceFunction, Method, RadiiKind, coerce
from slope.errors import GeometryError, ModelError

if TYPE_CHECKING:
    from slope._entities import Region, Reinforcement, Soil, WaterLine
    from slope._model import Model
    from slope._situations import LineLoad, Situation, StripLoad, Water
__all__ = [
    "MohrCoulomb",
    "Undrained",
    "PowerLaw",
    "HoekBrown",
    "Anisotropic",
    "AnisotropicTable",
    "Strength",
    "Factors",
    "Circle",
    "Polyline",
    "Radii",
    "CircleGrid",
    "EntryExit",
    "NonCircular",
    "Random",
    "Block",
    "Surfaces",
    "Calculation",
    "TensionCrack",
    "REnvelope",
    "RemoveRegions",
    "AddRegions",
    "SetRegionSoil",
    "SetStrength",
    "SetUnitWeights",
    "SetWater",
    "SetPhreatic",
    "AddLoads",
    "SetLoads",
    "ActivateReinforcements",
    "DeactivateReinforcements",
    "SetSeismic",
    "SetFactors",
    "StageAction",
    "Cohesion",
    "FrictionAngle",
    "TanFriction",
    "UnitWeight",
    "SaturatedUnitWeight",
    "UndrainedStrength",
    "PoreRatio",
    "WaterLevel",
    "LoadFactor",
    "RandomTarget",
    "Normal",
    "Lognormal",
    "Distribution",
    "RandomVariable",
    "Correlation",
    "MonteCarlo",
    "Fosm",
    "PointEstimate",
    "Approach",
    "ReliabilityStudy",
    "PileSoilPressure",
    "SeismicCode",
    "Accelerogram",
    "AmbraseysMenu1988",
    "Jibson2007",
    "Jibson2007Magnitude",
    "Jibson2007Arias",
    "Jibson2007AriasRatio",
    "GroundMotion",
    "Newmark",
    "Ellipsoid",
    "Cylinder",
    "EllipsoidalEnds",
    "PlanarEnds",
    "CylinderEnds",
    "EllipsoidGrid",
    "Surfaces3d",
    "Columns",
    "Extent",
    "Calculation3d",
    "LogSpiral",
    "MultiWedge",
    "Mechanism",
    "YieldDesign",
]
T = TypeVar("T")
_HALF_PI = math.pi / 2
_DEG = math.pi / 180.0
_U64 = 2**64


def _strict(dc: type[T]) -> type[T]:
    init = dc.__init__
    fields = [f.name for f in dataclasses.fields(dc)]
    cls = dc

    def __init__(self: Any, *args: Any, **kwargs: Any) -> None:
        for k in kwargs:
            if k not in fields:
                raise TypeError(
                    f"{cls.__name__}() got an unexpected keyword argument '{k}'{g.suggest(k, fields)}"
                )
        init(self, *args, **kwargs)

    __init__.__doc__ = init.__doc__
    dc.__init__ = __init__
    return dc


def _set(obj: Any, name: str, value: Any) -> None:
    object.__setattr__(obj, name, value)


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class MohrCoulomb:
    c: float = 0.0
    phi: float

    def __post_init__(self) -> None:
        _set(self, "c", g.non_negative("MohrCoulomb", "c", self.c))
        _set(
            self, "phi", g.angle("MohrCoulomb", "phi", self.phi, low=0.0, high=_HALF_PI)
        )
        g.unit_check("MohrCoulomb", "c", self.c, "stress", stacklevel=4)

    def _raw(self) -> dict[str, Any]:
        return {"kind": "mohr_coulomb", "c": self.c, "phi": self.phi}


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Undrained:
    cu: float
    gradient: float = 0.0
    z_ref: float = 0.0

    def __post_init__(self) -> None:
        _set(self, "cu", g.non_negative("Undrained", "cu", self.cu))
        _set(self, "gradient", g.number("Undrained", "gradient", self.gradient))
        _set(self, "z_ref", g.number("Undrained", "z_ref", self.z_ref))
        g.unit_check("Undrained", "cu", self.cu, "stress", stacklevel=4)
        g.unit_check("Undrained", "gradient", self.gradient, "gradient", stacklevel=4)

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "undrained",
            "cu": self.cu,
            "gradient": self.gradient,
            "z_ref": self.z_ref,
        }


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class PowerLaw:
    a: float
    b: float
    t: float = 0.0
    pa: float = 101325.0

    def __post_init__(self) -> None:
        _set(self, "a", g.positive("PowerLaw", "a", self.a))
        b = g.positive("PowerLaw", "b", self.b)
        if b > 1.0:
            raise ModelError(f"PowerLaw: b must be in (0, 1], got {b:g}")
        _set(self, "b", b)
        _set(self, "t", g.non_negative("PowerLaw", "t", self.t))
        _set(self, "pa", g.positive("PowerLaw", "pa", self.pa))
        g.unit_check("PowerLaw", "pa", self.pa, "stress", stacklevel=4)

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "power_law",
            "a": self.a,
            "b": self.b,
            "t": self.t,
            "pa": self.pa,
        }


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class HoekBrown:
    sigma_ci: float
    gsi: float
    mi: float
    d: float = 0.0

    def __post_init__(self) -> None:
        _set(self, "sigma_ci", g.positive("HoekBrown", "sigma_ci", self.sigma_ci))
        gsi = g.number("HoekBrown", "gsi", self.gsi)
        if not 0.0 <= gsi <= 100.0:
            raise ModelError(f"HoekBrown: gsi must be in [0, 100], got {gsi:g}")
        _set(self, "gsi", gsi)
        _set(self, "mi", g.positive("HoekBrown", "mi", self.mi))
        d = g.number("HoekBrown", "d", self.d)
        if not 0.0 <= d <= 1.0:
            raise ModelError(f"HoekBrown: d must be in [0, 1], got {d:g}")
        _set(self, "d", d)
        g.unit_check("HoekBrown", "sigma_ci", self.sigma_ci, "stress", stacklevel=4)

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "hoek_brown",
            "sigma_ci": self.sigma_ci,
            "gsi": self.gsi,
            "mi": self.mi,
            "d": self.d,
        }


def _undrained_phi(where: str, undrained: Any, phis: Sequence[float]) -> bool:
    if not isinstance(undrained, bool):
        raise ModelError(f"{where}: undrained must be a bool, got {undrained!r}")
    if undrained and any((p != 0.0 for p in phis)):
        raise ModelError(
            f"{where}: an undrained strength has phi = 0 (c is c_u), got phi != 0"
        )
    return undrained


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Anisotropic:
    c_h: float
    c_v: float
    phi_h: float = 0.0
    phi_v: float = 0.0
    undrained: bool = False

    def __post_init__(self) -> None:
        for n in ("c_h", "c_v"):
            _set(self, n, g.non_negative("Anisotropic", n, getattr(self, n)))
        for n in ("phi_h", "phi_v"):
            _set(
                self,
                n,
                g.angle("Anisotropic", n, getattr(self, n), low=0.0, high=_HALF_PI),
            )
        _undrained_phi("Anisotropic", self.undrained, (self.phi_h, self.phi_v))
        for n in ("c_h", "c_v"):
            g.unit_check("Anisotropic", n, getattr(self, n), "stress", stacklevel=4)

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "anisotropic",
            "c_h": self.c_h,
            "c_v": self.c_v,
            "phi_h": self.phi_h,
            "phi_v": self.phi_v,
            "undrained": self.undrained,
        }


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class AnisotropicTable:
    points: Sequence[tuple[float, float, float]]
    undrained: bool = False

    def __post_init__(self) -> None:
        where = "AnisotropicTable"
        rows = []
        for p in self.points:
            try:
                a, c, phi = p
            except (TypeError, ValueError):
                raise ModelError(
                    f"{where}: each point is (alpha, c, phi), got {p!r}"
                ) from None
            rows.append(
                (
                    g.angle(
                        where,
                        "alpha",
                        a,
                        low=-_HALF_PI,
                        high=_HALF_PI,
                        closed_high=True,
                    ),
                    g.non_negative(where, "c", c),
                    g.angle(where, "phi", phi, low=0.0, high=_HALF_PI),
                )
            )
        if not rows:
            raise ModelError(f"{where}: give at least one point (alpha, c, phi)")
        if any((b[0] <= a[0] for a, b in zip(rows, rows[1:]))):
            raise ModelError(f"{where}: the inclinations alpha must increase strictly")
        _undrained_phi(where, self.undrained, [r[2] for r in rows])
        for r in rows:
            g.unit_check(where, "c", r[1], "stress", stacklevel=4)
        _set(self, "points", tuple(rows))

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "anisotropic_table",
            "points": [list(p) for p in self.points],
            "undrained": self.undrained,
        }


Strength = Union[
    MohrCoulomb, Undrained, PowerLaw, HoekBrown, Anisotropic, AnisotropicTable
]
STRENGTHS: tuple[type, ...] = (
    MohrCoulomb,
    Undrained,
    PowerLaw,
    HoekBrown,
    Anisotropic,
    AnisotropicTable,
)


def _strength(d: dict[str, Any]) -> Strength:
    k = d["kind"]
    if k == "undrained":
        return Undrained(
            cu=float(d["cu"]),
            gradient=float(d.get("gradient", 0.0)),
            z_ref=float(d.get("z_ref", 0.0)),
        )
    if k == "power_law":
        return PowerLaw(
            a=float(d["a"]),
            b=float(d["b"]),
            t=float(d.get("t", 0.0)),
            pa=float(d.get("pa", 101325.0)),
        )
    if k == "hoek_brown":
        return HoekBrown(
            sigma_ci=float(d["sigma_ci"]),
            gsi=float(d["gsi"]),
            mi=float(d["mi"]),
            d=float(d.get("d", 0.0)),
        )
    if k == "anisotropic":
        return Anisotropic(
            c_h=float(d["c_h"]),
            c_v=float(d["c_v"]),
            phi_h=float(d.get("phi_h", 0.0)),
            phi_v=float(d.get("phi_v", 0.0)),
            undrained=bool(d.get("undrained", False)),
        )
    if k == "anisotropic_table":
        return AnisotropicTable(
            points=[(float(a), float(c), float(p)) for a, c, p in d["points"]],
            undrained=bool(d.get("undrained", False)),
        )
    return MohrCoulomb(c=float(d["c"]), phi=float(d["phi"]))


def _check_strength(where: str, value: Any) -> Strength:
    if not isinstance(value, STRENGTHS):
        raise ModelError(
            f"{where}: strength must be a slope.params MohrCoulomb, Undrained, PowerLaw, HoekBrown, Anisotropic or AnisotropicTable, got {value!r}"
        )
    return value


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class REnvelope:
    c_r: float = 0.0
    phi_r: float

    def __post_init__(self) -> None:
        _set(self, "c_r", g.non_negative("REnvelope", "c_r", self.c_r))
        _set(
            self,
            "phi_r",
            g.angle("REnvelope", "phi_r", self.phi_r, low=0.0, high=_HALF_PI),
        )
        g.unit_check("REnvelope", "c_r", self.c_r, "stress", stacklevel=4)


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Factors:
    name: str = "Traditionnel FS ≥ 1,5"
    gamma_c: float = 1.0
    gamma_phi: float = 1.0
    gamma_cu: float = 1.0
    gamma_gamma: float = 1.0
    gamma_g: float = 1.0
    gamma_q: float = 1.0
    gamma_r: float = 1.0
    required: float = 1.5
    gamma_reinforcement: float = 1.0

    def __post_init__(self) -> None:
        if not isinstance(self.name, str):
            raise ModelError(f"Factors: name must be a string, got {self.name!r}")
        for f in dataclasses.fields(self):
            if f.name != "name":
                _set(self, f.name, g.positive("Factors", f.name, getattr(self, f.name)))

    def _raw(self) -> dict[str, Any]:
        return dataclasses.asdict(self)

    @classmethod
    def _from_raw(cls, d: dict[str, Any]) -> Factors:
        names = [f.name for f in dataclasses.fields(cls)]
        return cls(**{k: d[k] for k in names if k in d})


@_strict
@dataclasses.dataclass(frozen=True)
class Circle:
    xc: float
    zc: float
    r: float

    def __post_init__(self) -> None:
        _set(self, "xc", g.number("Circle", "xc", self.xc))
        _set(self, "zc", g.number("Circle", "zc", self.zc))
        _set(self, "r", g.positive("Circle", "r", self.r))

    def _raw(self) -> dict[str, Any]:
        return {"kind": "circle", "xc": self.xc, "zc": self.zc, "r": self.r}


@_strict
@dataclasses.dataclass(frozen=True)
class Polyline:
    points: Sequence[tuple[float, float]]

    def __post_init__(self) -> None:
        pts = tuple((g.point("Polyline", "points", p) for p in self.points))
        if len(pts) < 2:
            raise GeometryError(
                "Polyline: at least two vertices are needed", code="search.invalid"
            )
        if any((b[0] <= a[0] for a, b in zip(pts, pts[1:]))):
            raise GeometryError(
                "Polyline: the abscissae of the vertices must increase strictly",
                code="search.invalid",
            )
        _set(self, "points", pts)

    def _raw(self) -> dict[str, Any]:
        return {"kind": "polyline", "points": [tuple(p) for p in self.points]}


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Radii:
    kind: RadiiKind
    count: int | None = None
    z1: float | None = None
    z2: float | None = None
    x: float | None = None
    z: float | None = None
    r1: float | None = None
    r2: float | None = None
    _NEEDS = {
        RadiiKind.AUTO: ("count",),
        RadiiKind.TANGENT: ("z1", "z2", "count"),
        RadiiKind.THROUGH: ("x", "z"),
        RadiiKind.RANGE: ("r1", "r2", "count"),
    }

    def __post_init__(self) -> None:
        kind = coerce(RadiiKind, self.kind, "Radii kind")
        _set(self, "kind", kind)
        need = self._NEEDS[kind]
        for f in ("count", "z1", "z2", "x", "z", "r1", "r2"):
            v = getattr(self, f)
            if f in need and v is None:
                raise ModelError(f"Radii {kind.value}: {f} is needed")
            if f not in need and v is not None:
                raise ModelError(
                    f"Radii {kind.value}: {f} does not apply (it needs {', '.join(need)})"
                )
            if v is not None:
                _set(
                    self,
                    f,
                    g.count("Radii", f, v) if f == "count" else g.number("Radii", f, v),
                )
        if kind is RadiiKind.RANGE and (not 0 < self.r1 <= self.r2):
            raise ModelError(
                f"Radii range: needs 0 < r1 <= r2, got r1={self.r1:g}, r2={self.r2:g}"
            )

    @classmethod
    def auto(cls, count: int = 12) -> Radii:
        return cls(kind=RadiiKind.AUTO, count=count)

    @classmethod
    def tangent(cls, z1: float, z2: float, count: int) -> Radii:
        return cls(kind=RadiiKind.TANGENT, z1=z1, z2=z2, count=count)

    @classmethod
    def through(cls, x: float, z: float) -> Radii:
        return cls(kind=RadiiKind.THROUGH, x=x, z=z)

    @classmethod
    def range(cls, r1: float, r2: float, count: int) -> Radii:
        return cls(kind=RadiiKind.RANGE, r1=r1, r2=r2, count=count)

    def _raw(self) -> dict[str, Any]:
        d: dict[str, Any] = {"kind": self.kind.value}
        for f in self._NEEDS[self.kind]:
            d[f] = getattr(self, f)
        return d

    @classmethod
    def _from_raw(cls, d: dict[str, Any]) -> Radii:
        kind = RadiiKind(d["kind"])
        return cls(kind=kind, **{f: d[f] for f in cls._NEEDS[kind]})


Axis = tuple[float | None, float | None, int]


def _axis(where: str, name: str, value: Any) -> tuple[float | None, float | None, int]:
    try:
        a, b, n = value
    except (TypeError, ValueError):
        raise ModelError(
            f"{where}: {name} must be (from, to, count), got {value!r}"
        ) from None
    n = g.count(where, f"{name} count", n)
    if (a is None) != (b is None):
        raise ModelError(
            f"{where}: {name}: give both bounds, or None for both (automatic placement)"
        )
    if a is None:
        return (None, None, n)
    a, b = (g.number(where, name, a), g.number(where, name, b))
    if b < a:
        raise ModelError(f"{where}: {name}: from {a:g} > to {b:g}")
    return (a, b, n)


def _axis_raw(v: Any) -> tuple[float | None, float | None, int]:
    a, b, n = v
    a = None if a is None or (isinstance(a, float) and math.isnan(a)) else float(a)
    b = None if b is None or (isinstance(b, float) and math.isnan(b)) else float(b)
    return (a, b, int(n))


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class CircleGrid:
    x: Axis = (None, None, 15)
    z: Axis = (None, None, 12)
    radii: Radii = dataclasses.field(default_factory=Radii.auto)
    refine: bool = True

    def __post_init__(self) -> None:
        _set(self, "x", _axis("CircleGrid", "x", self.x))
        _set(self, "z", _axis("CircleGrid", "z", self.z))
        if not isinstance(self.radii, Radii):
            raise ModelError(
                f"CircleGrid: radii must be a slope.params.Radii (Radii.auto(12) ...), got {self.radii!r}"
            )
        if not isinstance(self.refine, bool):
            raise ModelError(f"CircleGrid: refine must be a bool, got {self.refine!r}")

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "circle_grid",
            "x": self.x,
            "z": self.z,
            "radii": self.radii._raw(),
            "refine": self.refine,
        }


def _range3(where: str, name: str, value: Any) -> tuple[float, float, int]:
    try:
        a, b, n = value
    except (TypeError, ValueError):
        raise ModelError(
            f"{where}: {name} must be (x_from, x_to, count), got {value!r}"
        ) from None
    a, b, n = (
        g.number(where, name, a),
        g.number(where, name, b),
        g.count(where, f"{name} count", n),
    )
    if b < a:
        raise ModelError(f"{where}: {name}: from {a:g} > to {b:g}")
    return (a, b, n)


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class EntryExit:
    entry: tuple[float, float, int]
    exit: tuple[float, float, int]
    radii: int = 5
    refine: bool = False

    def __post_init__(self) -> None:
        _set(self, "entry", _range3("EntryExit", "entry", self.entry))
        _set(self, "exit", _range3("EntryExit", "exit", self.exit))
        _set(self, "radii", g.count("EntryExit", "radii", self.radii))
        if not isinstance(self.refine, bool):
            raise ModelError(f"EntryExit: refine must be a bool, got {self.refine!r}")

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "entry_exit",
            "entry": self.entry,
            "exit": self.exit,
            "radii": self.radii,
            "refine": self.refine,
        }


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class NonCircular:
    start: CircleGrid | EntryExit | Circle = dataclasses.field(
        default_factory=CircleGrid
    )
    vertices: int = 8

    def __post_init__(self) -> None:
        if not isinstance(self.start, (CircleGrid, EntryExit, Circle)):
            raise ModelError(
                f"NonCircular: start must be a CircleGrid, an EntryExit or a Circle, got {self.start!r}"
            )
        _set(
            self,
            "vertices",
            g.count("NonCircular", "vertices", self.vertices, minimum=3),
        )

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "non_circular",
            "start": self.start._raw(),
            "vertices": self.vertices,
        }


def _range2(where: str, name: str, value: Any) -> tuple[float, float]:
    try:
        a, b = value
    except (TypeError, ValueError):
        raise ModelError(
            f"{where}: {name} must be (x_from, x_to), got {value!r}"
        ) from None
    a, b = (g.number(where, name, a), g.number(where, name, b))
    if b < a:
        raise ModelError(f"{where}: {name}: from {a:g} > to {b:g}")
    return (a, b)


def _open_angle(where: str, name: str, value: Any) -> float:
    v = g.angle(where, name, value, low=0.0, high=_HALF_PI)
    if v == 0.0:
        raise ModelError(f"{where}: {name} must be > 0")
    return v


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Random:
    entry: tuple[float, float]
    exit: tuple[float, float]
    count: int
    vertices: int
    optimise: int = 5
    seed: int = 1
    max_inclination: float = 70.0 * _DEG
    max_kink: float = 10.0 * _DEG

    def __post_init__(self) -> None:
        _set(self, "entry", _range2("Random", "entry", self.entry))
        _set(self, "exit", _range2("Random", "exit", self.exit))
        _set(self, "count", g.count("Random", "count", self.count))
        _set(self, "vertices", g.count("Random", "vertices", self.vertices, minimum=3))
        _set(self, "optimise", g.count("Random", "optimise", self.optimise, minimum=0))
        seed = g.count("Random", "seed", self.seed, minimum=0)
        if seed >= _U64:
            raise ModelError(f"Random: seed must be < 2**64, got {seed}")
        _set(self, "seed", seed)
        _set(
            self,
            "max_inclination",
            _open_angle("Random", "max_inclination", self.max_inclination),
        )
        _set(self, "max_kink", _open_angle("Random", "max_kink", self.max_kink))

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "random",
            "entry": self.entry,
            "exit": self.exit,
            "count": self.count,
            "vertices": self.vertices,
            "optimise": self.optimise,
            "seed": self.seed,
            "max_inclination": self.max_inclination,
            "max_kink": self.max_kink,
        }


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Block:
    entry: tuple[float, float, int]
    exit: tuple[float, float, int]
    base: Sequence[tuple[float, float]]
    base_entry: tuple[float, float, int]
    base_exit: tuple[float, float, int]
    optimise: int = 0

    def __post_init__(self) -> None:
        for name in ("entry", "exit", "base_entry", "base_exit"):
            _set(self, name, _range3("Block", name, getattr(self, name)))
        if isinstance(self.base, (str, bytes)):
            raise ModelError(
                f"Block: base must be a sequence of (x, z) vertices, got {self.base!r}"
            )
        try:
            pts = tuple((g.point("Block", "base", p) for p in self.base))
        except TypeError:
            raise ModelError(
                f"Block: base must be a sequence of (x, z) vertices, got {self.base!r}"
            ) from None
        if len(pts) < 2:
            raise GeometryError(
                "Block: the base line needs at least two vertices",
                code="search.invalid",
            )
        if any((b[0] <= a[0] for a, b in zip(pts, pts[1:]))):
            raise GeometryError(
                "Block: the abscissae of the base line must increase strictly",
                code="search.invalid",
            )
        _set(self, "base", pts)
        _set(self, "optimise", g.count("Block", "optimise", self.optimise, minimum=0))

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "block",
            "entry": self.entry,
            "exit": self.exit,
            "base": [tuple(p) for p in self.base],
            "base_entry": self.base_entry,
            "base_exit": self.base_exit,
            "optimise": self.optimise,
        }


Surfaces = Union[Circle, Polyline, CircleGrid, EntryExit, NonCircular, Random, Block]


def _surfaces(d: dict[str, Any]) -> Surfaces:
    kind = d["kind"]
    if kind == "circle":
        return Circle(float(d["xc"]), float(d["zc"]), float(d["r"]))
    if kind == "polyline":
        return Polyline([(float(x), float(z)) for x, z in d["points"]])
    if kind == "circle_grid":
        return CircleGrid(
            x=_axis_raw(d["x"]),
            z=_axis_raw(d["z"]),
            radii=Radii._from_raw(d["radii"]),
            refine=bool(d.get("refine", False)),
        )
    if kind == "entry_exit":
        return EntryExit(
            entry=tuple(d["entry"]),
            exit=tuple(d["exit"]),
            radii=int(d["radii"]),
            refine=bool(d.get("refine", False)),
        )
    if kind == "random":
        return Random(
            entry=(float(d["entry"][0]), float(d["entry"][1])),
            exit=(float(d["exit"][0]), float(d["exit"][1])),
            count=int(d["count"]),
            vertices=int(d["vertices"]),
            optimise=int(d.get("optimise", 5)),
            seed=int(d.get("seed", 1)),
            max_inclination=float(d.get("max_inclination", 70.0 * _DEG)),
            max_kink=float(d.get("max_kink", 10.0 * _DEG)),
        )
    if kind == "block":
        return Block(
            entry=_range3_raw(d["entry"]),
            exit=_range3_raw(d["exit"]),
            base=[(float(x), float(z)) for x, z in d["base"]],
            base_entry=_range3_raw(d["base_entry"]),
            base_exit=_range3_raw(d["base_exit"]),
            optimise=int(d.get("optimise", 0)),
        )
    start = _surfaces(d["start"])
    assert isinstance(start, (CircleGrid, EntryExit, Circle))
    return NonCircular(start=start, vertices=int(d["vertices"]))


def _range3_raw(v: Any) -> tuple[float, float, int]:
    a, b, n = v
    return (float(a), float(b), int(n))


def _check_surfaces(where: str, value: Any) -> Surfaces:
    if not isinstance(
        value, (Circle, Polyline, CircleGrid, EntryExit, NonCircular, Random, Block)
    ):
        raise ModelError(
            f"{where}: surfaces must be a slope.params Circle, Polyline, CircleGrid, EntryExit, NonCircular, Random or Block, got {value!r}"
        )
    return value


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Calculation:
    methods: Sequence[Method | str] = (Method.BISHOP,)
    surfaces: Surfaces = dataclasses.field(default_factory=CircleGrid)
    slices: int = 40
    interslice: InterSliceFunction | str = InterSliceFunction.HALF_SINE

    def __post_init__(self) -> None:
        if isinstance(self.methods, (str, Method)):
            raise ModelError(
                'Calculation: methods is a sequence of methods (write methods=["bishop"])'
            )
        ms = tuple((coerce(Method, m, "Calculation methods") for m in self.methods))
        if not ms:
            raise ModelError("Calculation: give at least one method")
        if len(set(ms)) != len(ms):
            raise ModelError("Calculation: a method is given twice")
        _set(self, "methods", ms)
        _set(self, "surfaces", _check_surfaces("Calculation", self.surfaces))
        _set(self, "slices", g.count("Calculation", "slices", self.slices, minimum=3))
        _set(
            self,
            "interslice",
            coerce(InterSliceFunction, self.interslice, "Calculation interslice"),
        )

    def _raw(self) -> dict[str, Any]:
        return {
            "methods": [Method(m).value for m in self.methods],
            "search": self.surfaces._raw(),
            "slices": {
                "count": self.slices,
                "function": InterSliceFunction(self.interslice).value,
            },
        }

    @classmethod
    def _from_raw(cls, d: dict[str, Any]) -> Calculation:
        sl = d.get("slices", {"count": 40, "function": "half_sine"})
        return cls(
            methods=[Method(m) for m in d["methods"]],
            surfaces=_surfaces(d["search"]),
            slices=int(sl["count"]),
            interslice=InterSliceFunction(sl.get("function", "half_sine")),
        )


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class TensionCrack:
    depth: float | None = None
    fill: float = 0.0

    def __post_init__(self) -> None:
        if self.depth is not None:
            _set(self, "depth", g.non_negative("TensionCrack", "depth", self.depth))
        f = g.number("TensionCrack", "fill", self.fill)
        if not 0.0 <= f <= 1.0:
            raise ModelError(
                f"TensionCrack: fill must be in [0, 1] (a fraction of the depth), got {f:g}"
            )
        _set(self, "fill", f)

    def _raw(self) -> dict[str, Any]:
        return {"depth": self.depth, "fill": self.fill}

    @classmethod
    def _from_raw(cls, d: dict[str, Any]) -> TensionCrack:
        depth = d.get("depth")
        return cls(
            depth=None if depth is None else float(depth),
            fill=float(d.get("fill", 0.0)),
        )


def _ent(where: str, name: str, value: Any, cls: type[Any], plural: str) -> Any:
    if isinstance(value, cls):
        return value
    what = ("an " if cls.__name__[0] in "AEIOU" else "a ") + cls.__name__
    from slope.errors import IdKindError

    if isinstance(value, int) and (not isinstance(value, bool)):
        raise IdKindError(
            f"{where}: {name} must be {what}, got the int {value}: write m.{plural}[{value}]"
        )
    raise IdKindError(f"{where}: {name} must be {what}, got {value!r}")


def _ents(
    where: str, name: str, values: Any, cls: type[Any], plural: str
) -> tuple[Any, ...]:
    if (
        isinstance(values, cls)
        or isinstance(values, (str, bytes))
        or (not isinstance(values, Sequence))
    ):
        raise ModelError(
            f"{where}: {name} is a sequence of {cls.__name__} (write [{name[:-1]}]), got {values!r}"
        )
    out = tuple((_ent(where, name, v, cls, plural) for v in values))
    if not out:
        raise ModelError(f"{where}: {name} is empty")
    return out


def _region_cls() -> type[Any]:
    from slope._entities import Region

    return Region


def _soil_cls() -> type[Any]:
    from slope._entities import Soil

    return Soil


def _line_cls() -> type[Any]:
    from slope._entities import WaterLine

    return WaterLine


def _reinforcement_cls() -> type[Any]:
    from slope._entities import Reinforcement

    return Reinforcement


@_strict
@dataclasses.dataclass(frozen=True)
class RemoveRegions:
    regions: Sequence[Region]

    def __post_init__(self) -> None:
        _set(
            self,
            "regions",
            _ents("RemoveRegions", "regions", self.regions, _region_cls(), "regions"),
        )

    def _raw(self, model: Model) -> dict[str, Any]:
        from slope._entities import Region

        return {
            "kind": "remove_regions",
            "regions": [model._ref(r, Region, "RemoveRegions") for r in self.regions],
        }


@_strict
@dataclasses.dataclass(frozen=True)
class AddRegions:
    regions: Sequence[Region]

    def __post_init__(self) -> None:
        _set(
            self,
            "regions",
            _ents("AddRegions", "regions", self.regions, _region_cls(), "regions"),
        )

    def _raw(self, model: Model) -> dict[str, Any]:
        from slope._entities import Region

        return {
            "kind": "add_regions",
            "regions": [model._ref(r, Region, "AddRegions") for r in self.regions],
        }


@_strict
@dataclasses.dataclass(frozen=True)
class SetRegionSoil:
    region: Region
    soil: Soil

    def __post_init__(self) -> None:
        _ent("SetRegionSoil", "region", self.region, _region_cls(), "regions")
        _ent("SetRegionSoil", "soil", self.soil, _soil_cls(), "soils")

    def _raw(self, model: Model) -> dict[str, Any]:
        from slope._entities import Region, Soil

        return {
            "kind": "set_region_soil",
            "region": model._ref(self.region, Region, "SetRegionSoil"),
            "soil": model._ref(self.soil, Soil, "SetRegionSoil"),
        }


@_strict
@dataclasses.dataclass(frozen=True)
class SetStrength:
    soil: Soil
    strength: Strength

    def __post_init__(self) -> None:
        _ent("SetStrength", "soil", self.soil, _soil_cls(), "soils")
        _check_strength("SetStrength", self.strength)

    def _raw(self, model: Model) -> dict[str, Any]:
        from slope._entities import Soil

        return {
            "kind": "set_strength",
            "soil": model._ref(self.soil, Soil, "SetStrength"),
            "strength": self.strength._raw(),
        }


@_strict
@dataclasses.dataclass(frozen=True)
class SetUnitWeights:
    soil: Soil
    gamma: float
    gamma_sat: float | None = None

    def __post_init__(self) -> None:
        _ent("SetUnitWeights", "soil", self.soil, _soil_cls(), "soils")
        _set(self, "gamma", g.positive("SetUnitWeights", "gamma", self.gamma))
        g.unit_check("SetUnitWeights", "gamma", self.gamma, "unit_weight", stacklevel=4)
        if self.gamma_sat is not None:
            _set(
                self,
                "gamma_sat",
                g.positive("SetUnitWeights", "gamma_sat", self.gamma_sat),
            )
            g.unit_check(
                "SetUnitWeights",
                "gamma_sat",
                self.gamma_sat,
                "unit_weight",
                stacklevel=4,
            )

    def _raw(self, model: Model) -> dict[str, Any]:
        from slope._entities import Soil

        return {
            "kind": "set_unit_weights",
            "soil": model._ref(self.soil, Soil, "SetUnitWeights"),
            "gamma": self.gamma,
            "gamma_sat": self.gamma_sat,
        }


@_strict
@dataclasses.dataclass(frozen=True)
class SetWater:
    water: Water

    def __post_init__(self) -> None:
        from slope._situations import Water

        if not isinstance(self.water, Water):
            raise ModelError(
                f"SetWater: a slope.kinds.Water is expected (situation.water), got {self.water!r}"
            )

    def _raw(self, model: Model) -> dict[str, Any]:
        from slope._situations import _water_raw

        return {"kind": "set_water", "water": _water_raw(model, "SetWater", self.water)}


@_strict
@dataclasses.dataclass(frozen=True)
class SetPhreatic:
    line: WaterLine | None

    def __post_init__(self) -> None:
        if self.line is not None:
            _ent("SetPhreatic", "line", self.line, _line_cls(), "water_lines")

    def _raw(self, model: Model) -> dict[str, Any]:
        from slope._entities import WaterLine

        return {
            "kind": "set_phreatic",
            "line": None
            if self.line is None
            else model._ref(self.line, WaterLine, "SetPhreatic"),
        }


def _loads(where: str, loads: Any) -> tuple[Any, ...]:
    from slope._situations import LineLoad, StripLoad, _load_raw

    if isinstance(loads, (StripLoad, LineLoad)) or not isinstance(loads, Sequence):
        raise ModelError(
            f"{where}: loads is a sequence of slope.kinds.StripLoad / LineLoad, got {loads!r}"
        )
    for ld in loads:
        _load_raw(where, ld)
    return tuple(loads)


@_strict
@dataclasses.dataclass(frozen=True)
class AddLoads:
    loads: Sequence[StripLoad | LineLoad]

    def __post_init__(self) -> None:
        _set(self, "loads", _loads("AddLoads", self.loads))

    def _raw(self, model: Model) -> dict[str, Any]:
        from slope._situations import _load_raw

        return {
            "kind": "add_loads",
            "loads": [_load_raw("AddLoads", ld) for ld in self.loads],
        }


@_strict
@dataclasses.dataclass(frozen=True)
class SetLoads:
    loads: Sequence[StripLoad | LineLoad] = ()

    def __post_init__(self) -> None:
        _set(self, "loads", _loads("SetLoads", self.loads))

    def _raw(self, model: Model) -> dict[str, Any]:
        from slope._situations import _load_raw

        return {
            "kind": "set_loads",
            "loads": [_load_raw("SetLoads", ld) for ld in self.loads],
        }


@_strict
@dataclasses.dataclass(frozen=True)
class ActivateReinforcements:
    reinforcements: Sequence[Reinforcement]

    def __post_init__(self) -> None:
        _set(
            self,
            "reinforcements",
            _ents(
                "ActivateReinforcements",
                "reinforcements",
                self.reinforcements,
                _reinforcement_cls(),
                "reinforcements",
            ),
        )

    def _raw(self, model: Model) -> dict[str, Any]:
        from slope._entities import Reinforcement

        return {
            "kind": "activate_reinforcements",
            "reinforcements": [
                model._ref(r, Reinforcement, "ActivateReinforcements")
                for r in self.reinforcements
            ],
        }


@_strict
@dataclasses.dataclass(frozen=True)
class DeactivateReinforcements:
    reinforcements: Sequence[Reinforcement]

    def __post_init__(self) -> None:
        _set(
            self,
            "reinforcements",
            _ents(
                "DeactivateReinforcements",
                "reinforcements",
                self.reinforcements,
                _reinforcement_cls(),
                "reinforcements",
            ),
        )

    def _raw(self, model: Model) -> dict[str, Any]:
        from slope._entities import Reinforcement

        return {
            "kind": "deactivate_reinforcements",
            "reinforcements": [
                model._ref(r, Reinforcement, "DeactivateReinforcements")
                for r in self.reinforcements
            ],
        }


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class SetSeismic:
    kh: float = 0.0
    kv: float = 0.0

    def __post_init__(self) -> None:
        for name in ("kh", "kv"):
            v = g.number("SetSeismic", name, getattr(self, name))
            if not 0.0 <= v < 1.0:
                raise ModelError(f"SetSeismic: {name} must be in [0, 1), got {v:g}")
            _set(self, name, v)

    def _raw(self, model: Model) -> dict[str, Any]:
        seismic = (
            None
            if self.kh == 0.0 and self.kv == 0.0
            else {"kh": self.kh, "kv": self.kv}
        )
        return {"kind": "set_seismic", "seismic": seismic}


@_strict
@dataclasses.dataclass(frozen=True)
class SetFactors:
    factors: Factors

    def __post_init__(self) -> None:
        if not isinstance(self.factors, Factors):
            raise ModelError(
                f"SetFactors: a slope.params.Factors is expected, got {self.factors!r}"
            )

    def _raw(self, model: Model) -> dict[str, Any]:
        return {"kind": "set_factors", "factors": self.factors._raw()}


StageAction = Union[
    RemoveRegions,
    AddRegions,
    SetRegionSoil,
    SetStrength,
    SetUnitWeights,
    SetWater,
    SetPhreatic,
    AddLoads,
    SetLoads,
    ActivateReinforcements,
    DeactivateReinforcements,
    SetSeismic,
    SetFactors,
]
STAGE_ACTIONS: tuple[type, ...] = (
    RemoveRegions,
    AddRegions,
    SetRegionSoil,
    SetStrength,
    SetUnitWeights,
    SetWater,
    SetPhreatic,
    AddLoads,
    SetLoads,
    ActivateReinforcements,
    DeactivateReinforcements,
    SetSeismic,
    SetFactors,
)


def _action(model: Model, d: dict[str, Any]) -> StageAction:
    from slope._entities import Region, Soil, WaterLine
    from slope._situations import _load_of, _water_of
    from slope.results import _entity

    k = d["kind"]
    if k == "remove_regions":
        return RemoveRegions([Region(model, int(i)) for i in d["regions"]])
    if k == "add_regions":
        return AddRegions([Region(model, int(i)) for i in d["regions"]])
    if k == "set_region_soil":
        return SetRegionSoil(
            Region(model, int(d["region"])), Soil(model, int(d["soil"]))
        )
    if k == "set_strength":
        return SetStrength(Soil(model, int(d["soil"])), _strength(d["strength"]))
    if k == "set_unit_weights":
        gs = d.get("gamma_sat")
        return SetUnitWeights(
            Soil(model, int(d["soil"])),
            float(d["gamma"]),
            None if gs is None else float(gs),
        )
    if k == "set_water":
        return SetWater(_water_of(model, d["water"]))
    if k == "set_phreatic":
        return SetPhreatic(
            None if d["line"] is None else WaterLine(model, int(d["line"]))
        )
    if k == "add_loads":
        return AddLoads([_load_of(x) for x in d["loads"]])
    if k == "set_loads":
        return SetLoads([_load_of(x) for x in d["loads"]])
    if k in ("activate_reinforcements", "deactivate_reinforcements"):
        cls = (
            ActivateReinforcements
            if k == "activate_reinforcements"
            else DeactivateReinforcements
        )
        return cls(
            [
                cast("Reinforcement", _entity(model, "reinforcement", int(i)))
                for i in d["reinforcements"]
            ]
        )
    if k == "set_seismic":
        s = d["seismic"]
        return (
            SetSeismic()
            if s is None
            else SetSeismic(kh=float(s["kh"]), kv=float(s["kv"]))
        )
    return SetFactors(Factors._from_raw(d["factors"]))


def _target_soil(where: str, soil: Any) -> None:
    _ent(where, "soil", soil, _soil_cls(), "soils")


@_strict
@dataclasses.dataclass(frozen=True)
class Cohesion:
    soil: Soil

    def __post_init__(self) -> None:
        _target_soil("Cohesion", self.soil)


@_strict
@dataclasses.dataclass(frozen=True)
class FrictionAngle:
    soil: Soil

    def __post_init__(self) -> None:
        _target_soil("FrictionAngle", self.soil)


@_strict
@dataclasses.dataclass(frozen=True)
class TanFriction:
    soil: Soil

    def __post_init__(self) -> None:
        _target_soil("TanFriction", self.soil)


@_strict
@dataclasses.dataclass(frozen=True)
class UnitWeight:
    soil: Soil

    def __post_init__(self) -> None:
        _target_soil("UnitWeight", self.soil)


@_strict
@dataclasses.dataclass(frozen=True)
class SaturatedUnitWeight:
    soil: Soil

    def __post_init__(self) -> None:
        _target_soil("SaturatedUnitWeight", self.soil)


@_strict
@dataclasses.dataclass(frozen=True)
class UndrainedStrength:
    soil: Soil

    def __post_init__(self) -> None:
        _target_soil("UndrainedStrength", self.soil)


@_strict
@dataclasses.dataclass(frozen=True)
class PoreRatio:
    soil: Soil

    def __post_init__(self) -> None:
        _target_soil("PoreRatio", self.soil)


@_strict
@dataclasses.dataclass(frozen=True)
class WaterLevel:
    line: WaterLine

    def __post_init__(self) -> None:
        _ent("WaterLevel", "line", self.line, _line_cls(), "water_lines")


@_strict
@dataclasses.dataclass(frozen=True)
class LoadFactor:
    position: int

    def __post_init__(self) -> None:
        _set(
            self,
            "position",
            g.count("LoadFactor", "position", self.position, minimum=1),
        )


RandomTarget = Union[
    Cohesion,
    FrictionAngle,
    TanFriction,
    UnitWeight,
    SaturatedUnitWeight,
    UndrainedStrength,
    PoreRatio,
    WaterLevel,
    LoadFactor,
]
_TARGET_KIND: dict[type, str] = {
    Cohesion: "cohesion",
    FrictionAngle: "friction_angle",
    TanFriction: "tan_friction",
    UnitWeight: "unit_weight",
    SaturatedUnitWeight: "saturated_unit_weight",
    UndrainedStrength: "undrained_strength",
    PoreRatio: "pore_ratio",
    WaterLevel: "water_level",
    LoadFactor: "load_factor",
}
_TARGET_QUANTITY: dict[type, str | None] = {
    Cohesion: "stress",
    FrictionAngle: "angle",
    TanFriction: None,
    UnitWeight: "unit_weight",
    SaturatedUnitWeight: "unit_weight",
    UndrainedStrength: "stress",
    PoreRatio: None,
    WaterLevel: None,
    LoadFactor: None,
}


def _target_raw(model: Model, t: RandomTarget) -> dict[str, Any]:
    from slope._entities import Soil, WaterLine

    kind = _TARGET_KIND[type(t)]
    if isinstance(t, WaterLevel):
        return {"kind": kind, "line": model._ref(t.line, WaterLine, "WaterLevel")}
    if isinstance(t, LoadFactor):
        return {"kind": kind, "load": t.position}
    return {"kind": kind, "soil": model._ref(t.soil, Soil, type(t).__name__)}


def _target(model: Model, d: dict[str, Any]) -> RandomTarget:
    from slope._entities import Soil, WaterLine

    cls = {v: k for k, v in _TARGET_KIND.items()}[d["kind"]]
    if cls is WaterLevel:
        return WaterLevel(WaterLine(model, int(d["line"])))
    if cls is LoadFactor:
        return LoadFactor(int(d["load"]))
    return cls(Soil(model, int(d["soil"])))


@_strict
@dataclasses.dataclass(frozen=True)
class Normal:
    mean: float
    std_dev: float

    def __post_init__(self) -> None:
        _set(self, "mean", g.number("Normal", "mean", self.mean))
        _set(self, "std_dev", g.non_negative("Normal", "std_dev", self.std_dev))

    def _raw(self) -> str:
        return "normal"


@_strict
@dataclasses.dataclass(frozen=True)
class Lognormal:
    mean: float
    std_dev: float

    def __post_init__(self) -> None:
        _set(self, "mean", g.positive("Lognormal", "mean", self.mean))
        _set(self, "std_dev", g.non_negative("Lognormal", "std_dev", self.std_dev))

    def _raw(self) -> str:
        return "lognormal"


Distribution = Union[Normal, Lognormal]


@_strict
@dataclasses.dataclass(frozen=True)
class RandomVariable:
    target: RandomTarget
    distribution: Distribution
    lower: float | None = dataclasses.field(default=None, kw_only=True)
    upper: float | None = dataclasses.field(default=None, kw_only=True)

    def __post_init__(self) -> None:
        where = "RandomVariable"
        if type(self.target) not in _TARGET_KIND:
            raise ModelError(
                f"{where}: target must be a slope.params target (Cohesion(soil), FrictionAngle(soil) ...), got {self.target!r}"
            )
        if not isinstance(self.distribution, (Normal, Lognormal)):
            raise ModelError(
                f"{where}: distribution must be slope.params.Normal or Lognormal, got {self.distribution!r}"
            )
        for name in ("lower", "upper"):
            v = getattr(self, name)
            if v is not None:
                _set(self, name, g.number(where, name, v))
        if (
            self.lower is not None
            and self.upper is not None
            and (not self.lower < self.upper)
        ):
            raise ModelError(
                f"{where}: lower must be < upper, got {self.lower:g} and {self.upper:g}"
            )
        q = _TARGET_QUANTITY[type(self.target)]
        values = [
            ("mean", self.distribution.mean),
            ("std_dev", self.distribution.std_dev),
        ]
        values += [
            (n, getattr(self, n))
            for n in ("lower", "upper")
            if getattr(self, n) is not None
        ]
        for name, v in values:
            if q == "angle":
                g.angle(where, f"{name} of a friction angle", v, low=0.0, high=_HALF_PI)
            elif q is not None:
                g.unit_check(where, name, v, q, stacklevel=4)

    def _raw(self, model: Model) -> dict[str, Any]:
        return {
            "target": _target_raw(model, self.target),
            "distribution": self.distribution._raw(),
            "mean": self.distribution.mean,
            "std_dev": self.distribution.std_dev,
            "min": self.lower,
            "max": self.upper,
        }

    @classmethod
    def _from_raw(cls, model: Model, d: dict[str, Any]) -> RandomVariable:
        law = Lognormal if d.get("distribution", "normal") == "lognormal" else Normal
        lo, hi = (d.get("min"), d.get("max"))
        return cls(
            _target(model, d["target"]),
            law(float(d["mean"]), float(d["std_dev"])),
            lower=None if lo is None else float(lo),
            upper=None if hi is None else float(hi),
        )


@_strict
@dataclasses.dataclass(frozen=True)
class Correlation:
    first: RandomVariable
    second: RandomVariable
    rho: float

    def __post_init__(self) -> None:
        for name in ("first", "second"):
            if not isinstance(getattr(self, name), RandomVariable):
                raise ModelError(
                    f"Correlation: {name} must be a slope.params.RandomVariable of the study, got {getattr(self, name)!r}"
                )
        r = g.number("Correlation", "rho", self.rho)
        if not -1.0 < r < 1.0:
            raise ModelError(f"Correlation: rho must be in (-1, 1), got {r:g}")
        _set(self, "rho", r)


@_strict
@dataclasses.dataclass(frozen=True)
class MonteCarlo:
    samples: int
    seed: int = dataclasses.field(default=1, kw_only=True)
    research: bool = dataclasses.field(default=False, kw_only=True)

    def __post_init__(self) -> None:
        _set(self, "samples", g.count("MonteCarlo", "samples", self.samples, minimum=2))
        seed = g.count("MonteCarlo", "seed", self.seed, minimum=0)
        if seed >= _U64:
            raise ModelError(f"MonteCarlo: seed must be < 2**64, got {seed}")
        _set(self, "seed", seed)
        if not isinstance(self.research, bool):
            raise ModelError(
                f"MonteCarlo: research must be a bool, got {self.research!r}"
            )

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "monte_carlo",
            "samples": self.samples,
            "seed": self.seed,
            "research": self.research,
        }


@_strict
@dataclasses.dataclass(frozen=True)
class Fosm:
    def _raw(self) -> dict[str, Any]:
        return {"kind": "fosm"}


@_strict
@dataclasses.dataclass(frozen=True)
class PointEstimate:
    def _raw(self) -> dict[str, Any]:
        return {"kind": "point_estimate"}


Approach = Union[MonteCarlo, Fosm, PointEstimate]


def _approach(d: dict[str, Any]) -> Approach:
    if d["kind"] == "monte_carlo":
        return MonteCarlo(
            int(d["samples"]),
            seed=int(d.get("seed", 1)),
            research=bool(d.get("research", False)),
        )
    return Fosm() if d["kind"] == "fosm" else PointEstimate()


@_strict
@dataclasses.dataclass(frozen=True)
class ReliabilityStudy:
    situation: Situation
    variables: Sequence[RandomVariable]
    correlations: Sequence[Correlation] = dataclasses.field(default=(), kw_only=True)
    approach: Approach = dataclasses.field(kw_only=True)
    bins: int = dataclasses.field(default=20, kw_only=True)

    def __post_init__(self) -> None:
        from slope._situations import Situation

        where = "ReliabilityStudy"
        _ent(where, "situation", self.situation, Situation, "situations")
        if isinstance(self.variables, RandomVariable) or not isinstance(
            self.variables, Sequence
        ):
            raise ModelError(
                f"{where}: variables is a sequence of RandomVariable, got {self.variables!r}"
            )
        vs = tuple(self.variables)
        for v in vs:
            if not isinstance(v, RandomVariable):
                raise ModelError(
                    f"{where}: variables holds slope.params.RandomVariable objects, got {v!r}"
                )
        _set(self, "variables", vs)
        if isinstance(self.correlations, Correlation) or not isinstance(
            self.correlations, Sequence
        ):
            raise ModelError(
                f"{where}: correlations is a sequence of Correlation, got {self.correlations!r}"
            )
        cs = tuple(self.correlations)
        for c in cs:
            if not isinstance(c, Correlation):
                raise ModelError(
                    f"{where}: correlations holds slope.params.Correlation objects, got {c!r}"
                )
            for v in (c.first, c.second):
                if v not in vs:
                    raise ModelError(
                        f"{where}: the correlation {c!r} names a variable not in variables: {v!r}"
                    )
        _set(self, "correlations", cs)
        if not isinstance(self.approach, (MonteCarlo, Fosm, PointEstimate)):
            raise ModelError(
                f"{where}: approach must be slope.params.MonteCarlo(...), Fosm() or PointEstimate(), got {self.approach!r}"
            )
        _set(self, "bins", g.count(where, "bins", self.bins, minimum=1))

    def _raw(self, model: Model) -> dict[str, Any]:
        from slope._situations import Situation

        vs = list(self.variables)
        return {
            "situation": model._ref(self.situation, Situation, "reliability situation"),
            "variables": [v._raw(model) for v in vs],
            "correlations": [
                {
                    "first": vs.index(c.first) + 1,
                    "second": vs.index(c.second) + 1,
                    "rho": c.rho,
                }
                for c in self.correlations
            ],
            "method": self.approach._raw(),
            "bins": self.bins,
        }

    @classmethod
    def _from_raw(cls, model: Model, d: dict[str, Any]) -> ReliabilityStudy:
        from slope._situations import Situation

        vs = [RandomVariable._from_raw(model, v) for v in d["variables"]]
        cs = [
            Correlation(
                vs[int(c["first"]) - 1], vs[int(c["second"]) - 1], float(c["rho"])
            )
            for c in d.get("correlations", [])
        ]
        return cls(
            Situation(model, int(d["situation"])),
            vs,
            correlations=cs,
            approach=_approach(d["method"]),
            bins=int(d.get("bins", 20)),
        )


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class PileSoilPressure:
    diameter: float
    shear_limit: bool = True
    moment: float | None = None
    mobilized: bool = False

    def __post_init__(self) -> None:
        where = "PileSoilPressure"
        _set(self, "diameter", g.positive(where, "diameter", self.diameter))
        g.unit_check(where, "diameter", self.diameter, "diameter", stacklevel=4)
        if self.moment is not None:
            _set(self, "moment", g.positive(where, "moment", self.moment))
            g.unit_check(where, "moment", self.moment, "force", stacklevel=4)
        for name in ("shear_limit", "mobilized"):
            if not isinstance(getattr(self, name), bool):
                raise ModelError(
                    f"{where}: {name} must be True or False, got {getattr(self, name)!r}"
                )

    def _raw(self) -> dict[str, Any]:
        return {
            "diameter": self.diameter,
            "shear_limit": self.shear_limit,
            "moment": self.moment,
            "mobilized": self.mobilized,
        }

    @classmethod
    def _from_raw(cls, d: dict[str, Any]) -> PileSoilPressure:
        mo = d.get("moment")
        return cls(
            diameter=float(d["diameter"]),
            shear_limit=bool(d.get("shear_limit", True)),
            moment=None if mo is None else float(mo),
            mobilized=bool(d.get("mobilized", False)),
        )


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class SeismicCode:
    ag: float
    s: float
    st: float = 1.0
    r: float = 2.0
    vertical_ratio: float

    def __post_init__(self) -> None:
        where = "SeismicCode"
        _set(self, "ag", g.non_negative(where, "ag", self.ag))
        for name in ("s", "st", "r"):
            _set(self, name, g.positive(where, name, getattr(self, name)))
        _set(
            self,
            "vertical_ratio",
            g.non_negative(where, "vertical_ratio", self.vertical_ratio),
        )

    def coefficients(self) -> tuple[float, float]:
        from slope import _slope

        kh, kv = _slope.seismic_coefficients(self._raw())
        return (float(kh), float(kv))

    def _raw(self) -> dict[str, Any]:
        return {
            "ag": self.ag,
            "s": self.s,
            "st": self.st,
            "r": self.r,
            "vertical_ratio": self.vertical_ratio,
        }

    @classmethod
    def _from_raw(cls, d: dict[str, Any]) -> SeismicCode:
        return cls(
            ag=float(d["ag"]),
            s=float(d["s"]),
            st=float(d.get("st", 1.0)),
            r=float(d.get("r", 2.0)),
            vertical_ratio=float(d["vertical_ratio"]),
        )


def _pos(where: str, name: str, value: Any) -> float:
    return g.positive(where, name, value)


@_strict
@dataclasses.dataclass(frozen=True)
class Accelerogram:
    dt: float
    acc: Sequence[float]

    def __post_init__(self) -> None:
        where = "Accelerogram"
        _set(self, "dt", _pos(where, "dt", self.dt))
        try:
            vals = tuple((g.number(where, "acc", a) for a in self.acc))
        except TypeError:
            raise ModelError(
                f"{where}: acc is a sequence of accelerations [m/s²], got {self.acc!r}"
            ) from None
        if not vals:
            raise ModelError(f"{where}: give at least one sample")
        _set(self, "acc", vals)

    def __repr__(self) -> str:
        return f"Accelerogram(dt={self.dt:g}, {len(self.acc)} samples)"

    def _raw(self) -> dict[str, Any]:
        return {"kind": "accelerogram", "dt": self.dt, "acc": list(self.acc)}


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class AmbraseysMenu1988:
    a_max: float

    def __post_init__(self) -> None:
        _set(self, "a_max", _pos(type(self).__name__, "a_max", self.a_max))

    def _raw(self) -> dict[str, Any]:
        return {"kind": "ambraseys_menu1988", "a_max": self.a_max}


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Jibson2007:
    a_max: float

    def __post_init__(self) -> None:
        _set(self, "a_max", _pos(type(self).__name__, "a_max", self.a_max))

    def _raw(self) -> dict[str, Any]:
        return {"kind": "jibson2007", "a_max": self.a_max}


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Jibson2007Magnitude:
    a_max: float
    magnitude: float

    def __post_init__(self) -> None:
        _set(self, "a_max", _pos(type(self).__name__, "a_max", self.a_max))
        _set(
            self,
            "magnitude",
            g.number(type(self).__name__, "magnitude", self.magnitude),
        )

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "jibson2007_magnitude",
            "a_max": self.a_max,
            "magnitude": self.magnitude,
        }


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Jibson2007Arias:
    arias: float

    def __post_init__(self) -> None:
        _set(self, "arias", _pos(type(self).__name__, "arias", self.arias))

    def _raw(self) -> dict[str, Any]:
        return {"kind": "jibson2007_arias", "arias": self.arias}


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Jibson2007AriasRatio:
    a_max: float
    arias: float

    def __post_init__(self) -> None:
        _set(self, "a_max", _pos(type(self).__name__, "a_max", self.a_max))
        _set(self, "arias", _pos(type(self).__name__, "arias", self.arias))

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "jibson2007_arias_ratio",
            "a_max": self.a_max,
            "arias": self.arias,
        }


GroundMotion = Union[
    Accelerogram,
    AmbraseysMenu1988,
    Jibson2007,
    Jibson2007Magnitude,
    Jibson2007Arias,
    Jibson2007AriasRatio,
]
GROUND_MOTIONS: tuple[type, ...] = (
    Accelerogram,
    AmbraseysMenu1988,
    Jibson2007,
    Jibson2007Magnitude,
    Jibson2007Arias,
    Jibson2007AriasRatio,
)


def _motion(d: dict[str, Any]) -> GroundMotion:
    k = d["kind"]
    if k == "accelerogram":
        return Accelerogram(float(d["dt"]), [float(a) for a in d["acc"]])
    if k == "ambraseys_menu1988":
        return AmbraseysMenu1988(a_max=float(d["a_max"]))
    if k == "jibson2007":
        return Jibson2007(a_max=float(d["a_max"]))
    if k == "jibson2007_magnitude":
        return Jibson2007Magnitude(
            a_max=float(d["a_max"]), magnitude=float(d["magnitude"])
        )
    if k == "jibson2007_arias":
        return Jibson2007Arias(arias=float(d["arias"]))
    return Jibson2007AriasRatio(a_max=float(d["a_max"]), arias=float(d["arias"]))


@_strict
@dataclasses.dataclass(frozen=True)
class Newmark:
    method: Method | str
    motion: GroundMotion
    surface: Circle | Polyline | None = dataclasses.field(default=None, kw_only=True)

    def __post_init__(self) -> None:
        where = "Newmark"
        _set(self, "method", coerce(Method, self.method, f"{where} method"))
        if not isinstance(self.motion, GROUND_MOTIONS):
            raise ModelError(
                f"{where}: motion must be slope.params.Accelerogram(...) or an empirical formula (AmbraseysMenu1988, Jibson2007, ...), got {self.motion!r}"
            )
        if self.surface is not None and (
            not isinstance(self.surface, (Circle, Polyline))
        ):
            raise ModelError(
                f"{where}: surface must be a slope.params.Circle, a Polyline or None, got {self.surface!r}"
            )

    def _raw(self) -> dict[str, Any]:
        return {
            "method": Method(self.method).value,
            "motion": self.motion._raw(),
            "surface": None if self.surface is None else self.surface._raw(),
        }

    @classmethod
    def _from_raw(cls, d: dict[str, Any]) -> Newmark:
        s = d.get("surface")
        surf: Circle | Polyline | None = None
        if s is not None:
            surf = (
                Circle(float(s["xc"]), float(s["zc"]), float(s["r"]))
                if s["kind"] == "circle"
                else Polyline([(float(x), float(z)) for x, z in s["points"]])
            )
        return cls(Method(d["method"]), _motion(d["motion"]), surface=surf)


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Ellipsoid:
    xc: float
    yc: float = 0.0
    zc: float
    ax: float
    ay: float
    az: float

    def __post_init__(self) -> None:
        for name in ("xc", "yc", "zc"):
            _set(self, name, g.number("Ellipsoid", name, getattr(self, name)))
        for name in ("ax", "ay", "az"):
            _set(self, name, g.positive("Ellipsoid", name, getattr(self, name)))

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "ellipsoid",
            "xc": self.xc,
            "yc": self.yc,
            "zc": self.zc,
            "ax": self.ax,
            "ay": self.ay,
            "az": self.az,
        }


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class EllipsoidalEnds:
    length: float

    def __post_init__(self) -> None:
        _set(self, "length", g.positive("EllipsoidalEnds", "length", self.length))

    def _raw(self) -> dict[str, Any]:
        return {"kind": "ellipsoidal", "length": self.length}


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class PlanarEnds:
    resisting: bool = False

    def __post_init__(self) -> None:
        if not isinstance(self.resisting, bool):
            raise ModelError(
                f"PlanarEnds: resisting must be a bool, got {self.resisting!r}"
            )

    def _raw(self) -> dict[str, Any]:
        return {"kind": "planar", "resisting": self.resisting}


CylinderEnds = Union[EllipsoidalEnds, PlanarEnds]


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Cylinder:
    xc: float
    zc: float
    r: float
    y1: float
    y2: float
    ends: CylinderEnds

    def __post_init__(self) -> None:
        where = "Cylinder"
        for name in ("xc", "zc", "y1", "y2"):
            _set(self, name, g.number(where, name, getattr(self, name)))
        _set(self, "r", g.positive(where, "r", self.r))
        if self.y2 < self.y1:
            raise ModelError(f"{where}: y2 = {self.y2:g} < y1 = {self.y1:g}")
        if not isinstance(self.ends, (EllipsoidalEnds, PlanarEnds)):
            raise ModelError(
                f"{where}: ends must be slope.params.EllipsoidalEnds(length=...) or PlanarEnds(...), got {self.ends!r}"
            )

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "cylinder",
            "xc": self.xc,
            "zc": self.zc,
            "r": self.r,
            "y1": self.y1,
            "y2": self.y2,
            "ends": self.ends._raw(),
        }


def _surface3d(d: dict[str, Any]) -> Ellipsoid | Cylinder:
    if d["kind"] == "ellipsoid":
        return Ellipsoid(
            xc=float(d["xc"]),
            yc=float(d["yc"]),
            zc=float(d["zc"]),
            ax=float(d["ax"]),
            ay=float(d["ay"]),
            az=float(d["az"]),
        )
    e = d["ends"]
    ends: CylinderEnds = (
        EllipsoidalEnds(length=float(e["length"]))
        if e["kind"] == "ellipsoidal"
        else PlanarEnds(resisting=bool(e.get("resisting", False)))
    )
    return Cylinder(
        xc=float(d["xc"]),
        zc=float(d["zc"]),
        r=float(d["r"]),
        y1=float(d["y1"]),
        y2=float(d["y2"]),
        ends=ends,
    )


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class EllipsoidGrid:
    x: tuple[float, float, int]
    z: tuple[float, float, int]
    r: tuple[float, float, int]
    ratio: tuple[float, float, int]
    yc: float = 0.0
    refine: bool = True

    def __post_init__(self) -> None:
        where = "EllipsoidGrid"
        for name in ("x", "z", "r", "ratio"):
            _set(self, name, _range3(where, name, getattr(self, name)))
        for name in ("r", "ratio"):
            if not getattr(self, name)[0] > 0:
                raise ModelError(
                    f"{where}: {name} must start above 0, got {getattr(self, name)[0]:g}"
                )
        _set(self, "yc", g.number(where, "yc", self.yc))
        if not isinstance(self.refine, bool):
            raise ModelError(f"{where}: refine must be a bool, got {self.refine!r}")

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "ellipsoid_grid",
            "x": self.x,
            "z": self.z,
            "r": self.r,
            "ratio": self.ratio,
            "yc": self.yc,
            "refine": self.refine,
        }


Surfaces3d = Union[Ellipsoid, Cylinder, EllipsoidGrid]


def _search3d_raw(s: Surfaces3d) -> dict[str, Any]:
    if isinstance(s, EllipsoidGrid):
        return s._raw()
    return {"kind": "surface", "surface": s._raw()}


def _surfaces3d(d: dict[str, Any]) -> Surfaces3d:
    if d["kind"] == "surface":
        return _surface3d(d["surface"])
    return EllipsoidGrid(
        x=_range3_raw(d["x"]),
        z=_range3_raw(d["z"]),
        r=_range3_raw(d["r"]),
        ratio=_range3_raw(d["ratio"]),
        yc=float(d.get("yc", 0.0)),
        refine=bool(d.get("refine", False)),
    )


def _check_surfaces3d(where: str, value: Any) -> Surfaces3d:
    if not isinstance(value, (Ellipsoid, Cylinder, EllipsoidGrid)):
        raise ModelError(
            f"{where}: surfaces must be a slope.params Ellipsoid, Cylinder or EllipsoidGrid, got {value!r}"
        )
    return value


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Columns:
    nx: int = 40
    ny: int = 40

    def __post_init__(self) -> None:
        _set(self, "nx", g.count("Columns", "nx", self.nx, minimum=4))
        _set(self, "ny", g.count("Columns", "ny", self.ny, minimum=4))

    def _raw(self) -> dict[str, Any]:
        return {"nx": self.nx, "ny": self.ny}


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Extent:
    y_min: float | None = None
    y_max: float | None = None

    def __post_init__(self) -> None:
        for name in ("y_min", "y_max"):
            v = getattr(self, name)
            if v is not None:
                _set(self, name, g.number("Extent", name, v))
        if (
            self.y_min is not None
            and self.y_max is not None
            and (not self.y_min < self.y_max)
        ):
            raise ModelError(
                f"Extent: y_min = {self.y_min:g} must be below y_max = {self.y_max:g}"
            )

    def _raw(self) -> dict[str, Any]:
        return {"y_min": self.y_min, "y_max": self.y_max}

    @classmethod
    def _from_raw(cls, d: dict[str, Any]) -> Extent:
        lo, hi = (d.get("y_min"), d.get("y_max"))
        return cls(
            y_min=None if lo is None else float(lo),
            y_max=None if hi is None else float(hi),
        )


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class Calculation3d:
    methods: Sequence[Method | str] = (Method.BISHOP,)
    surfaces: Surfaces3d
    columns: Columns = dataclasses.field(default_factory=Columns)

    def __post_init__(self) -> None:
        where = "Calculation3d"
        if isinstance(self.methods, (str, Method)):
            raise ModelError(
                f'{where}: methods is a sequence of methods (write methods=["bishop"])'
            )
        ms = tuple((coerce(Method, m, f"{where} methods") for m in self.methods))
        if not ms:
            raise ModelError(f"{where}: give at least one method")
        if len(set(ms)) != len(ms):
            raise ModelError(f"{where}: a method is given twice")
        _set(self, "methods", ms)
        _set(self, "surfaces", _check_surfaces3d(where, self.surfaces))
        if not isinstance(self.columns, Columns):
            raise ModelError(
                f"{where}: columns must be a slope.params.Columns, got {self.columns!r}"
            )

    def _raw(self) -> dict[str, Any]:
        return {
            "methods": [Method(m).value for m in self.methods],
            "search": _search3d_raw(self.surfaces),
            "columns": self.columns._raw(),
        }

    @classmethod
    def _from_raw(cls, d: dict[str, Any]) -> Calculation3d:
        c = d.get("columns", {"nx": 40, "ny": 40})
        return cls(
            methods=[Method(m) for m in d["methods"]],
            surfaces=_surfaces3d(d["search"]),
            columns=Columns(nx=int(c["nx"]), ny=int(c["ny"])),
        )


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class LogSpiral:
    x: Axis = (None, None, 9)
    z: Axis = (None, None, 9)
    exit: Axis = (None, None, 9)
    refine: bool = True

    def __post_init__(self) -> None:
        for name in ("x", "z", "exit"):
            _set(self, name, _axis("LogSpiral", name, getattr(self, name)))
        if not isinstance(self.refine, bool):
            raise ModelError(f"LogSpiral: refine must be a bool, got {self.refine!r}")

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "log_spiral",
            "x": self.x,
            "z": self.z,
            "exit": self.exit,
            "refine": self.refine,
        }


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class MultiWedge:
    start: Surfaces
    method: Method | str = Method.SPENCER
    vertices: int = 4
    interfaces: Sequence[float] | None = None
    optimise: bool = True

    def __post_init__(self) -> None:
        where = "MultiWedge"
        _set(self, "start", _check_surfaces(where, self.start))
        _set(self, "method", coerce(Method, self.method, f"{where} method"))
        _set(self, "vertices", g.count(where, "vertices", self.vertices, minimum=2))
        if self.interfaces is not None:
            if isinstance(self.interfaces, (str, bytes)) or not isinstance(
                self.interfaces, Sequence
            ):
                raise ModelError(
                    f"{where}: interfaces must be a sequence of angles [rad] or None, got {self.interfaces!r}"
                )
            _set(
                self,
                "interfaces",
                tuple((g.number(where, "interfaces", a) for a in self.interfaces)),
            )
        if not isinstance(self.optimise, bool):
            raise ModelError(f"{where}: optimise must be a bool, got {self.optimise!r}")

    def _raw(self) -> dict[str, Any]:
        return {
            "kind": "multi_wedge",
            "start": self.start._raw(),
            "method": Method(self.method).value,
            "vertices": self.vertices,
            "interfaces": None if self.interfaces is None else list(self.interfaces),
            "optimise": self.optimise,
        }


Mechanism = Union[LogSpiral, MultiWedge]


def _mechanism(d: dict[str, Any]) -> Mechanism:
    if d["kind"] == "log_spiral":
        return LogSpiral(
            x=_axis_raw(d["x"]),
            z=_axis_raw(d["z"]),
            exit=_axis_raw(d["exit"]),
            refine=bool(d.get("refine", True)),
        )
    itf = d.get("interfaces")
    return MultiWedge(
        start=_surfaces(d["start"]),
        method=Method(d.get("method", "spencer")),
        vertices=int(d.get("vertices", 4)),
        interfaces=None if itf is None else [float(a) for a in itf],
        optimise=bool(d.get("optimise", True)),
    )


@_strict
@dataclasses.dataclass(frozen=True, kw_only=True)
class YieldDesign:
    mechanisms: Sequence[Mechanism]

    def __post_init__(self) -> None:
        _set(self, "mechanisms", _check_mechanisms("YieldDesign", self.mechanisms))

    def _raw(self) -> dict[str, Any]:
        return {"mechanisms": [m._raw() for m in self.mechanisms]}

    @classmethod
    def _from_raw(cls, d: dict[str, Any]) -> YieldDesign:
        return cls(mechanisms=[_mechanism(m) for m in d["mechanisms"]])


def _check_mechanisms(where: str, value: Any) -> tuple[Mechanism, ...]:
    if isinstance(value, (LogSpiral, MultiWedge)):
        raise ModelError(
            f"{where}: mechanisms is a sequence (write mechanisms=[{type(value).__name__}(...)])"
        )
    if isinstance(value, (str, bytes)) or not isinstance(value, Sequence):
        raise ModelError(
            f"{where}: mechanisms must be a sequence of LogSpiral or MultiWedge, got {value!r}"
        )
    out = tuple(value)
    if not out:
        raise ModelError(f"{where}: give at least one mechanism")
    for m in out:
        if not isinstance(m, (LogSpiral, MultiWedge)):
            raise ModelError(
                f"{where}: a mechanism must be a slope.params.LogSpiral or MultiWedge, got {m!r}"
            )
    return out
