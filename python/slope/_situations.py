from __future__ import annotations
from collections.abc import Mapping
from typing import TYPE_CHECKING, Any, NamedTuple
from slope import _guard as g
from slope._entities import Entity, PoreGrid, Reinforcement, Soil, WaterLine
from slope._enums import DrawdownProcedure, LoadNature, PoreKind, SituationKind, coerce
from slope.errors import ModelError
from slope.params import (
    Factors,
    MohrCoulomb,
    Newmark,
    REnvelope,
    SeismicCode,
    Undrained,
)

if TYPE_CHECKING:
    from slope._model import Model
__all__ = ["Situation", "StripLoad", "LineLoad", "SoilWater", "Water", "Drawdown"]


class StripLoad(NamedTuple):
    x1: float
    x2: float
    q1: float
    q2: float
    nature: LoadNature


class LineLoad(NamedTuple):
    x: float
    fx: float
    fz: float
    nature: LoadNature


class SoilWater(NamedTuple):
    kind: PoreKind
    line: WaterLine | None
    ru: float | None
    grid: PoreGrid | None = None


class Drawdown(NamedTuple):
    before: WaterLine
    procedure: DrawdownProcedure
    soils: Mapping[Soil, REnvelope]


class Water(NamedTuple):
    phreatic: WaterLine | None
    soils: Mapping[Soil, SoilWater]
    drawdown: Drawdown | None
    grid: PoreGrid | None = None


def _load_of(ld: dict[str, Any]) -> StripLoad | LineLoad:
    nature = LoadNature(ld["nature"])
    if ld["kind"] == "strip":
        return StripLoad(
            float(ld["x1"]), float(ld["x2"]), float(ld["q1"]), float(ld["q2"]), nature
        )
    return LineLoad(float(ld["x"]), float(ld["fx"]), float(ld["fz"]), nature)


def _load_raw(where: str, load: Any) -> dict[str, Any]:
    if isinstance(load, StripLoad):
        a, b = (g.number(where, "x1", load.x1), g.number(where, "x2", load.x2))
        if not b > a:
            raise ModelError(f"{where}: x2 must be > x1, got x1={a:g}, x2={b:g}")
        q1, q2 = (g.number(where, "q1", load.q1), g.number(where, "q2", load.q2))
        g.unit_check(where, "q1", q1, "stress", stacklevel=5)
        g.unit_check(where, "q2", q2, "stress", stacklevel=5)
        nat = coerce(LoadNature, load.nature, f"{where} nature")
        return {
            "kind": "strip",
            "x1": a,
            "x2": b,
            "q1": q1,
            "q2": q2,
            "nature": nat.value,
        }
    if isinstance(load, LineLoad):
        x, fx, fz = (
            g.number(where, "x", load.x),
            g.number(where, "fx", load.fx),
            g.number(where, "fz", load.fz),
        )
        g.unit_check(where, "fx", fx, "line_force", stacklevel=5)
        g.unit_check(where, "fz", fz, "line_force", stacklevel=5)
        nat = coerce(LoadNature, load.nature, f"{where} nature")
        return {"kind": "line", "x": x, "fx": fx, "fz": fz, "nature": nat.value}
    raise ModelError(
        f"{where}: a load is a slope.kinds.StripLoad or LineLoad, got {load!r}"
    )


def _water_of(model: Model, w: dict[str, Any]) -> Water:
    line = None if w["phreatic"] is None else WaterLine(model, int(w["phreatic"]))
    soils: dict[Soil, SoilWater] = {}
    for sw in w["soils"]:
        c = sw["condition"]
        kind = PoreKind(c["kind"])
        soils[Soil(model, int(sw["soil"]))] = SoilWater(
            kind,
            WaterLine(model, int(c["line"])) if kind is PoreKind.LINE else None,
            float(c["ru"]) if kind is PoreKind.RU else None,
            PoreGrid(model, int(c["grid"])) if kind is PoreKind.GRID else None,
        )
    dd = w.get("drawdown")
    drawdown = None
    if dd is not None:
        envelopes = {
            Soil(model, int(e["soil"])): REnvelope(
                c_r=float(e["c_r"]), phi_r=float(e["phi_r"])
            )
            for e in dd.get("soils", [])
        }
        drawdown = Drawdown(
            WaterLine(model, int(dd["before"])),
            DrawdownProcedure(dd.get("procedure", "three_stage")),
            envelopes,
        )
    grid = None if w.get("grid") is None else PoreGrid(model, int(w["grid"]))
    return Water(line, soils, drawdown, grid)


