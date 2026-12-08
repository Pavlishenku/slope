from __future__ import annotations
from typing import TYPE_CHECKING, Any, ClassVar
from slope._enums import GridQuantity, ReinforcementKind
from slope.params import PileSoilPressure, Strength, _strength

if TYPE_CHECKING:
    from slope._model import Model
__all__ = [
    "Entity",
    "Point",
    "Soil",
    "Region",
    "WaterLine",
    "PoreGrid",
    "Reinforcement",
    "Nail",
    "Anchor",
    "Geosynthetic",
    "Pile",
]


class Entity:
    __slots__ = ("_m", "id")
    _sort: ClassVar[str] = "entity"

    def __init__(self, model: Model, id: int) -> None:
        self._m = model
        self.id = id

    @property
    def model(self) -> Model:
        return self._m

    def __eq__(self, other: object) -> bool:
        return (
            isinstance(other, Entity)
            and other._sort == self._sort
            and (other.id == self.id)
            and (other._m._lineage is self._m._lineage)
        )

    def __hash__(self) -> int:
        return hash((id(self._m._lineage), self._sort, self.id))

    def __repr__(self) -> str:
        return f"{type(self).__name__}({self.id})"

    def __reduce__(self) -> Any:
        raise TypeError(
            f"a {type(self).__name__} is a handle on a live model: it does not pickle (keep its id, and read it back with m.<collection>[id])"
        )


class Point(Entity):
    __slots__ = ()
    _sort = "point"

    @property
    def xz(self) -> tuple[float, float]:
        x, z = self._m._call(self._m._raw._point, self.id)
        return (float(x), float(z))

    @property
    def x(self) -> float:
        return self.xz[0]

    @property
    def z(self) -> float:
        return self.xz[1]

    def __repr__(self) -> str:
        x, z = self.xz
        return f"Point({self.id}, x={x!r}, z={z!r})"


class Soil(Entity):
    __slots__ = ()
    _sort = "soil"

    def _d(self) -> dict[str, Any]:
        d: dict[str, Any] = self._m._call(self._m._raw._soil, self.id)
        return d

    @property
    def name(self) -> str:
        return str(self._d()["name"])

    @property
    def gamma(self) -> float:
        return float(self._d()["gamma"])

    @property
    def gamma_sat(self) -> float | None:
        v = self._d()["gamma_sat"]
        return None if v is None else float(v)

    @property
    def strength(self) -> Strength:
        return _strength(self._d()["strength"])

    @property
    def color(self) -> tuple[int, int, int]:
        r, g, b = self._d()["color"]
        return (int(r), int(g), int(b))

    def __repr__(self) -> str:
        d = self._d()
        s = _strength(d["strength"])
        law = s.__class__.__name__
        return f"Soil({self.id}, {d['name']!r}, gamma={float(d['gamma']):g}, {law})"


class Region(Entity):
    __slots__ = ()
    _sort = "region"

    def _d(self) -> tuple[int, list[int]]:
        soil, pts = self._m._call(self._m._raw._region, self.id)
        return (int(soil), [int(p) for p in pts])

    @property
    def soil(self) -> Soil:
        return Soil(self._m, self._d()[0])

    @property
    def points(self) -> tuple[Point, ...]:
        return tuple((Point(self._m, i) for i in self._d()[1]))

    @property
    def polygon(self) -> tuple[tuple[float, float], ...]:
        return tuple((p.xz for p in self.points))

    @property
    def area(self) -> float:
        poly = self.polygon
        s = 0.0
        for (x1, z1), (x2, z2) in zip(poly, poly[1:] + poly[:1]):
            s += x1 * z2 - x2 * z1
        return abs(s) / 2.0

    def __repr__(self) -> str:
        soil, pts = self._d()
        return f"Region({self.id}, soil={soil}, points={pts})"


