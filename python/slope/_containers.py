from __future__ import annotations
import importlib
from collections.abc import Callable, Iterator, Sequence
from typing import TYPE_CHECKING, Any, Generic, TypeVar
from slope import _guard as g
from slope._entities import (
    REINFORCEMENT_CLASS,
    Anchor,
    Entity,
    Geosynthetic,
    Nail,
    Pile,
    Point,
    PoreGrid,
    Region,
    Reinforcement,
    Soil,
    WaterLine,
)
from slope._enums import GridQuantity, SituationKind, coerce
from slope._situations import Situation
from slope._stages import Stage
from slope.errors import GeometryError, ModelError, NotFoundError
from slope.params import (
    STAGE_ACTIONS,
    Calculation,
    Factors,
    PileSoilPressure,
    StageAction,
    Strength,
    _check_strength,
)

if TYPE_CHECKING:
    from slope._model import Model
E = TypeVar("E", bound=Entity)
__all__ = [
    "Collection",
    "Points",
    "Soils",
    "Regions",
    "WaterLines",
    "PoreGrids",
    "Reinforcements",
    "Situations",
    "Stages",
]


def _pd() -> Any:
    try:
        return importlib.import_module("pandas")
    except ImportError:
        raise ImportError("to_frame needs pandas (pip install pandas)") from None


def _name(where: str, name: Any) -> str:
    if not isinstance(name, str) or not name.strip():
        raise ModelError(f"{where}: the name must be a non-empty string, got {name!r}")
    return name


class Collection(Generic[E]):
    _entity: type[Entity] = Entity
    _sort = "entity"
    _plural = "entities"
    _by_name = False

    def __init__(self, model: Model) -> None:
        self._m = model

    def _make(self, i: int) -> E:
        return self._entity(self._m, i)

    @property
    def ids(self) -> list[int]:
        return [int(i) for i in self._m._raw._ids(self._sort)]

    def __len__(self) -> int:
        return len(self._m._raw._ids(self._sort))

    def __iter__(self) -> Iterator[E]:
        return (self._make(i) for i in self.ids)

    def __contains__(self, item: object) -> bool:
        if isinstance(item, self._entity):
            return item._m._lineage is self._m._lineage and item.id in self.ids
        return False

    def _find_name(self, name: str) -> int | None:
        for i in self.ids:
            if self._name_of(i) == name:
                return i
        return None

    def _name_of(self, i: int) -> str:
        return ""

    def __getitem__(self, key: int | str) -> E:
        if isinstance(key, self._entity):
            self._m._ref(key, self._entity, f"m.{self._plural}[...]")
            return self._make(key.id)
        if isinstance(key, str) and self._by_name:
            i = self._find_name(key)
            if i is None:
                names = [self._name_of(j) for j in self.ids]
                raise NotFoundError(
                    f"no {self._sort} named {key!r}{g.suggest(key, names)}",
                    kind=self._sort,
                    id=key,
                )
            return self._make(i)
        if isinstance(key, bool) or not isinstance(key, int):
            what = "an id (int) or a name (str)" if self._by_name else "an id (int)"
            raise TypeError(f"m.{self._plural}[...] takes {what}, got {key!r}")
        if key not in self.ids:
            raise NotFoundError(f"no {self._sort} {key}", kind=self._sort, id=key)
        return self._make(key)

    def where(self, predicate: Callable[[E], bool]) -> list[E]:
        return [e for e in self if predicate(e)]

    def remove(self, entity: E) -> None:
        i = self._m._ref(entity, self._entity, f"{self._plural}.remove")
        self._m._call(self._m._raw._remove, self._sort, i)

    def _rows(self) -> tuple[list[str], list[tuple[Any, ...]]]:
        return ([], [(e.id,) for e in self])

    def to_frame(self) -> Any:
        pd = _pd()
        cols, rows = self._rows()
        return pd.DataFrame(rows, columns=["id", *cols]).set_index("id")

    def __repr__(self) -> str:
        return f"<{len(self)} {self._plural}>"


