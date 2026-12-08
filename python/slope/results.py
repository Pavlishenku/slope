from __future__ import annotations
import importlib
import math
from collections.abc import Iterator, Mapping, Sequence
from typing import TYPE_CHECKING, Any, Generic, NamedTuple, TypeVar
import numpy as np
import numpy.typing as npt
from slope._entities import (
    REINFORCEMENT_CLASS,
    Entity,
    Point,
    PoreGrid,
    Region,
    Reinforcement,
    Soil,
    WaterLine,
)
from slope._enums import (
    DrawdownProcedure,
    Governing,
    Level,
    MechanismKind,
    Method,
    PileLimit,
    SurfaceKind,
    coerce,
)
from slope._situations import Situation
from slope._stages import Stage
from slope.errors import ModelError, NotFoundError
from slope.params import (
    Approach,
    Circle,
    Cylinder,
    Ellipsoid,
    Mechanism,
    Polyline,
    RandomVariable,
    _surface3d,
)

if TYPE_CHECKING:
    from slope._model import Model
    from slope._project import Section
__all__ = [
    "Stability",
    "Comparison",
    "Surface",
    "Slices",
    "Trials",
    "FsMap",
    "ReinforcementForce",
    "PileForce",
    "Diagnostic",
    "Provenance",
    "NewmarkResult",
    "SlidingHistory",
    "StagedResults",
    "Reliability",
    "ReliabilityComparison",
    "Histogram",
    "ProjectResults",
    "SectionResults",
    "GoverningSection",
    "Stability3d",
    "Comparison3d",
    "Surface3d",
    "ColumnTable",
    "Trials3d",
    "CrackResult",
    "DrawdownStages",
    "YieldDesignResult",
    "MechanismResult",
    "CriticalMechanism",
    "SpiralGeometry",
    "SpiralPiece",
    "WedgeGeometry",
    "WorkRates",
]
Array = npt.NDArray[np.float64]


def _pd() -> Any:
    try:
        return importlib.import_module("pandas")
    except ImportError:
        raise ImportError("to_frame needs pandas (pip install pandas)") from None


def _array(values: Sequence[Any]) -> Array:
    a = np.array(
        [math.nan if v is None else float(v) for v in values], dtype=np.float64
    )
    a.flags.writeable = False
    return a


def _thousands(n: int) -> str:
    return f"{n:,}".replace(",", "\u202f")


class Diagnostic(NamedTuple):
    level: Level
    code: str
    message: str
    entities: tuple[Entity, ...]
    situation: Situation | None
    stage: Stage | None = None
    section: Section | None = None

    def __str__(self) -> str:
        where = (
            f" [{', '.join((repr(e) for e in self.entities))}]" if self.entities else ""
        )
        return f"{self.level.value}: {self.code}: {self.message}{where}"


class Provenance(NamedTuple):
    kernel: str
    version: str
    references: tuple[str, ...]


class PileForce(NamedTuple):
    soil_pressure: float
    moment: float
    depth: float
    resistance: float
    limit: PileLimit


class ReinforcementForce(NamedTuple):
    reinforcement: Reinforcement
    at: tuple[float, float]
    force: float
    governing: Governing
    pile: PileForce | None = None


def _pile_force(d: dict[str, Any] | None) -> PileForce | None:
    if d is None:
        return None
    return PileForce(
        float(d["soil_pressure"]),
        float(d["moment"]),
        float(d["depth"]),
        float(d["resistance"]),
        PileLimit(d["limit"]),
    )


_ENTITY: dict[str, type[Entity]] = {
    "point": Point,
    "soil": Soil,
    "region": Region,
    "water_line": WaterLine,
    "reinforcement": Reinforcement,
    "situation": Situation,
    "pore_grid": PoreGrid,
}


def _entity(model: Model, kind: str, i: int) -> Entity:
    if kind == "reinforcement" and i in model._raw._ids("reinforcement"):
        return REINFORCEMENT_CLASS.get(
            str(model._raw._reinforcement(i)["kind"]), Reinforcement
        )(model, i)
    return _ENTITY[kind](model, i)


def _diagnostics(
    model: Model, raw: Sequence[dict[str, Any]], *, stage: bool = False
) -> tuple[Diagnostic, ...]:
    out = []
    for d in raw:
        s = d.get("situation")
        ents = tuple((_entity(model, str(k), int(i)) for k, i in d["entities"]))
        if stage:
            out.append(
                Diagnostic(
                    Level(d["level"]),
                    str(d["code"]),
                    str(d["message"]),
                    ents,
                    None,
                    None if s is None else Stage(model, int(s)),
                )
            )
        else:
            out.append(
                Diagnostic(
                    Level(d["level"]),
                    str(d["code"]),
                    str(d["message"]),
                    ents,
                    None if s is None else Situation(model, int(s)),
                )
            )
    return tuple(out)


def _geometry(d: dict[str, Any]) -> Circle | Polyline:
    if d["kind"] == "circle":
        return Circle(float(d["xc"]), float(d["zc"]), float(d["r"]))
    return Polyline([(float(x), float(z)) for x, z in d["points"]])