def _water_raw(model: Model, where: str, water: Any) -> dict[str, Any]:
    if not isinstance(water, Water):
        raise ModelError(
            f"{where}: a slope.kinds.Water is expected (read one with situation.water), got {water!r}"
        )
    phreatic = (
        None
        if water.phreatic is None
        else model._ref(water.phreatic, WaterLine, f"{where} phreatic")
    )
    if not isinstance(water.soils, Mapping):
        raise ModelError(
            f"{where}: Water.soils must be a mapping Soil -> SoilWater, got {water.soils!r}"
        )
    rows = []
    for soil, sw in water.soils.items():
        sid = model._ref(soil, Soil, f"{where} soils")
        if not isinstance(sw, SoilWater):
            raise ModelError(
                f"{where}: the condition of {soil!r} must be a slope.kinds.SoilWater, got {sw!r}"
            )
        kind = coerce(PoreKind, sw.kind, f"{where} kind")
        cond: dict[str, Any]
        if kind is PoreKind.LINE:
            if sw.line is None:
                raise ModelError(f"{where}: SoilWater of kind 'line' needs its line")
            cond = {
                "kind": "line",
                "line": model._ref(sw.line, WaterLine, f"{where} line"),
            }
        elif kind is PoreKind.RU:
            r = g.number(where, "ru", sw.ru)
            if not 0.0 <= r < 1.0:
                raise ModelError(f"{where}: ru must be in [0, 1), got {r:g}")
            cond = {"kind": "ru", "ru": r}
        elif kind is PoreKind.GRID:
            if sw.grid is None:
                raise ModelError(f"{where}: SoilWater of kind 'grid' needs its grid")
            cond = {
                "kind": "grid",
                "grid": model._ref(sw.grid, PoreGrid, f"{where} grid"),
            }
        else:
            cond = {"kind": "dry"}
        rows.append({"soil": sid, "condition": cond})
    grid = getattr(water, "grid", None)
    out: dict[str, Any] = {
        "phreatic": phreatic,
        "soils": rows,
        "grid": None if grid is None else model._ref(grid, PoreGrid, f"{where} grid"),
    }
    dd = water.drawdown
    if dd is not None:
        if not isinstance(dd, Drawdown):
            raise ModelError(
                f"{where}: Water.drawdown must be a slope.kinds.Drawdown or None, got {dd!r}"
            )
        envs = []
        for soil, env in dd.soils.items():
            sid = model._ref(soil, Soil, f"{where} drawdown soils")
            if not isinstance(env, REnvelope):
                raise ModelError(
                    f"{where}: the R envelope of {soil!r} must be a slope.params.REnvelope, got {env!r}"
                )
            envs.append({"soil": sid, "c_r": env.c_r, "phi_r": env.phi_r})
        out["drawdown"] = {
            "before": model._ref(dd.before, WaterLine, f"{where} drawdown before"),
            "procedure": coerce(
                DrawdownProcedure, dd.procedure, f"{where} procedure"
            ).value,
            "soils": envs,
        }
    return out


