from __future__ import annotations
import functools
from collections.abc import Iterator, Sequence
from typing import Any, overload
from slope import _guard as g
from slope import _slope
from slope._containers import Soils
from slope._entities import Entity, Soil
from slope._enums import InterSliceFunction, Method
from slope._model import Model, _flag
from slope._options import CancelToken, threads_for
from slope._situations import Situation
from slope.errors import IdKindError, ModelError, NotFoundError, _from_extension
from slope.params import Strength, Surfaces, _check_strength
from slope.results import (
    Comparison,
    Diagnostic,
    GoverningSection,
    NewmarkResult,
    ProjectResults,
    Provenance,
    SectionResults,
    Stability,
    _diagnostics,
    _entity,
)
from slope._enums import Level

__all__ = ["Project", "Section", "Sections", "SharedSoils"]


class _Record:
    __slots__ = ("name", "station", "model")

    def __init__(self, name: str, station: float | None, model: Model) -> None:
        self.name = name
        self.station = station
        self.model = model


class Section:
    __slots__ = ("_p", "id")

    def __init__(self, project: Project, id: int) -> None:
        self._p = project
        self.id = id

    def _r(self) -> _Record:
        try:
            return self._p._sections[self.id]
        except KeyError:
            raise NotFoundError(
                f"section {self.id} is no longer in the project",
                kind="section",
                id=self.id,
            ) from None

    @property
    def project(self) -> Project:
        return self._p

    @property
    def name(self) -> str:
        return self._r().name

    @property
    def station(self) -> float | None:
        return self._r().station

    @property
    def model(self) -> Model:
        return self._r().model

    def __eq__(self, other: object) -> bool:
        return (
            isinstance(other, Section) and other._p is self._p and (other.id == self.id)
        )

    def __hash__(self) -> int:
        return hash((id(self._p), "section", self.id))

    def __repr__(self) -> str:
        r = self._p._sections.get(self.id)
        if r is None:
            return f"Section({self.id}, removed)"
        st = "" if r.station is None else f", station={r.station!r}"
        return f"Section({self.id}, {r.name!r}{st})"

    def __reduce__(self) -> Any:
        raise TypeError(
            "a Section is a handle on a live project: it does not pickle (keep its id, and read it back with project.sections[id])"
        )


def _soil_specs(model: Model) -> list[dict[str, Any]]:
    raw = model._raw
    return [dict(raw._soil(i)) for i in raw._ids("soil")]


class SharedSoils(Soils):
    _plural = "soils"

    def __init__(self, project: Project) -> None:
        super().__init__(project._lib)
        self._p = project

    def add(
        self,
        name: str,
        *,
        gamma: float,
        strength: Strength,
        gamma_sat: float | None = None,
        color: tuple[int, int, int] | None = None,
    ) -> Soil:
        where = "project.soils.add"
        spec = self._spec(where, name, gamma, strength, gamma_sat, color)
        for sec in self._p.sections:
            if sec.model.soils._find_name(spec["name"]) is not None:
                raise ModelError(
                    f"{where}: {sec!r} has a soil named {spec['name']!r} already"
                )
        spec["id"] = 1 + max(
            [
                0,
                *self._m._raw._ids("soil"),
                *(i for sec in self._p.sections for i in sec.model._raw._ids("soil")),
            ]
        )
        self._m._call(self._m._raw.insert_soil, spec)
        for sec in self._p.sections:
            sec.model._call(sec.model._raw.insert_soil, spec)
        return Soil(self._m, int(spec["id"]))

    def set_strength(self, soil: Soil, strength: Strength) -> None:
        where = "project.soils.set_strength"
        i = self._m._ref(soil, Soil, where)
        law = _check_strength(where, strength)._raw()
        old = dict(self._m._raw._soil(i))
        for sec in self._p.sections:
            m = sec.model
            if i in m._raw._ids("soil") and dict(m._raw._soil(i)) == old:
                m._call(m._raw.set_soil_strength, i, law)
        self._m._call(self._m._raw.set_soil_strength, i, law)

    def remove(self, entity: Soil) -> None:
        where = "project.soils.remove"
        i = self._m._ref(entity, Soil, where)
        old = dict(self._m._raw._soil(i))
        holders = [
            sec
            for sec in self._p.sections
            if i in sec.model._raw._ids("soil") and dict(sec.model._raw._soil(i)) == old
        ]
        for sec in holders:
            try:
                sec.model._raw._copy()._remove("soil", i)
            except (ValueError, KeyError) as e:
                raise ModelError(f"{where}: {sec!r}: {e}") from None
        for sec in holders:
            sec.model._call(sec.model._raw._remove, "soil", i)
        self._m._call(self._m._raw._remove, "soil", i)

    def __repr__(self) -> str:
        return f"<{len(self)} shared soils>"