class Slices:
    _COLUMNS = (
        "x_left",
        "x_right",
        "z_top_left",
        "z_top_right",
        "z_base_left",
        "z_base_right",
        "alpha",
        "base_length",
        "weight",
        "load",
        "u",
        "c",
        "phi",
        "normal",
        "shear",
        "interslice_e",
        "interslice_x",
    )
    x_left: Array
    x_right: Array
    z_top_left: Array
    z_top_right: Array
    z_base_left: Array
    z_base_right: Array
    alpha: Array
    base_length: Array
    weight: Array
    load: Array
    u: Array
    c: Array
    phi: Array
    normal: Array
    shear: Array
    interslice_e: Array
    interslice_x: Array

    def __init__(self, raw: Sequence[dict[str, Any]], model: Model) -> None:
        for col in self._COLUMNS:
            setattr(self, col, _array([s[col] for s in raw]))
        self.soil: tuple[Soil, ...] = tuple((Soil(model, int(s["soil"])) for s in raw))

    @property
    def x_mid(self) -> Array:
        return 0.5 * (self.x_left + self.x_right)

    @property
    def width(self) -> Array:
        return self.x_right - self.x_left

    def __len__(self) -> int:
        return len(self.x_left)

    def to_frame(self) -> Any:
        pd = _pd()
        data: dict[str, Any] = {col: getattr(self, col) for col in self._COLUMNS}
        data["soil"] = [s.name for s in self.soil]
        return pd.DataFrame(data)

    def __repr__(self) -> str:
        return f"<slope.results.Slices: {len(self)} slices>"


class Trials:
    def __init__(self, raw: Sequence[dict[str, Any]]) -> None:
        self._raw = raw
        self.fs: Array = _array([t["fs"] for t in raw])
        circ = [t["surface"] if t["surface"]["kind"] == "circle" else None for t in raw]
        self.xc: Array = _array([None if c is None else c["xc"] for c in circ])
        self.zc: Array = _array([None if c is None else c["zc"] for c in circ])
        self.r: Array = _array([None if c is None else c["r"] for c in circ])
        self.kind: tuple[SurfaceKind, ...] = tuple(
            (SurfaceKind(t["surface"]["kind"]) for t in raw)
        )

    def geometry(self, row: int) -> Circle | Polyline:
        return _geometry(self._raw[row]["surface"])

    @property
    def n_solved(self) -> int:
        return int(np.count_nonzero(~np.isnan(self.fs)))

    def __len__(self) -> int:
        return len(self._raw)

    def to_frame(self) -> Any:
        pd = _pd()
        return pd.DataFrame(
            {
                "kind": [k.value for k in self.kind],
                "xc": self.xc,
                "zc": self.zc,
                "r": self.r,
                "fs": self.fs,
            }
        )

    def __repr__(self) -> str:
        return f"<slope.results.Trials: {_thousands(len(self))} surfaces, {_thousands(self.n_solved)} solved>"


class FsMap:
    def __init__(self, raw: dict[str, Any]) -> None:
        self.xs: Array = _array(raw["xs"])
        self.zs: Array = _array(raw["zs"])
        fs = _array(raw["fs"]).reshape(len(self.zs), len(self.xs))
        fs.flags.writeable = False
        self.fs: Array = fs

    def __repr__(self) -> str:
        return f"<slope.results.FsMap: {len(self.zs)} x {len(self.xs)} centres>"


class CrackResult(NamedTuple):
    x: float
    z_bottom: float
    z_top: float
    depth: float
    water_level: float
    thrust: float


class DrawdownStages(NamedTuple):
    procedure: DrawdownProcedure
    f1: float
    f2: float
    f3: float | None
    n_undrained: int
    n_drained: int


class Surface:
    def __init__(self, raw: dict[str, Any], model: Model) -> None:
        self.geometry: Circle | Polyline = _geometry(raw["surface"])
        self.kind: SurfaceKind = SurfaceKind(raw["surface"]["kind"])
        self.entry: tuple[float, float] = (
            float(raw["entry"][0]),
            float(raw["entry"][1]),
        )
        self.exit: tuple[float, float] = (float(raw["exit"][0]), float(raw["exit"][1]))
        self.fs: float = float(raw["fs"])
        self.fs_raw: float = float(raw["fs_raw"])
        self.iterations: int = int(raw["iterations"])
        lam = raw.get("lambda")
        pert = raw.get("perturbation")
        if lam is None and pert is not None:
            lam = pert["lambda"]
        self.lambda_: float | None = None if lam is None else float(lam)
        self.mu: float | None = None if pert is None else float(pert["mu"])
        c = raw.get("tension_crack")
        self.tension_crack: CrackResult | None = (
            None
            if c is None
            else CrackResult(
                float(c["x"]),
                float(c["z_bottom"]),
                float(c["z_top"]),
                float(c["depth"]),
                float(c["water_level"]),
                float(c["thrust"]),
            )
        )
        dd = raw.get("drawdown")
        self.drawdown: DrawdownStages | None = (
            None
            if dd is None
            else DrawdownStages(
                DrawdownProcedure(dd["procedure"]),
                float(dd["f1"]),
                float(dd["f2"]),
                None if dd.get("f3") is None else float(dd["f3"]),
                int(dd["n_undrained"]),
                int(dd["n_drained"]),
            )
        )
        self.weight: float = float(raw["weight"])
        self.area: float = float(raw["area"])
        self.slices = Slices(raw["slices"], model)
        self.reinforcements: tuple[ReinforcementForce, ...] = tuple(
            (
                ReinforcementForce(
                    _entity(model, "reinforcement", int(f["reinforcement"])),
                    (float(f["at"][0]), float(f["at"][1])),
                    float(f["force"]),
                    Governing(f["governing"]),
                    _pile_force(f.get("pile")),
                )
                for f in raw["reinforcements"]
            )
        )

    def __repr__(self) -> str:
        g = self.geometry
        shape = (
            f"circle xc={g.xc:.3f} zc={g.zc:.3f} r={g.r:.3f}"
            if isinstance(g, Circle)
            else f"polyline of {len(g.points)} vertices"
        )
        return f"<slope.results.Surface: {shape}, FS={self.fs:.4f}, {len(self.slices)} slices>"