class Points(Collection[Point]):
    _entity = Point
    _sort = "point"
    _plural = "points"

    def add(self, x: float, z: float) -> Point:
        xv, zv = (g.number("points.add", "x", x), g.number("points.add", "z", z))
        return Point(self._m, int(self._m._raw.add_point(xv, zv)))

    def at(self, x: float, z: float, *, tol: float = 1e-09) -> Point:
        xv, zv = (g.number("points.at", "x", x), g.number("points.at", "z", z))
        found = self._near(xv, zv, g.non_negative("points.at", "tol", tol))
        if found is None:
            raise NotFoundError(
                f"no point at ({xv:g}, {zv:g}) (tol {tol:g} m)", kind="point", id=None
            )
        return found

    def _near(self, x: float, z: float, tol: float) -> Point | None:
        raw = self._m._raw
        for i in raw._ids("point"):
            px, pz = raw._point(i)
            if abs(px - x) <= tol and abs(pz - z) <= tol:
                return Point(self._m, int(i))
        return None

    def move(self, point: Point, x: float, z: float) -> None:
        i = self._m._ref(point, Point, "points.move")
        xv, zv = (g.number("points.move", "x", x), g.number("points.move", "z", z))
        self._m._call(self._m._raw.set_point, i, xv, zv)

    def _rows(self) -> tuple[list[str], list[tuple[Any, ...]]]:
        raw = self._m._raw
        return (["x", "z"], [(int(i), *raw._point(i)) for i in raw._ids("point")])


class Soils(Collection[Soil]):
    _entity = Soil
    _sort = "soil"
    _plural = "soils"
    _by_name = True

    def _name_of(self, i: int) -> str:
        return str(self._m._raw._soil(i)["name"])

    def add(
        self,
        name: str,
        *,
        gamma: float,
        strength: Strength,
        gamma_sat: float | None = None,
        color: tuple[int, int, int] | None = None,
    ) -> Soil:
        spec = self._spec("soils.add", name, gamma, strength, gamma_sat, color)
        return Soil(self._m, int(self._m._call(self._m._raw.add_soil, spec)))

    def _spec(
        self,
        where: str,
        name: Any,
        gamma: Any,
        strength: Any,
        gamma_sat: Any,
        color: Any,
    ) -> dict[str, Any]:
        nm = _name(where, name)
        if self._find_name(nm) is not None:
            raise ModelError(f"{where}: a soil named {nm!r} exists already")
        gv = g.positive(where, "gamma", gamma)
        g.unit_check(where, "gamma", gv, "unit_weight", stacklevel=4)
        gs = None
        if gamma_sat is not None:
            gs = g.positive(where, "gamma_sat", gamma_sat)
            g.unit_check(where, "gamma_sat", gs, "unit_weight", stacklevel=4)
        strength = _check_strength(where, strength)
        spec: dict[str, Any] = {
            "name": nm,
            "gamma": gv,
            "gamma_sat": gs,
            "strength": strength._raw(),
        }
        if color is not None:
            try:
                rgb = tuple((int(c) for c in color))
            except (TypeError, ValueError):
                raise ModelError(
                    f"{where}: color must be (r, g, b), got {color!r}"
                ) from None
            if len(rgb) != 3 or not all((0 <= c <= 255 for c in rgb)):
                raise ModelError(
                    f"{where}: color must be three ints in 0-255, got {color!r}"
                )
            spec["color"] = rgb
        return spec

    def set_strength(self, soil: Soil, strength: Strength) -> None:
        where = "soils.set_strength"
        i = self._m._ref(soil, Soil, where)
        law = _check_strength(where, strength)
        self._m._call(self._m._raw.set_soil_strength, i, law._raw())

    def _rows(self) -> tuple[list[str], list[tuple[Any, ...]]]:
        return (
            ["name", "gamma", "gamma_sat", "strength"],
            [(s.id, s.name, s.gamma, s.gamma_sat, s.strength) for s in self],
        )