class Sections:
    def __init__(self, project: Project) -> None:
        self._p = project

    @property
    def ids(self) -> list[int]:
        return list(self._p._sections)

    def __len__(self) -> int:
        return len(self._p._sections)

    def __iter__(self) -> Iterator[Section]:
        return (Section(self._p, i) for i in list(self._p._sections))

    def __contains__(self, item: object) -> bool:
        return (
            isinstance(item, Section)
            and item._p is self._p
            and (item.id in self._p._sections)
        )

    def __getitem__(self, key: int | str) -> Section:
        if isinstance(key, Section):
            return self._p._section_ref(key, "project.sections[...]")
        if isinstance(key, str):
            for i, r in self._p._sections.items():
                if r.name == key:
                    return Section(self._p, i)
            names = [r.name for r in self._p._sections.values()]
            raise NotFoundError(
                f"no section named {key!r}{g.suggest(key, names)}",
                kind="section",
                id=key,
            )
        if isinstance(key, bool) or not isinstance(key, int):
            raise TypeError(
                f"project.sections[...] takes an id (int) or a name (str), got {key!r}"
            )
        if key not in self._p._sections:
            raise NotFoundError(f"no section {key}", kind="section", id=key)
        return Section(self._p, key)

    def add(
        self, name: str, model: Model | None = None, *, station: float | None = None
    ) -> Section:
        where = "project.sections.add"
        if not isinstance(name, str) or not name.strip():
            raise ModelError(
                f"{where}: the name must be a non-empty string, got {name!r}"
            )
        if any((r.name == name for r in self._p._sections.values())):
            raise ModelError(f"{where}: a section named {name!r} exists already")
        st = None if station is None else g.number(where, "station", station)
        if model is None:
            model = Model(name)
        elif not isinstance(model, Model):
            raise IdKindError(
                f"{where}: model must be a slope.Model or None, got {type(model).__name__} {model!r}"
            )
        raw = model._raw
        missing = []
        for spec in _soil_specs(self._p._lib):
            sid, nm = (int(spec["id"]), str(spec["name"]))
            if sid in raw._ids("soil"):
                if dict(raw._soil(sid)) != spec:
                    raise ModelError(
                        f"{where}: soil {sid} ({raw._soil(sid)['name']!r}) of the model differs from the shared soil {sid} ({nm!r})"
                    )
            elif model.soils._find_name(nm) is not None:
                raise ModelError(
                    f"{where}: the model has a soil named {nm!r} that is not the shared soil {sid}"
                )
            else:
                missing.append(spec)
        for spec in missing:
            model._call(raw.insert_soil, spec)
        i = 1 + max([0, *self._p._sections])
        self._p._sections[i] = _Record(name, st, model)
        return Section(self._p, i)

    def remove(self, section: Section) -> None:
        s = self._p._section_ref(section, "project.sections.remove")
        del self._p._sections[s.id]

    def set_station(self, section: Section, station: float | None) -> None:
        where = "project.sections.set_station"
        s = self._p._section_ref(section, where)
        self._p._sections[s.id].station = (
            None if station is None else g.number(where, "station", station)
        )

    def to_frame(self) -> Any:
        from slope._containers import _pd

        rows = [
            (i, r.name, r.station, r.model.title, len(r.model.situations))
            for i, r in self._p._sections.items()
        ]
        return (
            _pd()
            .DataFrame(rows, columns=["id", "name", "station", "title", "situations"])
            .set_index("id")
        )

    def __repr__(self) -> str:
        return f"<{len(self)} sections>"