class Stability:
    def __init__(
        self,
        raw: dict[str, Any],
        model: Model,
        situation: Situation,
        *,
        diagnostics: tuple[Diagnostic, ...],
        provenance: Provenance,
        stage: Stage | None = None,
        newmark: NewmarkResult | None = None,
    ) -> None:
        self.method: Method = Method(raw["method"])
        self.situation = situation
        fs = raw["fs"]
        self.fs: float | None = None if fs is None else float(fs)
        self.required: float = float(raw["required"])
        self.critical: Surface | None = (
            None if raw["critical"] is None else Surface(raw["critical"], model)
        )
        self.trials = Trials(raw["trials"])
        self.fs_map: FsMap | None = (
            None if raw["fs_map"] is None else FsMap(raw["fs_map"])
        )
        self.n_valid: int = int(raw["n_valid"])
        self.n_failed: int = int(raw["n_failed"])
        self.diagnostics = diagnostics
        self.provenance = provenance
        self.stage = stage
        self.newmark = newmark

    @property
    def ratio(self) -> float | None:
        return None if self.fs is None else self.fs / self.required

    @property
    def verified(self) -> bool:
        return self.fs is not None and self.fs >= self.required

    def __repr__(self) -> str:
        fs = "none" if self.fs is None else f"{self.fs:.3f}"
        n_warn = sum((1 for d in self.diagnostics if d.level is Level.WARNING))
        warn = f", {n_warn} warning{('s' if n_warn > 1 else '')}" if n_warn else ""
        return f"<slope.results.Stability: {self.method.label}, FS={fs} (required {self.required:g}), {_thousands(len(self.trials))} surfaces{warn}>"


class Comparison(Mapping[Method, Stability]):
    def __init__(
        self,
        results: Sequence[Stability],
        situation: Situation,
        *,
        diagnostics: tuple[Diagnostic, ...],
        provenance: Provenance,
        stage: Stage | None = None,
        newmark: NewmarkResult | None = None,
    ) -> None:
        self._by: dict[Method, Stability] = {r.method: r for r in results}
        self.situation = situation
        self.diagnostics = diagnostics
        self.provenance = provenance
        self.stage = stage
        self.newmark = newmark

    def __getitem__(self, key: Method | str) -> Stability:
        m = coerce(Method, key, "Comparison[...]")
        try:
            return self._by[m]
        except KeyError:
            raise NotFoundError(
                f"method {m.value!r} was not computed ({', '.join((x.value for x in self._by))})",
                kind="method",
                id=m.value,
            ) from None

    def __iter__(self) -> Iterator[Method]:
        return iter(self._by)

    def __len__(self) -> int:
        return len(self._by)

    @property
    def methods(self) -> tuple[Method, ...]:
        return tuple(self._by)

    @property
    def governing(self) -> Stability:
        solved = [r for r in self._by.values() if r.fs is not None]
        if not solved:
            raise ModelError("no method found a factor of safety (see .diagnostics)")
        return min(solved, key=lambda r: r.fs)

    def to_frame(self) -> Any:
        pd = _pd()
        rows = [
            (m.value, r.fs, r.required, r.ratio, r.verified, r.n_valid, r.n_failed)
            for m, r in self._by.items()
        ]
        return pd.DataFrame(
            rows,
            columns=[
                "method",
                "fs",
                "required",
                "ratio",
                "verified",
                "n_valid",
                "n_failed",
            ],
        ).set_index("method")

    def __repr__(self) -> str:
        what = self.situation.name if self.stage is None else f"stage {self.stage.name}"
        lines = [f"<slope.results.Comparison: {what!r}"]
        for r in self._by.values():
            fs = "none" if r.fs is None else f"{r.fs:.3f}"
            lines.append(f"  {r.method.label:<18} FS={fs} (required {r.required:g})")
        return "\n".join(lines) + ">"


R = TypeVar("R", Stability, Comparison)


class SlidingHistory:
    def __init__(self, raw: dict[str, Any], acc: Sequence[float]) -> None:
        self.dt: float = float(raw["dt"])
        self.a_yield: float = float(raw["a_yield"])
        self.displacement: float = float(raw["displacement"])
        self.max_velocity: float = float(raw["max_velocity"])
        self.episodes: int = int(raw["episodes"])
        fs = raw.get("first_slide")
        self.first_slide: float | None = None if fs is None else float(fs)
        self.sliding_time: float = float(raw["sliding_time"])
        self.arias: float = float(raw["arias"])
        self.displacements: Array = _array(raw["displacements"])
        self.times: Array = _array(
            _sliding_times(self.dt, acc, self.a_yield, self.displacements)
        )

    def __repr__(self) -> str:
        return f"<slope.results.SlidingHistory: {self.displacement:.4g} m in {self.episodes} episode(s), {len(self.displacements)} samples>"


