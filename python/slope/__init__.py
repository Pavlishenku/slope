from __future__ import annotations

try:
    from slope import _slope
except ImportError as exc:
    raise ImportError(
        "the compiled slope._slope extension is missing: build it with `maturin develop -m crates/slope-py/Cargo.toml`"
    ) from exc
from slope import (
    errors,
    examples,
    factors,
    files,
    kinds,
    params,
    results,
    seismic,
    units,
)
from slope._model import Model
from slope._project import Project
from slope._slope3d import Slope3d
from slope._options import CancelToken, options
from slope.errors import (
    CancelledError,
    GeometryError,
    IdKindError,
    ModelError,
    NotFoundError,
    SlopeError,
    UnitWarning,
)

__version__: str = _slope.__version__
__all__: list[str] = [
    "Model",
    "Project",
    "Slope3d",
    "options",
    "CancelToken",
    "__version__",
    "SlopeError",
    "ModelError",
    "GeometryError",
    "NotFoundError",
    "IdKindError",
    "CancelledError",
    "UnitWarning",
    "units",
    "kinds",
    "params",
    "results",
    "files",
    "errors",
    "factors",
    "examples",
    "seismic",
]


def __dir__() -> list[str]:
    return sorted(__all__)
