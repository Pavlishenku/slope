from __future__ import annotations
import functools
import uuid
from collections.abc import Sequence
from typing import Any, overload
from slope import _guard as g
from slope import _slope
from slope._containers import (
    Points,
    PoreGrids,
    Reinforcements,
    Regions,
    Situations,
    Soils,
    Stages,
    WaterLines,
)
from slope._entities import Entity
from slope._enums import InterSliceFunction, Level, Method, coerce
from slope._options import CancelToken, threads_for
from slope._situations import Situation
from slope.errors import IdKindError, ModelError, NotFoundError
from slope.errors import _from_extension
from slope.params import (
    Approach,
    Calculation,
    Mechanism,
    ReliabilityStudy,
    Surfaces,
    TensionCrack,
    YieldDesign,
    _check_mechanisms,
    _check_surfaces,
)
from slope.results import (
    Comparison,
    Diagnostic,
    NewmarkResult,
    Provenance,
    Reliability,
    ReliabilityComparison,
    Stability,
    StagedResults,
    YieldDesignResult,
    _diagnostics,
    _entity,
)
from slope._stages import Stage

__all__ = ["Model"]


def _flag(where: str, cancel: CancelToken | None) -> Any:
    if cancel is not None and (not isinstance(cancel, CancelToken)):
        raise ModelError(f"{where}: cancel must be a slope.CancelToken, got {cancel!r}")
    return None if cancel is None else cancel._flag


GAMMA_W = 9810.0
_PLURAL = {
    "point": "points",
    "soil": "soils",
    "region": "regions",
    "water_line": "water_lines",
    "reinforcement": "reinforcements",
    "situation": "situations",
    "stage": "stages",
    "pore_grid": "pore_grids",
}


class _Lineage:
    __slots__ = ("key",)

    def __init__(self) -> None:
        self.key = uuid.uuid4().hex