def _sliding_times(
    dt: float, acc: Sequence[float], a_yield: float, displacements: Array
) -> list[float]:
    n = len(acc)
    if n == 0 or len(displacements) != n + 1:
        raise ModelError(
            f"sliding history of {len(displacements)} values for {n} samples"
        )
    from slope import _slope

    if acc[-1] != 0.0:
        ext = _slope.sliding_block(dt, [float(a) for a in acc] + [0.0], a_yield)
        t_end, d_end = (n * dt, float(ext["displacements"][n]))
    else:
        t_end, d_end = ((n - 1) * dt, float(displacements[n - 1]))
    rest = math.sqrt(2.0 * max(float(displacements[n]) - d_end, 0.0) / a_yield)
    return [k * dt for k in range(n)] + [t_end + rest]


class NewmarkResult:
    def __init__(self, raw: dict[str, Any], motion: dict[str, Any]) -> None:
        self.method: Method = Method(raw["method"])
        self.fs_static: float | None = _opt(raw.get("fs_static"))
        self.ky: float | None = _opt(raw.get("ky"))
        surf = raw.get("surface")
        self.surface: Circle | Polyline | None = (
            None if surf is None else _geometry(surf)
        )
        self.displacement: float | None = _opt(raw.get("displacement"))
        self.a_max: float | None = _opt(raw.get("a_max"))
        h = raw.get("history")
        self.history: SlidingHistory | None = (
            None if h is None else SlidingHistory(h, motion["acc"])
        )

    def __repr__(self) -> str:
        ky = "none" if self.ky is None else f"{self.ky:.4f}"
        d = "none" if self.displacement is None else f"{self.displacement:.4g} m"
        return f"<slope.results.NewmarkResult: {self.method.label}, k_y={ky}, displacement {d}>"


class StagedResults(Mapping[Stage, R], Generic[R]):
    def __init__(
        self,
        results: Sequence[R],
        *,
        diagnostics: tuple[Diagnostic, ...],
        provenance: Provenance,
    ) -> None:
        self._by: dict[Stage, R] = {r.stage: r for r in results if r.stage is not None}
        self.stages: tuple[Stage, ...] = tuple(self._by)
        self.diagnostics = diagnostics
        self.provenance = provenance

    def __getitem__(self, key: Stage | str) -> R:
        if isinstance(key, str):
            for st in self._by:
                if st.name == key:
                    return self._by[st]
            raise NotFoundError(
                f"no stage named {key!r} in these results", kind="stage", id=key
            )
        if isinstance(key, Stage):
            try:
                return self._by[key]
            except KeyError:
                raise NotFoundError(
                    f"{key!r} is not in these results", kind="stage", id=key.id
                ) from None
        raise TypeError(
            f"staged results take a Stage or its name, got {key!r}"
            + (f": write staged[m.stages[{key}]]" if isinstance(key, int) else "")
        )

    def __iter__(self) -> Iterator[Stage]:
        return iter(self._by)

    def __len__(self) -> int:
        return len(self._by)

    def to_frame(self) -> Any:
        pd = _pd()
        rows = []
        for st, r in self._by.items():
            results = [r] if isinstance(r, Stability) else list(r.values())
            for x in results:
                rows.append(
                    (
                        st.id,
                        st.name,
                        x.method.value,
                        x.fs,
                        x.required,
                        x.ratio,
                        x.verified,
                    )
                )
        return pd.DataFrame(
            rows,
            columns=["stage", "name", "method", "fs", "required", "ratio", "verified"],
        )

    def __repr__(self) -> str:
        lines = [f"<slope.results.StagedResults: {len(self)} stage(s)"]
        for st, r in self._by.items():
            results = [r] if isinstance(r, Stability) else list(r.values())
            fs = ", ".join(
                (
                    f"{x.method.label} {('none' if x.fs is None else format(x.fs, '.3f'))}"
                    for x in results
                )
            )
            lines.append(f"  {st.id:3d} {st.name:<24} {fs}")
        return "\n".join(lines) + ">"


class Histogram:
    def __init__(self, raw: dict[str, Any]) -> None:
        counts = np.array([int(c) for c in raw["counts"]], dtype=np.int64)
        counts.flags.writeable = False
        self.counts: npt.NDArray[np.int64] = counts
        edges = np.linspace(float(raw["lower"]), float(raw["upper"]), len(counts) + 1)
        edges[0], edges[-1] = (float(raw["lower"]), float(raw["upper"]))
        edges.flags.writeable = False
        self.edges: Array = edges

    def __repr__(self) -> str:
        return f"<slope.results.Histogram: {len(self.counts)} bins over [{self.edges[0]:.4g}, {self.edges[-1]:.4g}], {int(self.counts.sum())} samples>"


def _opt(v: Any) -> float | None:
    return None if v is None else float(v)