class Project:
    def __init__(self, title: str = "") -> None:
        self._sections: dict[int, _Record] = {}
        self._lib = Model("shared soils")
        self.title = title

    @property
    def title(self) -> str:
        return self._title

    @title.setter
    def title(self, value: str) -> None:
        if not isinstance(value, str):
            raise ModelError(f"Project: title must be a string, got {value!r}")
        self._title = value

    @functools.cached_property
    def soils(self) -> SharedSoils:
        return SharedSoils(self)

    @functools.cached_property
    def sections(self) -> Sections:
        return Sections(self)

    def _section_ref(self, obj: Any, where: str) -> Section:
        if isinstance(obj, Section):
            if obj._p is not self:
                raise IdKindError(f"{where}: {obj!r} belongs to another project")
            if obj.id not in self._sections:
                raise NotFoundError(
                    f"{where}: section {obj.id} is not in this project",
                    kind="section",
                    id=obj.id,
                )
            return obj
        if isinstance(obj, int) and (not isinstance(obj, bool)):
            raise IdKindError(
                f"{where}: a Section is expected, got the int {obj}: write project.sections[{obj}]"
            )
        raise IdKindError(
            f"{where}: a Section is expected, got {type(obj).__name__} {obj!r}"
        )

    def _parts(
        self,
    ) -> tuple[str, list[dict[str, Any]], list[tuple[int, str, float | None, Any]]]:
        return (
            self._title,
            _soil_specs(self._lib),
            [(i, r.name, r.station, r.model._raw) for i, r in self._sections.items()],
        )

    def _first_with(self, situation: int) -> Model | None:
        for r in self._sections.values():
            if situation in r.model._raw._ids("situation"):
                return r.model
        return None

    def _diagnostics(self, raw: Sequence[dict[str, Any]]) -> tuple[Diagnostic, ...]:
        out = []
        for d in raw:
            sid = d.get("section")
            if sid is not None and int(sid) in self._sections:
                sec = Section(self, int(sid))
                one = _diagnostics(sec.model, [d])[0]
                out.append(one._replace(section=sec))
                continue
            s = d.get("situation")
            m = None if s is None else self._first_with(int(s))
            out.append(
                Diagnostic(
                    Level(d["level"]),
                    str(d["code"]),
                    str(d["message"]),
                    (),
                    None if m is None or s is None else Situation(m, int(s)),
                )
            )
        return tuple(out)

    def _entities(self, d: dict[str, Any]) -> list[Entity]:
        sid = d.get("section")
        if sid is None or int(sid) not in self._sections:
            return []
        model = self._sections[int(sid)].model
        return [_entity(model, str(k), int(i)) for k, i in d["entities"]]

    def _call(self, fn: Any, *args: Any) -> Any:
        try:
            return fn(*args)
        except (ValueError, KeyError, _slope._CancelledError) as e:
            raise _from_extension(
                e, self._diagnostics, entities_of=self._entities
            ) from None

    def validate(self) -> list[Diagnostic]:
        return list(
            self._diagnostics(self._call(_slope.validate_project, *self._parts()))
        )

    @overload
    def analyze(
        self,
        *,
        method: Method | str | None = None,
        methods: None = None,
        situations: Sequence[Situation] | None = None,
        surfaces: Surfaces | None = None,
        slices: int | None = None,
        interslice: InterSliceFunction | str | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> ProjectResults[Stability]: ...

    @overload
    def analyze(
        self,
        *,
        method: None = None,
        methods: Sequence[Method | str],
        situations: Sequence[Situation] | None = None,
        surfaces: Surfaces | None = None,
        slices: int | None = None,
        interslice: InterSliceFunction | str | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> ProjectResults[Comparison]: ...

    def analyze(
        self,
        *,
        method: Method | str | None = None,
        methods: Sequence[Method | str] | None = None,
        situations: Sequence[Situation] | None = None,
        surfaces: Surfaces | None = None,
        slices: int | None = None,
        interslice: InterSliceFunction | str | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> ProjectResults[Stability] | ProjectResults[Comparison]:
        where = "project.analyze"
        calcs = []
        for r in self._sections.values():
            _, calc = r.model._request(
                where, method, methods, surfaces, slices, interslice
            )
            calcs.append(calc)
        ids: list[int] | None = None
        if situations is not None:
            if isinstance(situations, Situation):
                raise ModelError(
                    f"{where}: situations is a sequence of situations (write situations=[S])"
                )
            ids = []
            for s in situations:
                if not isinstance(s, Situation):
                    raise IdKindError(
                        f"{where}: a Situation is expected, got {type(s).__name__} {s!r}"
                    )
                if not any(
                    (s._m._lineage is r.model._lineage for r in self._sections.values())
                ):
                    raise IdKindError(f"{where}: {s!r} belongs to no section's model")
                if s.id in ids:
                    raise ModelError(f"{where}: situation {s.id} is given twice")
                ids.append(s.id)
        title, soils, sections = self._parts()
        raw = self._call(
            _slope.analyze_sections,
            title,
            soils,
            sections,
            calcs,
            ids,
            threads_for(threads),
            _flag(where, cancel),
        )
        p = raw["provenance"]
        prov = Provenance(
            str(p["kernel"]),
            str(p["version"]),
            tuple((str(x) for x in p["references"])),
        )
        out: list[SectionResults[Any]] = []
        for sr in raw["sections"]:
            sec = Section(self, int(sr["section"]))
            model = sec.model
            rep = sr["report"]
            diags = tuple(
                (
                    d._replace(section=sec)
                    for d in _diagnostics(model, rep["diagnostics"])
                )
            )
            sprov = Provenance(
                str(rep["provenance"]["kernel"]),
                str(rep["provenance"]["version"]),
                tuple((str(x) for x in rep["provenance"]["references"])),
            )
            per: list[tuple[Situation, Any]] = []
            for st in rep["situations"]:
                sit = Situation(model, int(st["situation"]))
                nm = st.get("newmark")
                newmark = (
                    None
                    if nm is None
                    else NewmarkResult(
                        nm, model._raw._situation(sit.id)["newmark"]["motion"]
                    )
                )
                results = [
                    Stability(
                        x,
                        model,
                        sit,
                        diagnostics=diags,
                        provenance=sprov,
                        newmark=newmark,
                    )
                    for x in st["methods"]
                ]
                per.append(
                    (
                        sit,
                        results[0]
                        if methods is None
                        else Comparison(
                            results,
                            sit,
                            diagnostics=diags,
                            provenance=sprov,
                            newmark=newmark,
                        ),
                    )
                )
            out.append(SectionResults(sec, per, diagnostics=diags, provenance=sprov))
        governing = []
        for gr in raw["governing"]:
            sid = int(gr["situation"])
            gsec = None if gr["section"] is None else Section(self, int(gr["section"]))
            home = gsec.model if gsec is not None else self._first_with(sid)
            assert home is not None
            governing.append(
                GoverningSection(
                    Situation(home, sid),
                    Method(gr["method"]),
                    None if gr["fs"] is None else float(gr["fs"]),
                    float(gr["required"]),
                    gsec,
                    int(gr["n_sections"]),
                    int(gr["n_without"]),
                )
            )
        return ProjectResults(
            out,
            governing=tuple(governing),
            diagnostics=self._diagnostics(raw["diagnostics"]),
            provenance=prov,
        )

    def summary(self) -> str:
        lines = [
            f"slope project {self.title!r}: {len(self.sections)} sections, {len(self.soils)} shared soils"
        ]
        for s in self.soils:
            lines.append(
                f"  shared soil {s.id:3d} {s.name!r}: gamma={s.gamma:g}, {s.strength}"
            )
        for sec in self.sections:
            st = "" if sec.station is None else f" at station {sec.station:g} m"
            m = sec.model
            lines.append(
                f"  section {sec.id:3d} {sec.name!r}{st}: model {m.title!r}, {len(m.regions)} regions, {len(m.situations)} situations"
            )
        errors = [d for d in self.validate() if d.level is Level.ERROR]
        lines.append(
            "  validate(): "
            + ("no error" if not errors else "; ".join((str(d) for d in errors)))
        )
        return "\n".join(lines)

    def __repr__(self) -> str:
        return f"<slope.Project {self.title!r}: {len(self._sections)} sections, {len(self.soils)} shared soils>"

    def __reduce__(self) -> Any:
        raise TypeError(
            "a Project does not pickle: write it with slope.files.project_to_json"
        )


g.checked_class(Project)
g.checked_class(Sections)
g.checked_class(SharedSoils)
