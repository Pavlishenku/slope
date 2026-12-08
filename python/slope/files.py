from __future__ import annotations
import os
from slope import _slope
from slope._model import Model
from slope._project import Project
from slope._slope3d import Slope3d
from slope.errors import ModelError, _from_extension
from slope.params import Calculation3d, Extent

__all__ = [
    "save",
    "load",
    "to_json",
    "from_json",
    "save_project",
    "load_project",
    "project_to_json",
    "project_from_json",
    "save_3d",
    "load_3d",
    "to_json_3d",
    "from_json_3d",
]


def to_json(model: Model) -> str:
    if not isinstance(model, Model):
        raise TypeError(f"to_json: a slope.Model is expected, got {model!r}")
    return str(model._raw.to_json())


def from_json(text: str) -> Model:
    if not isinstance(text, str):
        raise TypeError(f"from_json: a str is expected, got {type(text).__name__}")
    try:
        raw = _slope.Model.from_json(text)
    except ValueError as e:
        raise _from_extension(e) from None
    return Model._wrap(raw)


def save(model: Model, path: str | os.PathLike[str]) -> None:
    text = to_json(model)
    with open(os.fspath(path), "w", encoding="utf-8") as f:
        f.write(text)


def load(path: str | os.PathLike[str]) -> Model:
    with open(os.fspath(path), encoding="utf-8") as f:
        text = f.read()
    try:
        return from_json(text)
    except ModelError as e:
        raise ModelError(f"{os.fspath(path)}: {e}") from None


def _write(path: str | os.PathLike[str], text: str) -> None:
    with open(os.fspath(path), "w", encoding="utf-8") as f:
        f.write(text)


def _read(path: str | os.PathLike[str]) -> str:
    with open(os.fspath(path), encoding="utf-8") as f:
        return f.read()


def project_to_json(project: Project) -> str:
    if not isinstance(project, Project):
        raise TypeError(
            f"project_to_json: a slope.Project is expected, got {project!r}"
        )
    return str(project._call(_slope.project_to_json, *project._parts()))


def project_from_json(text: str) -> Project:
    if not isinstance(text, str):
        raise TypeError(
            f"project_from_json: a str is expected, got {type(text).__name__}"
        )
    p = Project()
    try:
        title, soils, sections = _slope.project_from_json(text)
    except ValueError as e:
        raise _from_extension(e, p._diagnostics) from None
    p.title = str(title)
    for spec in soils:
        p._lib._raw.insert_soil(spec)
    from slope._project import _Record

    for i, name, station, raw in sections:
        p._sections[int(i)] = _Record(
            str(name), None if station is None else float(station), Model._wrap(raw)
        )
    return p


def save_project(project: Project, path: str | os.PathLike[str]) -> None:
    _write(path, project_to_json(project))


def load_project(path: str | os.PathLike[str]) -> Project:
    text = _read(path)
    try:
        return project_from_json(text)
    except ModelError as e:
        raise ModelError(f"{os.fspath(path)}: {e}", diagnostics=e.diagnostics) from None


def to_json_3d(slope: Slope3d) -> str:
    if not isinstance(slope, Slope3d):
        raise TypeError(f"to_json_3d: a slope.Slope3d is expected, got {slope!r}")
    calc = slope._stored("to_json_3d")
    return str(
        slope._call(slope.model._raw.to_json_3d, slope.extent._raw(), calc._raw())
    )


def from_json_3d(text: str) -> Slope3d:
    if not isinstance(text, str):
        raise TypeError(f"from_json_3d: a str is expected, got {type(text).__name__}")
    try:
        raw, extent, calc = _slope.Model.from_json_3d(text)
    except ValueError as e:
        raise _from_extension(e) from None
    return Slope3d(
        Model._wrap(raw),
        extent=Extent._from_raw(extent),
        calculation=Calculation3d._from_raw(calc),
    )


def save_3d(slope: Slope3d, path: str | os.PathLike[str]) -> None:
    _write(path, to_json_3d(slope))


def load_3d(path: str | os.PathLike[str]) -> Slope3d:
    text = _read(path)
    try:
        return from_json_3d(text)
    except ModelError as e:
        raise ModelError(f"{os.fspath(path)}: {e}") from None