class Reliability:
    def __init__(
        self,
        raw: dict[str, Any],
        report: dict[str, Any],
        *,
        model: Model,
        situation: Situation,
        approach: Approach,
        variables: Sequence[RandomVariable],
        deterministic: Stability,
        diagnostics: tuple[Diagnostic, ...],
        provenance: Provenance,
    ) -> None:
        self.method: Method = Method(raw["method"])
        self.approach: Approach = approach
        self.situation = situation
        self.deterministic = deterministic
        surf = raw.get("surface")
        self.surface: Circle | Polyline | None = (
            None if surf is None else _geometry(surf)
        )
        self.mean: float | None = _opt(raw["mean"])
        self.std_dev: float | None = _opt(raw["std_dev"])
        self.beta: float | None = _opt(raw["beta_normal"])
        self.beta_ln: float | None = _opt(raw["beta_lognormal"])
        self.pf_normal: float | None = _opt(raw["pf_normal"])
        self.pf_lognormal: float | None = _opt(raw["pf_lognormal"])
        self.pf: float | None = _opt(raw["pf"])
        iv = raw.get("pf_interval")
        self.pf_interval: tuple[float, float] | None = (
            None if iv is None else (float(iv[0]), float(iv[1]))
        )
        self.n_evaluations: int = int(raw["n_evaluations"])
        self.n_valid: int = int(raw["n_valid"])
        self.n_failed: int = int(raw["n_failed"])
        self.n_below_one: int = int(raw["n_below_one"])
        self.n_rejected_bounds: int = int(report["n_rejected_bounds"])
        self.n_rejected_domain: int = int(report["n_rejected_domain"])
        h = raw.get("histogram")
        self.histogram: Histogram | None = None if h is None else Histogram(h)
        self.values: Array = _array(raw["values"])
        shares = [float(x) for x in raw.get("variance_shares", [])]
        self.variance_shares: Mapping[RandomVariable, float] = (
            dict(zip(variables, shares)) if shares else {}
        )
        self.diagnostics = diagnostics
        self.provenance = provenance

    def __repr__(self) -> str:

        def f(v: float | None, fmt: str = ".3f") -> str:
            return "none" if v is None else format(v, fmt)

        pf = f"P_f={f(self.pf, '.4g')}, " if self.pf is not None else ""
        return f"<slope.results.Reliability: {self.method.label}, {type(self.approach).__name__}, mean F={f(self.mean)}, sigma={f(self.std_dev)}, beta={f(self.beta)}, beta_ln={f(self.beta_ln)}, {pf}{self.n_valid}/{self.n_evaluations} evaluations>"


class ReliabilityComparison(Mapping[Method, Reliability]):
    def __init__(
        self,
        results: Sequence[Reliability],
        situation: Situation,
        *,
        diagnostics: tuple[Diagnostic, ...],
        provenance: Provenance,
    ) -> None:
        self._by: dict[Method, Reliability] = {r.method: r for r in results}
        self.situation = situation
        self.diagnostics = diagnostics
        self.provenance = provenance

    def __getitem__(self, key: Method | str) -> Reliability:
        m = coerce(Method, key, "ReliabilityComparison[...]")
        try:
            return self._by[m]
        except KeyError:
            raise NotFoundError(
                f"method {m.value!r} was not computed ({', '.join((x.value for x in self._by))})",
                kind="method",
                id=m.value,
            ) from None

    def __iter__(self) -> Iterator[Method]:
        return iter(self._by)

    def __len__(self) -> int:
        return len(self._by)

    @property
    def methods(self) -> tuple[Method, ...]:
        return tuple(self._by)

    def to_frame(self) -> Any:
        pd = _pd()
        rows = [
            (
                m.value,
                r.mean,
                r.std_dev,
                r.beta,
                r.beta_ln,
                r.pf,
                r.pf_normal,
                r.pf_lognormal,
                r.n_valid,
                r.n_failed,
            )
            for m, r in self._by.items()
        ]
        return pd.DataFrame(
            rows,
            columns=[
                "method",
                "mean",
                "std_dev",
                "beta",
                "beta_ln",
                "pf",
                "pf_normal",
                "pf_lognormal",
                "n_valid",
                "n_failed",
            ],
        ).set_index("method")

    def __repr__(self) -> str:
        return (
            "<slope.results.ReliabilityComparison:\n"
            + "\n".join((f"  {r!r}" for r in self._by.values()))
            + ">"
        )


class GoverningSection(NamedTuple):
    situation: Situation
    method: Method
    fs: float | None
    required: float
    section: Section | None
    n_sections: int
    n_without: int

    @property
    def ratio(self) -> float | None:
        return None if self.fs is None else self.fs / self.required

    @property
    def verified(self) -> bool:
        return self.fs is not None and self.fs >= self.required