class Regions(Collection[Region]):
    _entity = Region
    _sort = "region"
    _plural = "regions"

    def add(self, soil: Soil, points: Sequence[Point]) -> Region:
        where = "regions.add"
        sid = self._m._ref(soil, Soil, where)
        ids = [self._m._ref(p, Point, where) for p in points]
        self._check_ring(ids)
        return Region(self._m, int(self._m._raw.add_region(sid, ids)))

    def _check_ring(self, ids: list[int]) -> None:
        if len(ids) < 3:
            raise GeometryError(
                f"a region needs at least three vertices, got {len(ids)}",
                code="region.degenerate",
                entities=[Point(self._m, i) for i in ids],
            )
        if len(set(ids)) != len(ids):
            rep = sorted({i for i in ids if ids.count(i) > 1})
            raise GeometryError(
                f"a region repeats its vertices {rep}",
                code="region.degenerate",
                entities=[Point(self._m, i) for i in rep],
            )

    def polygon(
        self,
        soil: Soil,
        coordinates: Sequence[tuple[float, float]],
        *,
        tol: float = 1e-09,
    ) -> Region:
        where = "regions.polygon"
        self._m._ref(soil, Soil, where)
        tolv = g.non_negative(where, "tol", tol)
        coords = [g.point(where, "coordinates", c) for c in coordinates]
        pts: list[Point] = []
        for x, z in coords:
            p = self._m.points._near(x, z, tolv)
            pts.append(p if p is not None else self._m.points.add(x, z))
        ids = [p.id for p in pts]
        if len(ids) >= 3 and len(set(ids)) != len(ids):
            rep = sorted({i for i in ids if ids.count(i) > 1})
            raise GeometryError(
                f"{where}: two vertices at the same place (point(s) {rep})",
                code="region.degenerate",
                entities=[Point(self._m, i) for i in rep],
            )
        return self.add(soil, pts)

    def _rows(self) -> tuple[list[str], list[tuple[Any, ...]]]:
        return (
            ["soil", "points", "area"],
            [(r.id, r.soil.name, [p.id for p in r.points], r.area) for r in self],
        )


class WaterLines(Collection[WaterLine]):
    _entity = WaterLine
    _sort = "water_line"
    _plural = "water_lines"

    def add(self, name: str, points: Sequence[tuple[float, float]]) -> WaterLine:
        where = "water_lines.add"
        nm = _name(where, name)
        pts = [g.point(where, "points", p) for p in points]
        if not pts:
            raise GeometryError(
                f"{where}: a water line needs at least one vertex", code="water.empty"
            )
        if any((b[0] <= a[0] for a, b in zip(pts, pts[1:]))):
            raise GeometryError(
                f"{where}: the abscissae must increase strictly",
                code="water.not_increasing",
            )
        return WaterLine(self._m, int(self._m._raw.add_water_line(nm, pts)))

    def _rows(self) -> tuple[list[str], list[tuple[Any, ...]]]:
        return (["name", "points"], [(w.id, w.name, list(w.points)) for w in self])


def _grid_points(where: str, points: Any) -> list[tuple[float, float, float]]:
    if isinstance(points, (str, bytes)) or not isinstance(points, Sequence):
        raise ModelError(
            f"{where}: points is a sequence of (x, z, value), got {points!r}"
        )
    pts = []
    for p in points:
        try:
            x, z, v = p
        except (TypeError, ValueError):
            raise ModelError(
                f"{where}: each point is (x, z, value), got {p!r}"
            ) from None
        pts.append(
            (
                g.number(where, "x", x),
                g.number(where, "z", z),
                g.number(where, "value", v),
            )
        )
    return pts