class Model:
    def __init__(self, title: str = "", *, gamma_w: float = GAMMA_W) -> None:
        self._setup(_slope.Model(), _Lineage())
        self.title = title
        self.gamma_w = gamma_w

    def _setup(self, raw: Any, lineage: _Lineage) -> None:
        self._raw = raw
        self._lineage = lineage

    @classmethod
    def _wrap(cls, raw: Any, lineage: _Lineage | None = None) -> Model:
        m = cls.__new__(cls)
        m._setup(raw, lineage if lineage is not None else _Lineage())
        return m

    @functools.cached_property
    def points(self) -> Points:
        return Points(self)

    @functools.cached_property
    def soils(self) -> Soils:
        return Soils(self)

    @functools.cached_property
    def regions(self) -> Regions:
        return Regions(self)

    @functools.cached_property
    def water_lines(self) -> WaterLines:
        return WaterLines(self)

    @functools.cached_property
    def pore_grids(self) -> PoreGrids:
        return PoreGrids(self)

    @functools.cached_property
    def reinforcements(self) -> Reinforcements:
        return Reinforcements(self)

    @functools.cached_property
    def situations(self) -> Situations:
        return Situations(self)

    @functools.cached_property
    def stages(self) -> Stages:
        return Stages(self)

    @property
    def title(self) -> str:
        return str(self._raw._title())

    @title.setter
    def title(self, value: str) -> None:
        if not isinstance(value, str):
            raise ModelError(f"Model: title must be a string, got {value!r}")
        self._raw.set_title(value)

    @property
    def gamma_w(self) -> float:
        return float(self._raw._gamma_w())

    @gamma_w.setter
    def gamma_w(self, value: float) -> None:
        v = g.positive("Model", "gamma_w", value)
        g.unit_check("Model", "gamma_w", v, "unit_weight", stacklevel=3)
        self._raw.set_gamma_w(v)

    @property
    def tension_crack(self) -> TensionCrack | None:
        d = self._raw._tension_crack()
        return None if d is None else TensionCrack._from_raw(d)

    @tension_crack.setter
    def tension_crack(self, value: TensionCrack | None) -> None:
        if value is not None and (not isinstance(value, TensionCrack)):
            raise ModelError(
                f"Model: tension_crack must be a slope.params.TensionCrack or None, got {value!r}"
            )
        self._call(self._raw.set_tension_crack, None if value is None else value._raw())

    @property
    def reliability(self) -> ReliabilityStudy | None:
        d = self._raw._probabilistic()
        return None if d is None else ReliabilityStudy._from_raw(self, d)

    @reliability.setter
    def reliability(self, value: ReliabilityStudy | None) -> None:
        if value is not None and (not isinstance(value, ReliabilityStudy)):
            raise ModelError(
                f"Model: reliability must be a slope.params.ReliabilityStudy or None, got {value!r}"
            )
        self._call(
            self._raw.set_probabilistic, None if value is None else value._raw(self)
        )

    @property
    def yield_design(self) -> YieldDesign | None:
        d = self._raw._yield_design()
        return None if d is None else YieldDesign._from_raw(d)

    @yield_design.setter
    def yield_design(self, value: YieldDesign | None) -> None:
        if value is not None and (not isinstance(value, YieldDesign)):
            raise ModelError(
                f"Model: yield_design must be a slope.params.YieldDesign or None, got {value!r}"
            )
        self._call(self._raw.set_yield_design, None if value is None else value._raw())

    @property
    def calculation(self) -> Calculation:
        return Calculation._from_raw(self._raw._calculation())

    @calculation.setter
    def calculation(self, value: Calculation) -> None:
        if not isinstance(value, Calculation):
            raise ModelError(
                f"Model: calculation must be a slope.params.Calculation, got {value!r}"
            )
        self._call(self._raw.set_calculation, value._raw())

    def _ref(self, obj: Any, cls: type[Entity], where: str) -> int:
        if isinstance(obj, cls):
            if obj._m._lineage is not self._lineage:
                raise ModelError(
                    f"{where}: {obj!r} belongs to another model (another lineage)"
                )
            if obj.id not in self._raw._ids(cls._sort):
                raise NotFoundError(
                    f"{where}: {cls._sort} {obj.id} is not in this model",
                    kind=cls._sort,
                    id=obj.id,
                )
            return int(obj.id)
        name = ("an " if cls.__name__[0] in "AEIOU" else "a ") + cls.__name__
        if isinstance(obj, bool):
            raise IdKindError(f"{where}: {name} is expected, got {obj!r}")
        if isinstance(obj, int):
            raise IdKindError(
                f"{where}: {name} is expected, got the int {obj}: write m.{_PLURAL[cls._sort]}[{obj}]"
            )
        if isinstance(obj, Entity):
            raise IdKindError(f"{where}: {name} is expected, got {obj!r}")
        raise IdKindError(
            f"{where}: {name} is expected, got {type(obj).__name__} {obj!r}"
        )

    def _call(self, fn: Any, *args: Any) -> Any:
        try:
            return fn(*args)
        except (ValueError, KeyError, _slope._CancelledError) as e:
            raise _from_extension(
                e, lambda raw: _diagnostics(self, raw), lambda k, i: _entity(self, k, i)
            ) from None

    def _request(
        self,
        where: str,
        method: Method | str | None,
        methods: Sequence[Method | str] | None,
        surfaces: Surfaces | None,
        slices: int | None,
        interslice: InterSliceFunction | str | None,
    ) -> tuple[tuple[Method, ...], dict[str, Any]]:
        if method is not None and methods is not None:
            raise ModelError(
                f"{where}: give method= (one result) or methods= (a comparison), not both"
            )
        if methods is None:
            ms: tuple[Method, ...] = (
                coerce(
                    Method,
                    Method.BISHOP if method is None else method,
                    f"{where} method",
                ),
            )
        else:
            if isinstance(methods, (str, Method)):
                raise ModelError(
                    f"{where}: methods is a sequence (write method={methods!r} for one method)"
                )
            ms = tuple((coerce(Method, x, f"{where} methods") for x in methods))
            if not ms:
                raise ModelError(f"{where}: methods is empty")
            if len(set(ms)) != len(ms):
                raise ModelError(f"{where}: a method is given twice")
        base = self._raw._calculation()
        sl = base.get("slices", {"count": 40, "function": "half_sine"})
        calc: dict[str, Any] = {
            "methods": [x.value for x in ms],
            "search": _check_surfaces(where, surfaces)._raw()
            if surfaces is not None
            else base["search"],
            "slices": {
                "count": g.count(where, "slices", slices, minimum=3)
                if slices is not None
                else int(sl["count"]),
                "function": coerce(
                    InterSliceFunction, interslice, f"{where} interslice"
                ).value
                if interslice is not None
                else str(sl.get("function", "half_sine")),
            },
        }
        return (ms, calc)

    @overload
    def analyze(
        self,
        situation: Situation,
        *,
        method: Method | str | None = None,
        methods: None = None,
        surfaces: Surfaces | None = None,
        slices: int | None = None,
        interslice: InterSliceFunction | str | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> Stability: ...

    @overload
    def analyze(
        self,
        situation: Situation,
        *,
        method: None = None,
        methods: Sequence[Method | str],
        surfaces: Surfaces | None = None,
        slices: int | None = None,
        interslice: InterSliceFunction | str | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> Comparison: ...

    def analyze(
        self,
        situation: Situation,
        *,
        method: Method | str | None = None,
        methods: Sequence[Method | str] | None = None,
        surfaces: Surfaces | None = None,
        slices: int | None = None,
        interslice: InterSliceFunction | str | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> Stability | Comparison:
        where = "analyze"
        sid = self._ref(situation, Situation, where)
        _, calc = self._request(where, method, methods, surfaces, slices, interslice)
        raw = self._call(
            self._raw.analyze, [sid], calc, threads_for(threads), _flag(where, cancel)
        )
        diags = _diagnostics(self, raw["diagnostics"])
        p = raw["provenance"]
        prov = Provenance(
            str(p["kernel"]),
            str(p["version"]),
            tuple((str(r) for r in p["references"])),
        )
        sit = Situation(self, sid)
        nm = raw["situations"][0].get("newmark")
        newmark = (
            None
            if nm is None
            else NewmarkResult(nm, self._raw._situation(sid)["newmark"]["motion"])
        )
        results = [
            Stability(r, self, sit, diagnostics=diags, provenance=prov, newmark=newmark)
            for r in raw["situations"][0]["methods"]
        ]
        if methods is None:
            return results[0]
        return Comparison(
            results, sit, diagnostics=diags, provenance=prov, newmark=newmark
        )

    @overload
    def analyze_stages(
        self,
        *,
        method: Method | str | None = None,
        methods: None = None,
        surfaces: Surfaces | None = None,
        slices: int | None = None,
        interslice: InterSliceFunction | str | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> StagedResults[Stability]: ...

    @overload
    def analyze_stages(
        self,
        *,
        method: None = None,
        methods: Sequence[Method | str],
        surfaces: Surfaces | None = None,
        slices: int | None = None,
        interslice: InterSliceFunction | str | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> StagedResults[Comparison]: ...

    def analyze_stages(
        self,
        *,
        method: Method | str | None = None,
        methods: Sequence[Method | str] | None = None,
        surfaces: Surfaces | None = None,
        slices: int | None = None,
        interslice: InterSliceFunction | str | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> StagedResults[Stability] | StagedResults[Comparison]:
        where = "analyze_stages"
        ms, calc = self._request(where, method, methods, surfaces, slices, interslice)
        ph = self._raw._phasing()
        if ph is None:
            raise ModelError(
                f"{where}: the model has no construction stages (m.stages.start(situation), then m.stages.add(...))"
            )
        if methods is None:
            for st in ph["stages"]:
                own = st.get("calculation")
                if own is not None and ms[0].value not in own["methods"]:
                    raise ModelError(
                        f"{where}: stage {st['id']} ({st['name']!r}) has its own calculation without {ms[0].value!r} (methods {own['methods']}): ask for methods="
                    )
        raw = self._call(
            self._raw.analyze_staged, calc, threads_for(threads), _flag(where, cancel)
        )
        p = raw["provenance"]
        prov = Provenance(
            str(p["kernel"]),
            str(p["version"]),
            tuple((str(r) for r in p["references"])),
        )
        sit = Situation(self, int(ph["situation"]))
        out: list[Any] = []
        for st in raw["stages"]:
            stage = Stage(self, int(st["stage"]))
            diags = _diagnostics(self, st["diagnostics"], stage=True)
            results = [
                Stability(r, self, sit, diagnostics=diags, provenance=prov, stage=stage)
                for r in st["result"]["methods"]
            ]
            if methods is None:
                out.extend((r for r in results if r.method is ms[0]))
            else:
                out.append(
                    Comparison(
                        results, sit, diagnostics=diags, provenance=prov, stage=stage
                    )
                )
        return StagedResults(
            out, diagnostics=_diagnostics(self, raw["diagnostics"]), provenance=prov
        )

    @overload
    def analyze_reliability(
        self,
        study: ReliabilityStudy | None = None,
        *,
        method: Method | str | None = None,
        methods: None = None,
        surfaces: Surfaces | None = None,
        slices: int | None = None,
        interslice: InterSliceFunction | str | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> Reliability: ...

    @overload
    def analyze_reliability(
        self,
        study: ReliabilityStudy | None = None,
        *,
        method: None = None,
        methods: Sequence[Method | str],
        surfaces: Surfaces | None = None,
        slices: int | None = None,
        interslice: InterSliceFunction | str | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> ReliabilityComparison: ...

    def analyze_reliability(
        self,
        study: ReliabilityStudy | None = None,
        *,
        method: Method | str | None = None,
        methods: Sequence[Method | str] | None = None,
        surfaces: Surfaces | None = None,
        slices: int | None = None,
        interslice: InterSliceFunction | str | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> Reliability | ReliabilityComparison:
        where = "analyze_reliability"
        if study is None:
            settings = None
            if self._raw._probabilistic() is None:
                raise ModelError(
                    f"{where}: the model has no probabilistic study (m.reliability = slope.params.ReliabilityStudy(...)) and none is given"
                )
        elif isinstance(study, ReliabilityStudy):
            settings = study._raw(self)
        else:
            raise ModelError(
                f"{where}: study must be a slope.params.ReliabilityStudy or None, got {study!r}"
            )
        _, calc = self._request(where, method, methods, surfaces, slices, interslice)
        raw = self._call(
            self._raw.analyze_probabilistic,
            settings,
            calc,
            threads_for(threads),
            _flag(where, cancel),
        )
        st = (
            study
            if study is not None
            else ReliabilityStudy._from_raw(self, self._raw._probabilistic())
        )
        diags = _diagnostics(self, raw["diagnostics"])
        p = raw["provenance"]
        prov = Provenance(
            str(p["kernel"]),
            str(p["version"]),
            tuple((str(r) for r in p["references"])),
        )
        sit = Situation(self, int(raw["situation"]))
        approach: Approach = st.approach
        results = []
        for det, r in zip(raw["deterministic"]["methods"], raw["methods"]):
            stab = Stability(det, self, sit, diagnostics=diags, provenance=prov)
            results.append(
                Reliability(
                    r,
                    raw,
                    model=self,
                    situation=sit,
                    approach=approach,
                    variables=st.variables,
                    deterministic=stab,
                    diagnostics=diags,
                    provenance=prov,
                )
            )
        if methods is None:
            return results[0]
        return ReliabilityComparison(results, sit, diagnostics=diags, provenance=prov)

    def _yield_settings(
        self, where: str, mechanisms: Sequence[Mechanism] | None
    ) -> YieldDesign:
        if mechanisms is not None:
            return YieldDesign(mechanisms=_check_mechanisms(where, mechanisms))
        stored = self.yield_design
        if stored is None:
            raise ModelError(
                f"{where}: the model has no yield-design settings: give mechanisms=[...] (slope.params.LogSpiral(), MultiWedge(...)) or set m.yield_design"
            )
        return stored

    def analyze_yield_design(
        self,
        situation: Situation,
        *,
        mechanisms: Sequence[Mechanism] | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> YieldDesignResult:
        where = "analyze_yield_design"
        sid = self._ref(situation, Situation, where)
        settings = self._yield_settings(where, mechanisms)
        raw = self._call(
            self._raw.analyze_yield_design,
            settings._raw(),
            [sid],
            threads_for(threads),
            _flag(where, cancel),
        )
        p = raw["provenance"]
        prov = Provenance(
            str(p["kernel"]),
            str(p["version"]),
            tuple((str(r) for r in p["references"])),
        )
        return YieldDesignResult(
            raw["situations"][0],
            self,
            Situation(self, sid),
            mechanisms=settings.mechanisms,
            diagnostics=_diagnostics(self, raw["diagnostics"]),
            provenance=prov,
        )

    def validate_yield_design(
        self, *, mechanisms: Sequence[Mechanism] | None = None
    ) -> list[Diagnostic]:
        settings = self._yield_settings("validate_yield_design", mechanisms)
        return list(
            _diagnostics(
                self, self._call(self._raw.validate_yield_design, settings._raw())
            )
        )

    def validate(self) -> list[Diagnostic]:
        return list(_diagnostics(self, self._call(self._raw.validate)))

    def copy(self) -> Model:
        return Model._wrap(self._raw._copy(), self._lineage)

    def summary(self) -> str:
        lines = [
            f"slope model {self.title!r}: {len(self.points)} points, {len(self.soils)} soils, {len(self.regions)} regions, {len(self.water_lines)} water lines, {len(self.reinforcements)} reinforcements, {len(self.situations)} situations (SI: m, Pa, N/m³, rad)"
        ]
        for s in self.soils:
            lines.append(
                f"  soil {s.id:3d} {s.name!r}: gamma={s.gamma:g}, {s.strength}"
            )
        for pg in self.pore_grids:
            lines.append(
                f"  pore grid {pg.id:3d} {pg.name!r}: {pg.quantity.value}, {len(pg.points)} points"
            )
        crack = self.tension_crack
        if crack is not None:
            depth = "Rankine depth" if crack.depth is None else f"depth={crack.depth:g}"
            lines.append(f"  tension crack: {depth}, fill={crack.fill:g}")
        for st in self.situations:
            dd = st.water.drawdown
            drawdown = (
                ""
                if dd is None
                else f", rapid drawdown ({dd.procedure.value}, {len(dd.soils)} undrained soil(s))"
            )
            grid = (
                "" if st.water.grid is None else f", pore grid {st.water.grid.name!r}"
            )
            code = st.seismic_code
            seis = (
                f"kh={st.kh:g}, kv={st.kv:g}"
                if code is None
                else "EN 1998-5 kh={:g}, kv={:g}".format(*code.coefficients())
            )
            nm = st.newmark
            newmark = (
                ""
                if nm is None
                else f", Newmark ({Method(nm.method).value}, {type(nm.motion).__name__})"
            )
            lines.append(
                f"  situation {st.id:3d} {st.name!r} ({st.kind.value}, {st.factors.name}): {len(st.loads)} load(s), {seis}{drawdown}{grid}{newmark}"
            )
        if self.stages.situation is not None:
            lines.append(
                f"  construction stages from {self.stages.situation.name!r}: "
                + (", ".join((f"{s.id} {s.name!r}" for s in self.stages)) or "none")
            )
        study = self.reliability
        if study is not None:
            lines.append(
                f"  probabilistic study of {study.situation.name!r}: {len(study.variables)} random variable(s), {type(study.approach).__name__}"
            )
        errors = [d for d in self.validate() if d.level is Level.ERROR]
        lines.append(
            "  validate(): "
            + ("no error" if not errors else "; ".join((str(d) for d in errors)))
        )
        return "\n".join(lines)

    def __repr__(self) -> str:
        return f"<slope.Model {self.title!r}: {len(self.points)} points, {len(self.soils)} soils, {len(self.regions)} regions, {len(self.situations)} situations>"


g.checked_class(Model)