class SectionResults(Mapping[Situation, R], Generic[R]):
    def __init__(
        self,
        section: Section,
        results: Sequence[tuple[Situation, R]],
        *,
        diagnostics: tuple[Diagnostic, ...],
        provenance: Provenance,
    ) -> None:
        self.section = section
        self._by: dict[Situation, R] = dict(results)
        self.situations: tuple[Situation, ...] = tuple(self._by)
        self.diagnostics = diagnostics
        self.provenance = provenance

    def __getitem__(self, key: Situation | str) -> R:
        if isinstance(key, str):
            for st in self._by:
                if st.name == key:
                    return self._by[st]
            raise NotFoundError(
                f"no situation named {key!r} in the results of {self.section!r}",
                kind="situation",
                id=key,
            )
        if isinstance(key, Situation):
            try:
                return self._by[key]
            except KeyError:
                raise NotFoundError(
                    f"{key!r} is not in the results of {self.section!r} (a situation of the section's model is expected)",
                    kind="situation",
                    id=key.id,
                ) from None
        raise TypeError(
            f"section results take a Situation or its name, got {key!r}"
            + (
                f": write results[section][section.model.situations[{key}]]"
                if isinstance(key, int)
                else ""
            )
        )

    def __iter__(self) -> Iterator[Situation]:
        return iter(self._by)

    def __len__(self) -> int:
        return len(self._by)

    def __repr__(self) -> str:
        lines = [f"<slope.results.SectionResults: {self.section.name!r}"]
        for st, r in self._by.items():
            results = [r] if isinstance(r, Stability) else list(r.values())
            fs = ", ".join(
                (
                    f"{x.method.label} {('none' if x.fs is None else format(x.fs, '.3f'))}"
                    for x in results
                )
            )
            lines.append(f"  {st.name:<24} {fs}")
        return "\n".join(lines) + ">"


class ProjectResults(Mapping["Section", SectionResults[R]], Generic[R]):
    def __init__(
        self,
        results: Sequence[SectionResults[R]],
        *,
        governing: tuple[GoverningSection, ...],
        diagnostics: tuple[Diagnostic, ...],
        provenance: Provenance,
    ) -> None:
        self._by: dict[Section, SectionResults[R]] = {r.section: r for r in results}
        self.sections: tuple[Section, ...] = tuple(self._by)
        self.governing = governing
        self.diagnostics = diagnostics
        self.provenance = provenance

    def __getitem__(self, key: Section | str) -> SectionResults[R]:
        from slope._project import Section

        if isinstance(key, str):
            for sec in self._by:
                if sec.name == key:
                    return self._by[sec]
            raise NotFoundError(
                f"no section named {key!r} in these results", kind="section", id=key
            )
        if isinstance(key, Section):
            try:
                return self._by[key]
            except KeyError:
                raise NotFoundError(
                    f"{key!r} is not in these results", kind="section", id=key.id
                ) from None
        raise TypeError(
            f"project results take a Section or its name, got {key!r}"
            + (
                f": write results[project.sections[{key}]]"
                if isinstance(key, int)
                else ""
            )
        )

    def __iter__(self) -> Iterator[Section]:
        return iter(self._by)

    def __len__(self) -> int:
        return len(self._by)

    def to_frame(self) -> Any:
        pd = _pd()
        rows = []
        for sec, sr in self._by.items():
            for st, r in sr.items():
                results = [r] if isinstance(r, Stability) else list(r.values())
                for x in results:
                    gov = any(
                        (
                            g.section == sec
                            and g.method is x.method
                            and (g.situation.id == st.id)
                            for g in self.governing
                        )
                    )
                    rows.append(
                        (
                            sec.id,
                            sec.name,
                            sec.station,
                            st.name,
                            x.method.value,
                            x.fs,
                            x.required,
                            x.ratio,
                            x.verified,
                            gov,
                        )
                    )
        return pd.DataFrame(
            rows,
            columns=[
                "section",
                "name",
                "station",
                "situation",
                "method",
                "fs",
                "required",
                "ratio",
                "verified",
                "governing",
            ],
        )

    def __repr__(self) -> str:
        lines = [f"<slope.results.ProjectResults: {len(self)} section(s)"]
        for g in self.governing:
            fs = "none" if g.fs is None else f"{g.fs:.3f}"
            where = (
                "no section"
                if g.section is None
                else f"section {g.section.id} {g.section.name!r}"
            )
            lines.append(
                f"  {g.situation.name:<20} {g.method.label:<18} FS={fs} ({where}, {g.n_sections} sections)"
            )
        return "\n".join(lines) + ">"


def _surface3d_geometry(d: dict[str, Any]) -> Ellipsoid | Cylinder:
    return _surface3d(d)


class ColumnTable:
    _COLUMNS = (
        "x",
        "y",
        "dx",
        "dy",
        "z_top",
        "z_base",
        "weight",
        "base_area",
        "alpha_x",
        "alpha_y",
        "u",
        "c",
        "phi",
        "normal",
        "shear",
    )
    x: Array
    y: Array
    dx: Array
    dy: Array
    z_top: Array
    z_base: Array
    weight: Array
    base_area: Array
    alpha_x: Array
    alpha_y: Array
    u: Array
    c: Array
    phi: Array
    normal: Array
    shear: Array

    def __init__(self, raw: Sequence[dict[str, Any]], model: Model) -> None:
        for col in self._COLUMNS:
            setattr(self, col, _array([c[col] for c in raw]))
        self.soil: tuple[Soil, ...] = tuple((Soil(model, int(c["soil"])) for c in raw))

    @property
    def volume(self) -> Array:
        return self.dx * self.dy * (self.z_top - self.z_base)

    def __len__(self) -> int:
        return len(self.x)

    def to_frame(self) -> Any:
        pd = _pd()
        data: dict[str, Any] = {col: getattr(self, col) for col in self._COLUMNS}
        data["soil"] = [s.name for s in self.soil]
        return pd.DataFrame(data)

    def __repr__(self) -> str:
        return f"<slope.results.ColumnTable: {len(self)} columns>"