class PoreGrids(Collection[PoreGrid]):
    _entity = PoreGrid
    _sort = "pore_grid"
    _plural = "pore_grids"
    _by_name = True

    def _name_of(self, i: int) -> str:
        return str(self._m._raw._pore_grid(i)["name"])

    def add(
        self,
        name: str,
        points: Sequence[tuple[float, float, float]],
        *,
        quantity: GridQuantity | str,
    ) -> PoreGrid:
        where = "pore_grids.add"
        nm = _name(where, name)
        if self._find_name(nm) is not None:
            raise ModelError(
                f"{where}: a pore-pressure grid named {nm!r} exists already"
            )
        q = coerce(GridQuantity, quantity, f"{where} quantity")
        pts = _grid_points(where, points)
        if q is GridQuantity.PRESSURE and pts:
            g.unit_check(
                where, "the largest pressure", max((abs(p[2]) for p in pts)), "stress"
            )
        spec = {"name": nm, "quantity": q.value, "points": pts}
        return PoreGrid(self._m, int(self._m._call(self._m._raw.add_pore_grid, spec)))

    def set_points(
        self, grid: PoreGrid, points: Sequence[tuple[float, float, float]]
    ) -> None:
        where = "pore_grids.set_points"
        i = self._m._ref(grid, PoreGrid, where)
        pts = _grid_points(where, points)
        if grid.quantity is GridQuantity.PRESSURE and pts:
            g.unit_check(
                where, "the largest pressure", max((abs(p[2]) for p in pts)), "stress"
            )
        self._m._call(self._m._raw.set_pore_grid_points, i, pts)

    def _rows(self) -> tuple[list[str], list[tuple[Any, ...]]]:
        return (
            ["name", "quantity", "points"],
            [(p.id, p.name, p.quantity.value, list(p.points)) for p in self],
        )