class WaterLine(Entity):
    __slots__ = ()
    _sort = "water_line"

    @property
    def name(self) -> str:
        return str(self._m._call(self._m._raw._water_line, self.id)[0])

    @property
    def points(self) -> tuple[tuple[float, float], ...]:
        pts = self._m._call(self._m._raw._water_line, self.id)[1]
        return tuple(((float(x), float(z)) for x, z in pts))

    def __repr__(self) -> str:
        name, pts = self._m._call(self._m._raw._water_line, self.id)
        return f"WaterLine({self.id}, {name!r}, {len(pts)} points)"


class PoreGrid(Entity):
    __slots__ = ()
    _sort = "pore_grid"

    def _d(self) -> dict[str, Any]:
        d: dict[str, Any] = self._m._call(self._m._raw._pore_grid, self.id)
        return d

    @property
    def name(self) -> str:
        return str(self._d()["name"])

    @property
    def quantity(self) -> GridQuantity:
        return GridQuantity(self._d().get("quantity", "pressure"))

    @property
    def points(self) -> tuple[tuple[float, float, float], ...]:
        return tuple(
            ((float(x), float(z), float(v)) for x, z, v in self._d()["points"])
        )

    def __repr__(self) -> str:
        d = self._d()
        return f"PoreGrid({self.id}, {d['name']!r}, {d.get('quantity', 'pressure')}, {len(d['points'])} points)"


class Reinforcement(Entity):
    __slots__ = ()
    _sort = "reinforcement"

    def _d(self) -> dict[str, Any]:
        d: dict[str, Any] = self._m._call(self._m._raw._reinforcement, self.id)
        return d

    def _f(self, key: str) -> float:
        return float(self._d()[key])

    @property
    def kind(self) -> ReinforcementKind:
        return ReinforcementKind(self._d()["kind"])

    @property
    def name(self) -> str:
        return str(self._d()["name"])

    def __repr__(self) -> str:
        d = self._d()
        return f"{type(self).__name__}({self.id}, {d['name']!r})"


class _Bar(Reinforcement):
    __slots__ = ()

    @property
    def head(self) -> tuple[float, float]:
        x, z = self._d()["head"]
        return (float(x), float(z))

    @property
    def angle(self) -> float:
        return self._f("angle")

    @property
    def spacing(self) -> float:
        return self._f("spacing")

    @property
    def tensile(self) -> float:
        return self._f("tensile")

    @property
    def bond(self) -> float:
        return self._f("bond")

    @property
    def diameter(self) -> float:
        return self._f("diameter")


class Nail(_Bar):
    __slots__ = ()

    @property
    def length(self) -> float:
        return self._f("length")


class Anchor(_Bar):
    __slots__ = ()

    @property
    def free_length(self) -> float:
        return self._f("free_length")

    @property
    def bond_length(self) -> float:
        return self._f("bond_length")

    @property
    def prestress(self) -> float:
        return self._f("prestress")


class Geosynthetic(Reinforcement):
    __slots__ = ()

    @property
    def z(self) -> float:
        return self._f("z")

    @property
    def x1(self) -> float:
        return self._f("x1")

    @property
    def x2(self) -> float:
        return self._f("x2")

    @property
    def tensile(self) -> float:
        return self._f("tensile")

    @property
    def interface(self) -> float:
        return self._f("interface")


class Pile(Reinforcement):
    __slots__ = ()

    @property
    def x(self) -> float:
        return self._f("x")

    @property
    def z_top(self) -> float:
        return self._f("z_top")

    @property
    def z_bottom(self) -> float:
        return self._f("z_bottom")

    @property
    def spacing(self) -> float:
        return self._f("spacing")

    @property
    def shear(self) -> float:
        return self._f("shear")

    @property
    def soil_pressure(self) -> PileSoilPressure | None:
        d = self._d().get("soil_pressure")
        return None if d is None else PileSoilPressure._from_raw(d)


REINFORCEMENT_CLASS: dict[str, type[Reinforcement]] = {
    "nail": Nail,
    "anchor": Anchor,
    "geosynthetic": Geosynthetic,
    "pile": Pile,
}
