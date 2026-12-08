from __future__ import annotations
from collections.abc import Sequence
from typing import Any, overload
from slope import _guard as g
from slope._enums import Method, coerce
from slope._model import Model, _flag
from slope._options import CancelToken, threads_for
from slope._situations import Situation
from slope.errors import IdKindError, ModelError
from slope.params import (
    Calculation3d,
    Columns,
    Extent,
    Surfaces3d,
    _check_surfaces3d,
    _search3d_raw,
)
from slope.results import (
    Comparison3d,
    Diagnostic,
    Provenance,
    Stability3d,
    _diagnostics,
)

__all__ = ["Slope3d"]


class Slope3d:
    def __init__(
        self,
        model: Model,
        *,
        extent: Extent | None = None,
        calculation: Calculation3d | None = None,
    ) -> None:
        if not isinstance(model, Model):
            raise IdKindError(
                f"Slope3d: model must be a slope.Model, got {type(model).__name__} {model!r}"
            )
        self._model = model
        self.extent = Extent() if extent is None else extent
        self.calculation = calculation

    @property
    def model(self) -> Model:
        return self._model

    @property
    def extent(self) -> Extent:
        return self._extent

    @extent.setter
    def extent(self, value: Extent) -> None:
        if not isinstance(value, Extent):
            raise ModelError(
                f"Slope3d: extent must be a slope.params.Extent, got {value!r}"
            )
        self._extent = value

    @property
    def calculation(self) -> Calculation3d | None:
        return self._calculation

    @calculation.setter
    def calculation(self, value: Calculation3d | None) -> None:
        if value is not None and (not isinstance(value, Calculation3d)):
            raise ModelError(
                f"Slope3d: calculation must be a slope.params.Calculation3d or None, got {value!r}"
            )
        self._calculation = value

    def _stored(self, where: str) -> Calculation3d:
        if self._calculation is None:
            raise ModelError(
                f"{where}: the problem has no stored calculation: give surfaces= (an Ellipsoid, a Cylinder or an EllipsoidGrid) or set slope.calculation = slope.params.Calculation3d(surfaces=...)"
            )
        return self._calculation

    def _request(
        self,
        where: str,
        method: Method | str | None,
        methods: Sequence[Method | str] | None,
        surfaces: Surfaces3d | None,
        columns: Columns | None,
    ) -> dict[str, Any]:
        if method is not None and methods is not None:
            raise ModelError(
                f"{where}: give method= (one result) or methods= (a comparison), not both"
            )
        if methods is None:
            ms = [
                coerce(
                    Method,
                    Method.BISHOP if method is None else method,
                    f"{where} method",
                )
            ]
        else:
            if isinstance(methods, (str, Method)):
                raise ModelError(
                    f"{where}: methods is a sequence (write method={methods!r} for one method)"
                )
            ms = [coerce(Method, x, f"{where} methods") for x in methods]
            if not ms:
                raise ModelError(f"{where}: methods is empty")
            if len(set(ms)) != len(ms):
                raise ModelError(f"{where}: a method is given twice")
        surf = (
            self._stored(where).surfaces
            if surfaces is None
            else _check_surfaces3d(where, surfaces)
        )
        if columns is not None and (not isinstance(columns, Columns)):
            raise ModelError(
                f"{where}: columns must be a slope.params.Columns, got {columns!r}"
            )
        cols = (
            columns
            if columns is not None
            else self._calculation.columns
            if self._calculation is not None
            else Columns()
        )
        return {
            "methods": [x.value for x in ms],
            "search": _search3d_raw(surf),
            "columns": cols._raw(),
        }

    def _call(self, fn: Any, *args: Any) -> Any:
        return self._model._call(fn, *args)

    @overload
    def analyze(
        self,
        situation: Situation,
        *,
        method: Method | str | None = None,
        methods: None = None,
        surfaces: Surfaces3d | None = None,
        columns: Columns | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> Stability3d: ...

    @overload
    def analyze(
        self,
        situation: Situation,
        *,
        method: None = None,
        methods: Sequence[Method | str],
        surfaces: Surfaces3d | None = None,
        columns: Columns | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> Comparison3d: ...

    def analyze(
        self,
        situation: Situation,
        *,
        method: Method | str | None = None,
        methods: Sequence[Method | str] | None = None,
        surfaces: Surfaces3d | None = None,
        columns: Columns | None = None,
        threads: int | None = None,
        cancel: CancelToken | None = None,
    ) -> Stability3d | Comparison3d:
        where = "Slope3d.analyze"
        sid = self._model._ref(situation, Situation, where)
        calc = self._request(where, method, methods, surfaces, columns)
        raw = self._call(
            self._model._raw.analyze_3d,
            self._extent._raw(),
            calc,
            [sid],
            threads_for(threads),
            _flag(where, cancel),
        )
        diags = _diagnostics(self._model, raw["diagnostics"])
        p = raw["provenance"]
        prov = Provenance(
            str(p["kernel"]),
            str(p["version"]),
            tuple((str(r) for r in p["references"])),
        )
        sit = Situation(self._model, sid)
        results = [
            Stability3d(r, self._model, sit, diagnostics=diags, provenance=prov)
            for r in raw["situations"][0]["methods"]
        ]
        if methods is None:
            return results[0]
        return Comparison3d(results, sit, diagnostics=diags, provenance=prov)

    def validate(self) -> list[Diagnostic]:
        calc = self._stored("Slope3d.validate")
        return list(
            _diagnostics(
                self._model,
                self._call(
                    self._model._raw.validate_3d, self._extent._raw(), calc._raw()
                ),
            )
        )

    def __repr__(self) -> str:
        ex = self._extent
        planes = (
            "unbounded"
            if ex.y_min is None and ex.y_max is None
            else f"y in [{('-inf' if ex.y_min is None else format(ex.y_min, 'g'))}, {('+inf' if ex.y_max is None else format(ex.y_max, 'g'))}]"
        )
        return f"<slope.Slope3d {self._model.title!r}: {planes}>"


g.checked_class(Slope3d)