class Situation(Entity):
    __slots__ = ()
    _sort = "situation"

    def _d(self) -> dict[str, Any]:
        d: dict[str, Any] = self._m._call(self._m._raw._situation, self.id)
        return d

    @property
    def name(self) -> str:
        return str(self._d()["name"])

    @property
    def kind(self) -> SituationKind:
        return SituationKind(self._d()["kind"])

    @property
    def factors(self) -> Factors:
        return Factors._from_raw(self._d()["factors"])

    @property
    def water(self) -> Water:
        return _water_of(self._m, self._d()["water"])

    @property
    def loads(self) -> tuple[StripLoad | LineLoad, ...]:
        return tuple((_load_of(ld) for ld in self._d()["loads"]))

    @property
    def kh(self) -> float:
        s = self._d()["seismic"]
        return 0.0 if s is None else float(s["kh"])

    @property
    def kv(self) -> float:
        s = self._d()["seismic"]
        return 0.0 if s is None else float(s["kv"])

    @property
    def seismic_code(self) -> SeismicCode | None:
        c = self._d().get("seismic_code")
        return None if c is None else SeismicCode._from_raw(c)

    @property
    def newmark(self) -> Newmark | None:
        n = self._d().get("newmark")
        return None if n is None else Newmark._from_raw(n)

    @property
    def inactive(self) -> tuple[Reinforcement, ...]:
        out = []
        for i in self._d()["inactive_reinforcements"]:
            out.append(
                self._m.reinforcements[int(i)]
                if int(i) in self._m.reinforcements.ids
                else Reinforcement(self._m, int(i))
            )
        return tuple(out)

    def __repr__(self) -> str:
        d = self._d()
        return f"Situation({self.id}, {d['name']!r}, {d['kind']}, {d['factors']['name']!r}, {len(d['loads'])} load(s))"

    def _sid(self) -> int:
        return self._m._ref(self, Situation, "situation")

    def phreatic(self, line: WaterLine | None) -> None:
        sid = self._sid()
        lid = None if line is None else self._m._ref(line, WaterLine, "phreatic")
        self._m._call(self._m._raw.set_phreatic, sid, lid)

    def pore_grid(self, grid: PoreGrid | None) -> None:
        sid = self._sid()
        gid = None if grid is None else self._m._ref(grid, PoreGrid, "pore_grid")
        self._m._call(self._m._raw.set_water_grid, sid, gid)

    def soil_water(
        self,
        soil: Soil,
        *,
        line: WaterLine | None = None,
        ru: float | None = None,
        grid: PoreGrid | None = None,
        dry: bool = False,
        phreatic: bool = False,
    ) -> None:
        sid = self._sid()
        given = [
            line is not None,
            ru is not None,
            grid is not None,
            bool(dry),
            bool(phreatic),
        ]
        if sum(given) != 1:
            raise ModelError(
                "soil_water: give exactly one of line=, ru=, grid=, dry=True, phreatic=True"
            )
        s = self._m._ref(soil, Soil, "soil_water")
        cond: dict[str, Any] | None
        if line is not None:
            cond = {
                "kind": "line",
                "line": self._m._ref(line, WaterLine, "soil_water line"),
            }
        elif ru is not None:
            r = g.number("soil_water", "ru", ru)
            if not 0.0 <= r < 1.0:
                raise ModelError(f"soil_water: ru must be in [0, 1), got {r:g}")
            cond = {"kind": "ru", "ru": r}
        elif grid is not None:
            cond = {
                "kind": "grid",
                "grid": self._m._ref(grid, PoreGrid, "soil_water grid"),
            }
        elif dry:
            cond = {"kind": "dry"}
        else:
            cond = None
        self._m._call(self._m._raw.set_soil_water, sid, s, cond)

    def drawdown(
        self,
        before: WaterLine | None,
        *,
        soils: Mapping[Soil, REnvelope] | None = None,
        procedure: DrawdownProcedure | str = DrawdownProcedure.THREE_STAGE,
    ) -> None:
        where = "drawdown"
        sid = self._sid()
        proc = coerce(DrawdownProcedure, procedure, f"{where} procedure")
        if before is None:
            if soils is not None:
                raise ModelError(
                    f"{where}: soils= is given without the line before the drawdown (before=None removes the drawdown)"
                )
            self._m._call(self._m._raw.set_drawdown, sid, None)
            return
        line = self._m._ref(before, WaterLine, f"{where} before")
        if soils is None:
            raise ModelError(
                f"{where}: give soils=, the soils that do not drain and their R envelope ({{soil: slope.params.REnvelope(...)}}; {{}} for none)"
            )
        if not isinstance(soils, Mapping):
            raise ModelError(
                f"{where}: soils must be a mapping Soil -> slope.params.REnvelope, got {soils!r}"
            )
        rows = []
        for soil, env in soils.items():
            s = self._m._ref(soil, Soil, f"{where} soils")
            if not isinstance(env, REnvelope):
                raise ModelError(
                    f"{where}: the R envelope of {soil!r} must be a slope.params.REnvelope, got {env!r}"
                )
            if not isinstance(soil.strength, MohrCoulomb):
                what = (
                    "undrained"
                    if isinstance(soil.strength, Undrained)
                    else "not a Mohr-Coulomb soil"
                )
                raise ModelError(
                    f"{where}: {soil!r} is {what}: its drawdown strength needs an effective (c', phi') envelope"
                )
            rows.append({"soil": s, "c_r": env.c_r, "phi_r": env.phi_r})
        self._m._call(
            self._m._raw.set_drawdown,
            sid,
            {"before": line, "procedure": proc.value, "soils": rows},
        )

    def strip_load(
        self,
        *,
        x1: float,
        x2: float,
        q: float,
        q2: float | None = None,
        nature: LoadNature | str = LoadNature.VARIABLE,
    ) -> None:
        sid = self._sid()
        a, b = (g.number("strip_load", "x1", x1), g.number("strip_load", "x2", x2))
        if not b > a:
            raise ModelError(f"strip_load: x2 must be > x1, got x1={a:g}, x2={b:g}")
        q1v = g.number("strip_load", "q", q)
        q2v = q1v if q2 is None else g.number("strip_load", "q2", q2)
        g.unit_check("strip_load", "q", q1v, "stress")
        if q2 is not None:
            g.unit_check("strip_load", "q2", q2v, "stress")
        nat = coerce(LoadNature, nature, "strip_load nature")
        self._m._call(
            self._m._raw.add_load,
            sid,
            {
                "kind": "strip",
                "x1": a,
                "x2": b,
                "q1": q1v,
                "q2": q2v,
                "nature": nat.value,
            },
        )

    def line_load(
        self,
        *,
        x: float,
        fx: float = 0.0,
        fz: float = 0.0,
        nature: LoadNature | str = LoadNature.VARIABLE,
    ) -> None:
        sid = self._sid()
        xv, fxv, fzv = (
            g.number("line_load", "x", x),
            g.number("line_load", "fx", fx),
            g.number("line_load", "fz", fz),
        )
        g.unit_check("line_load", "fx", fxv, "line_force")
        g.unit_check("line_load", "fz", fzv, "line_force")
        nat = coerce(LoadNature, nature, "line_load nature")
        self._m._call(
            self._m._raw.add_load,
            sid,
            {"kind": "line", "x": xv, "fx": fxv, "fz": fzv, "nature": nat.value},
        )

    def clear_loads(self) -> None:
        self._m._call(self._m._raw.clear_loads, self._sid())

    def seismic(self, *, kh: float, kv: float = 0.0) -> None:
        sid = self._sid()
        h, v = (g.number("seismic", "kh", kh), g.number("seismic", "kv", kv))
        for name, val in (("kh", h), ("kv", v)):
            if not 0.0 <= val < 1.0:
                raise ModelError(f"seismic: {name} must be in [0, 1), got {val:g}")
        self._m._call(
            self._m._raw.set_seismic, sid, None if h == 0.0 and v == 0.0 else (h, v)
        )

    def set_seismic_code(self, code: SeismicCode | None) -> None:
        if code is not None and (not isinstance(code, SeismicCode)):
            raise ModelError(
                f"set_seismic_code: a slope.params.SeismicCode or None is expected, got {code!r}"
            )
        self._m._call(
            self._m._raw.set_seismic_code,
            self._sid(),
            None if code is None else code._raw(),
        )

    def set_newmark(self, analysis: Newmark | None) -> None:
        if analysis is not None and (not isinstance(analysis, Newmark)):
            raise ModelError(
                f"set_newmark: a slope.params.Newmark or None is expected, got {analysis!r}"
            )
        self._m._call(
            self._m._raw.set_newmark,
            self._sid(),
            None if analysis is None else analysis._raw(),
        )

    def set_factors(self, factors: Factors) -> None:
        sid = self._sid()
        if not isinstance(factors, Factors):
            raise ModelError(
                f"set_factors: a slope.params.Factors is expected (slope.factors.by_key(...)), got {factors!r}"
            )
        self._m._call(self._m._raw.set_factors, sid, factors._raw())

    def deactivate(self, reinforcement: Reinforcement) -> None:
        r = self._m._ref(reinforcement, Reinforcement, "deactivate")
        self._m._call(self._m._raw.set_reinforcement_active, self._sid(), r, False)

    def activate(self, reinforcement: Reinforcement) -> None:
        r = self._m._ref(reinforcement, Reinforcement, "activate")
        self._m._call(self._m._raw.set_reinforcement_active, self._sid(), r, True)


g.checked_class(Situation)