class Reinforcements(Collection[Reinforcement]):
    _entity = Reinforcement
    _sort = "reinforcement"
    _plural = "reinforcements"

    def _make(self, i: int) -> Reinforcement:
        kind = str(self._m._raw._reinforcement(i)["kind"])
        return REINFORCEMENT_CLASS.get(kind, Reinforcement)(self._m, i)

    def _add(self, spec: dict[str, Any], name: str | None, kind: str) -> int:
        nid = max(self.ids, default=0) + 1
        spec["name"] = (
            f"{kind} {nid}" if name is None else _name(f"reinforcements.{kind}", name)
        )
        spec["kind"] = kind
        return int(self._m._call(self._m._raw.add_reinforcement, spec))

    def _bar(
        self,
        where: str,
        head: tuple[float, float],
        angle: float,
        spacing: float,
        tensile: float,
        bond: float,
        diameter: float,
    ) -> dict[str, Any]:
        d: dict[str, Any] = {
            "head": g.point(where, "head", head),
            "angle": g.angle(
                where,
                "angle",
                angle,
                low=-1.5707963267948966,
                high=1.5707963267948966,
                closed_high=True,
            ),
            "spacing": g.positive(where, "spacing", spacing),
            "tensile": g.positive(where, "tensile", tensile),
            "bond": g.non_negative(where, "bond", bond),
            "diameter": g.positive(where, "diameter", diameter),
        }
        g.unit_check(where, "tensile", d["tensile"], "force", stacklevel=4)
        g.unit_check(where, "bond", d["bond"], "bond", stacklevel=4)
        g.unit_check(where, "diameter", d["diameter"], "diameter", stacklevel=4)
        return d

    def nail(
        self,
        *,
        head: tuple[float, float],
        angle: float,
        length: float,
        spacing: float,
        tensile: float,
        bond: float,
        diameter: float,
        name: str | None = None,
    ) -> Nail:
        where = "reinforcements.nail"
        spec = self._bar(where, head, angle, spacing, tensile, bond, diameter)
        spec["length"] = g.positive(where, "length", length)
        return Nail(self._m, self._add(spec, name, "nail"))

    def anchor(
        self,
        *,
        head: tuple[float, float],
        angle: float,
        free_length: float,
        bond_length: float,
        spacing: float,
        tensile: float,
        bond: float,
        diameter: float,
        prestress: float = 0.0,
        name: str | None = None,
    ) -> Anchor:
        where = "reinforcements.anchor"
        spec = self._bar(where, head, angle, spacing, tensile, bond, diameter)
        spec["free_length"] = g.non_negative(where, "free_length", free_length)
        spec["bond_length"] = g.positive(where, "bond_length", bond_length)
        spec["prestress"] = g.non_negative(where, "prestress", prestress)
        g.unit_check(where, "prestress", spec["prestress"], "force")
        return Anchor(self._m, self._add(spec, name, "anchor"))

    def geosynthetic(
        self,
        *,
        z: float,
        x1: float,
        x2: float,
        tensile: float,
        interface: float = 1.0,
        name: str | None = None,
    ) -> Geosynthetic:
        where = "reinforcements.geosynthetic"
        a, b = (g.number(where, "x1", x1), g.number(where, "x2", x2))
        if not b > a:
            raise ModelError(f"{where}: x2 must be > x1, got x1={a:g}, x2={b:g}")
        t = g.positive(where, "tensile", tensile)
        g.unit_check(where, "tensile", t, "line_force")
        ratio = g.positive(where, "interface", interface)
        if ratio > 1.5:
            raise ModelError(f"{where}: interface must be in (0, 1.5], got {ratio:g}")
        spec = {
            "z": g.number(where, "z", z),
            "x1": a,
            "x2": b,
            "tensile": t,
            "interface": ratio,
        }
        return Geosynthetic(self._m, self._add(spec, name, "geosynthetic"))

    def pile(
        self,
        *,
        x: float,
        z_top: float,
        z_bottom: float,
        spacing: float,
        shear: float,
        soil_pressure: PileSoilPressure | None = None,
        name: str | None = None,
    ) -> Pile:
        where = "reinforcements.pile"
        top, bottom = (
            g.number(where, "z_top", z_top),
            g.number(where, "z_bottom", z_bottom),
        )
        if not bottom < top:
            raise ModelError(
                f"{where}: z_bottom must be < z_top, got {bottom:g} >= {top:g}"
            )
        sp = g.positive(where, "spacing", spacing)
        if soil_pressure is not None and (
            not isinstance(soil_pressure, PileSoilPressure)
        ):
            raise ModelError(
                f"{where}: soil_pressure must be a slope.params.PileSoilPressure or None, got {soil_pressure!r}"
            )
        if soil_pressure is not None and (not soil_pressure.shear_limit):
            v = g.non_negative(where, "shear", shear)
        else:
            v = g.positive(where, "shear", shear)
        g.unit_check(where, "shear", v, "force")
        if soil_pressure is not None and (not soil_pressure.diameter < sp):
            raise ModelError(
                f"{where}: the pile diameter must be below the spacing, got diameter={soil_pressure.diameter:g} >= spacing={sp:g}"
            )
        spec = {
            "x": g.number(where, "x", x),
            "z_top": top,
            "z_bottom": bottom,
            "spacing": sp,
            "shear": v,
            "soil_pressure": None if soil_pressure is None else soil_pressure._raw(),
        }
        return Pile(self._m, self._add(spec, name, "pile"))

    def _rows(self) -> tuple[list[str], list[tuple[Any, ...]]]:
        return (["kind", "name"], [(r.id, r.kind.value, r.name) for r in self])


class Situations(Collection[Situation]):
    _entity = Situation
    _sort = "situation"
    _plural = "situations"
    _by_name = True

    def _name_of(self, i: int) -> str:
        return str(self._m._raw._situation(i)["name"])

    def add(
        self,
        name: str,
        *,
        kind: SituationKind | str = SituationKind.DURABLE,
        factors: Factors | None = None,
    ) -> Situation:
        where = "situations.add"
        nm = _name(where, name)
        if self._find_name(nm) is not None:
            raise ModelError(f"{where}: a situation named {nm!r} exists already")
        k = coerce(SituationKind, kind, f"{where} kind")
        f = Factors() if factors is None else factors
        if not isinstance(f, Factors):
            raise ModelError(
                f"{where}: factors must be a slope.params.Factors (slope.factors.by_key(...)), got {factors!r}"
            )
        spec = {"name": nm, "kind": k.value, "factors": f._raw()}
        return Situation(self._m, int(self._m._call(self._m._raw.add_situation, spec)))

    def _rows(self) -> tuple[list[str], list[tuple[Any, ...]]]:
        return (
            ["name", "kind", "factors", "required", "loads", "kh", "kv"],
            [
                (
                    s.id,
                    s.name,
                    s.kind.value,
                    s.factors.name,
                    s.factors.required,
                    len(s.loads),
                    s.kh,
                    s.kv,
                )
                for s in self
            ],
        )