class Trials3d:
    def __init__(self, raw: Sequence[dict[str, Any]]) -> None:
        self._raw = raw
        self.fs: Array = _array([t["fs"] for t in raw])
        self.xc: Array = _array([t["surface"]["xc"] for t in raw])
        self.zc: Array = _array([t["surface"]["zc"] for t in raw])

    def geometry(self, row: int) -> Ellipsoid | Cylinder:
        return _surface3d_geometry(self._raw[row]["surface"])

    @property
    def n_solved(self) -> int:
        return int(np.count_nonzero(~np.isnan(self.fs)))

    def __len__(self) -> int:
        return len(self._raw)

    def __repr__(self) -> str:
        return f"<slope.results.Trials3d: {_thousands(len(self))} surfaces, {_thousands(self.n_solved)} solved>"


class Surface3d:
    def __init__(self, raw: dict[str, Any], model: Model) -> None:
        self.geometry: Ellipsoid | Cylinder = _surface3d_geometry(raw["surface"])
        self.fs: float = float(raw["fs"])
        self.fs_raw: float = float(raw["fs_raw"])
        self.iterations: int = int(raw["iterations"])
        self.direction: int = 1 if float(raw["direction"]) > 0 else -1
        self.seismic: tuple[float, float] = (
            float(raw["seismic"][0]),
            float(raw["seismic"][1]),
        )
        self.x_range: tuple[float, float] = (
            float(raw["x_range"][0]),
            float(raw["x_range"][1]),
        )
        self.y_range: tuple[float, float] = (
            float(raw["y_range"][0]),
            float(raw["y_range"][1]),
        )
        self.weight: float = float(raw["weight"])
        self.volume: float = float(raw["volume"])
        self.end_moment: float = float(raw["end_moment"])
        self.n_low_m: int = int(raw["n_low_m"])
        self.columns = ColumnTable(raw["columns"], model)

    def __repr__(self) -> str:
        return f"<slope.results.Surface3d: {type(self.geometry).__name__}, FS={self.fs:.4f}, {len(self.columns)} columns>"


class Stability3d:
    def __init__(
        self,
        raw: dict[str, Any],
        model: Model,
        situation: Situation,
        *,
        diagnostics: tuple[Diagnostic, ...],
        provenance: Provenance,
    ) -> None:
        self.method: Method = Method(raw["method"])
        self.situation = situation
        fs = raw["fs"]
        self.fs: float | None = None if fs is None else float(fs)
        self.required: float = float(raw["required"])
        self.critical: Surface3d | None = (
            None if raw["critical"] is None else Surface3d(raw["critical"], model)
        )
        self.trials = Trials3d(raw["trials"])
        self.n_valid: int = int(raw["n_valid"])
        self.n_failed: int = int(raw["n_failed"])
        self.diagnostics = diagnostics
        self.provenance = provenance

    @property
    def ratio(self) -> float | None:
        return None if self.fs is None else self.fs / self.required

    @property
    def verified(self) -> bool:
        return self.fs is not None and self.fs >= self.required

    def __repr__(self) -> str:
        fs = "none" if self.fs is None else f"{self.fs:.3f}"
        return f"<slope.results.Stability3d: {self.method.label}, FS={fs} (required {self.required:g}), {_thousands(len(self.trials))} surfaces>"


class Comparison3d(Mapping[Method, Stability3d]):
    def __init__(
        self,
        results: Sequence[Stability3d],
        situation: Situation,
        *,
        diagnostics: tuple[Diagnostic, ...],
        provenance: Provenance,
    ) -> None:
        self._by: dict[Method, Stability3d] = {r.method: r for r in results}
        self.situation = situation
        self.diagnostics = diagnostics
        self.provenance = provenance

    def __getitem__(self, key: Method | str) -> Stability3d:
        m = coerce(Method, key, "Comparison3d[...]")
        try:
            return self._by[m]
        except KeyError:
            raise NotFoundError(
                f"method {m.value!r} was not computed ({', '.join((x.value for x in self._by))})",
                kind="method",
                id=m.value,
            ) from None

    def __iter__(self) -> Iterator[Method]:
        return iter(self._by)

    def __len__(self) -> int:
        return len(self._by)

    @property
    def methods(self) -> tuple[Method, ...]:
        return tuple(self._by)

    def __repr__(self) -> str:
        lines = [f"<slope.results.Comparison3d: {self.situation.name!r}"]
        for r in self._by.values():
            fs = "none" if r.fs is None else f"{r.fs:.3f}"
            lines.append(f"  {r.method.label:<18} FS={fs} (required {r.required:g})")
        return "\n".join(lines) + ">"


class WorkRates(NamedTuple):
    weight: float
    seismic: float
    loads: float
    water: float
    external: float
    dissipation_base: float
    dissipation_interfaces: float
    dissipation: float


class SpiralPiece(NamedTuple):
    theta_start: float
    theta_end: float
    r_start: float
    r_end: float
    tan_phi: float
    soil: Soil


class SpiralGeometry(NamedTuple):
    xc: float
    zc: float
    clockwise: bool
    points: tuple[tuple[float, float], ...]
    pieces: tuple[SpiralPiece, ...]