class Stages(Collection[Stage]):
    _entity = Stage
    _sort = "stage"
    _plural = "stages"
    _by_name = True

    def _name_of(self, i: int) -> str:
        return str(self._m._raw._stage(i)["name"])

    def _phasing(self) -> dict[str, Any] | None:
        d: dict[str, Any] | None = self._m._raw._phasing()
        return d

    @property
    def situation(self) -> Situation | None:
        p = self._phasing()
        return None if p is None else Situation(self._m, int(p["situation"]))

    @property
    def unbuilt(self) -> tuple[Region, ...]:
        p = self._phasing()
        return (
            ()
            if p is None
            else tuple((Region(self._m, int(i)) for i in p.get("inactive_regions", [])))
        )

    def start(self, situation: Situation, *, unbuilt: Sequence[Region] = ()) -> None:
        where = "stages.start"
        sid = self._m._ref(situation, Situation, where)
        if isinstance(unbuilt, Region) or not isinstance(unbuilt, Sequence):
            raise ModelError(
                f"{where}: unbuilt is a sequence of Region, got {unbuilt!r}"
            )
        regions = [self._m._ref(r, Region, f"{where} unbuilt") for r in unbuilt]
        p = self._phasing()
        stages = [] if p is None else p["stages"]
        self._m._call(
            self._m._raw.set_phasing,
            {"situation": sid, "inactive_regions": regions, "stages": stages},
        )

    def add(
        self,
        name: str,
        *,
        actions: Sequence[StageAction] = (),
        calculation: Calculation | None = None,
    ) -> Stage:
        where = "stages.add"
        if self._phasing() is None:
            raise ModelError(
                f"{where}: say where the stages start first: m.stages.start(situation)"
            )
        nm = _name(where, name)
        if self._find_name(nm) is not None:
            raise ModelError(f"{where}: a stage named {nm!r} exists already")
        if isinstance(actions, STAGE_ACTIONS) or not isinstance(actions, Sequence):
            raise ModelError(
                f"{where}: actions is a sequence of stage actions (write actions=[...]), got {actions!r}"
            )
        raw_actions = []
        for a in actions:
            if not isinstance(a, STAGE_ACTIONS):
                raise ModelError(
                    f"{where}: {a!r} is not a stage action (slope.params.RemoveRegions, SetStrength ...)"
                )
            raw_actions.append(a._raw(self._m))
        if calculation is not None and (not isinstance(calculation, Calculation)):
            raise ModelError(
                f"{where}: calculation must be a slope.params.Calculation or None, got {calculation!r}"
            )
        spec = {
            "name": nm,
            "actions": raw_actions,
            "calculation": None if calculation is None else calculation._raw(),
        }
        return Stage(self._m, int(self._m._call(self._m._raw.add_stage, spec)))

    def clear(self) -> None:
        self._m._call(self._m._raw.set_phasing, None)

    def _rows(self) -> tuple[list[str], list[tuple[Any, ...]]]:
        return (["name", "actions"], [(s.id, s.name, len(s.actions)) for s in self])

    def __repr__(self) -> str:
        sit = self.situation
        start = "" if sit is None else f" from {sit.name!r}"
        return f"<{len(self)} stages{start}>"


for _cls in (
    Collection,
    Points,
    Soils,
    Regions,
    WaterLines,
    PoreGrids,
    Reinforcements,
    Situations,
    Stages,
):
    g.checked_class(_cls)