class WedgeGeometry(NamedTuple):
    base: tuple[tuple[float, float], ...]
    interfaces: tuple[tuple[tuple[float, float], tuple[float, float]], ...]
    angles: tuple[float, ...]
    velocities: tuple[tuple[float, float], ...]
    jumps: tuple[tuple[float, float], ...]


def _pt(p: Sequence[Any]) -> tuple[float, float]:
    return (float(p[0]), float(p[1]))


def _mechanism_geometry(
    d: dict[str, Any], model: Model
) -> SpiralGeometry | WedgeGeometry:
    if d["kind"] == "log_spiral":
        return SpiralGeometry(
            float(d["xc"]),
            float(d["zc"]),
            bool(d["clockwise"]),
            tuple((_pt(p) for p in d["points"])),
            tuple(
                (
                    SpiralPiece(
                        float(q["theta_start"]),
                        float(q["theta_end"]),
                        float(q["r_start"]),
                        float(q["r_end"]),
                        float(q["tan_phi"]),
                        Soil(model, int(q["soil"])),
                    )
                    for q in d["pieces"]
                )
            ),
        )
    return WedgeGeometry(
        tuple((_pt(p) for p in d["base"])),
        tuple(((_pt(a), _pt(b)) for a, b in d["interfaces"])),
        tuple((float(a) for a in d["angles"])),
        tuple((_pt(v) for v in d["velocities"])),
        tuple((_pt(v) for v in d["jumps"])),
    )


class CriticalMechanism:
    def __init__(self, raw: dict[str, Any], model: Model) -> None:
        self.fs: float = float(raw["fs"])
        self.fs_raw: float = float(raw["fs_raw"])
        self.seismic: tuple[float, float] = (float(raw["kh"]), float(raw["kv"]))
        self.entry: tuple[float, float] = _pt(raw["entry"])
        self.exit: tuple[float, float] = _pt(raw["exit"])
        self.weight: float = float(raw["weight"])
        self.area: float = float(raw["area"])
        self.geometry: SpiralGeometry | WedgeGeometry = _mechanism_geometry(
            raw["geometry"], model
        )
        w = raw["work"]
        self.work = WorkRates(*(float(w[f]) for f in WorkRates._fields))

    def __repr__(self) -> str:
        kind = (
            "log-spiral"
            if isinstance(self.geometry, SpiralGeometry)
            else f"{len(self.geometry.base) - 1} wedge(s)"
        )
        return f"<slope.results.CriticalMechanism: {kind}, FS={self.fs:.4f}, entry ({self.entry[0]:.3f}, {self.entry[1]:.3f}), exit ({self.exit[0]:.3f}, {self.exit[1]:.3f})>"


class MechanismResult:
    def __init__(self, raw: dict[str, Any], mechanism: Mechanism, model: Model) -> None:
        self.mechanism = mechanism
        self.kind: MechanismKind = MechanismKind(raw["kind"])
        fs = raw["fs"]
        self.fs: float | None = None if fs is None else float(fs)
        self.required: float = float(raw["required"])
        self.critical: CriticalMechanism | None = (
            None
            if raw["critical"] is None
            else CriticalMechanism(raw["critical"], model)
        )
        self.n_tried: int = int(raw["n_tried"])
        self.n_valid: int = int(raw["n_valid"])
        self.n_failed: int = int(raw["n_failed"])

    @property
    def ratio(self) -> float | None:
        return None if self.fs is None else self.fs / self.required

    @property
    def verified(self) -> bool:
        return self.fs is not None and self.fs >= self.required

    def __repr__(self) -> str:
        fs = "none" if self.fs is None else f"{self.fs:.4f}"
        return f"<slope.results.MechanismResult: {self.kind.value}, FS={fs} (required {self.required:g}), {self.n_valid}/{self.n_tried} valid>"


class YieldDesignResult:
    def __init__(
        self,
        raw: dict[str, Any],
        model: Model,
        situation: Situation,
        *,
        mechanisms: Sequence[Mechanism],
        diagnostics: tuple[Diagnostic, ...],
        provenance: Provenance,
    ) -> None:
        self.situation = situation
        self.mechanisms: tuple[MechanismResult, ...] = tuple(
            (
                MechanismResult(r, m, model)
                for r, m in zip(raw["mechanisms"], mechanisms)
            )
        )
        self.required: float = float(raw["mechanisms"][0]["required"])
        self.governing: MechanismResult | None = None
        self.fs: float | None = None
        for r in self.mechanisms:
            if r.fs is not None and (self.fs is None or r.fs < self.fs):
                self.governing, self.fs = (r, r.fs)
        self.diagnostics = diagnostics
        self.provenance = provenance

    @property
    def ratio(self) -> float | None:
        return None if self.fs is None else self.fs / self.required

    @property
    def verified(self) -> bool:
        return self.fs is not None and self.fs >= self.required

    def __repr__(self) -> str:
        lines = [f"<slope.results.YieldDesignResult: {self.situation.name!r}"]
        for r in self.mechanisms:
            fs = "none" if r.fs is None else f"{r.fs:.4f}"
            lines.append(f"  {r.kind.value:<12} FS={fs} (required {r.required:g})")
        return "\n".join(lines) + ">"
