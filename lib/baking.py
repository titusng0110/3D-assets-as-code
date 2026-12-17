"""Bake periodic height, tint and gloss fields into shared PBR maps."""

from collections.abc import Callable
from dataclasses import dataclass
from io import BytesIO

import numpy as np
from PIL import Image


@dataclass(frozen=True)
class Finish:
    field: Callable[[int], tuple[np.ndarray, np.ndarray, np.ndarray]]
    tile_metres: float
    relief_metres: float
    normal_strength: float
    size: int = 256


def periodic_noise(rng, u, v, columns, rows):
    """Smooth periodic value noise, including at warped coordinates outside [0,1]."""
    grid = rng.random((rows, columns))
    x, y = u*columns, v*rows
    i, j = np.floor(x).astype(int), np.floor(y).astype(int)
    a, b = x-i, y-j
    a, b = a*a*(3-2*a), b*b*(3-2*b)
    def row(k):
        return grid[k % rows, i % columns]*(1-a) + grid[k % rows, (i+1) % columns]*a
    return row(j)*(1-b) + row(j+1)*b


def _png(rgb):
    output = BytesIO()
    Image.fromarray(np.rint(np.clip(rgb, 0, 1)*255).astype("uint8")).save(output, format="PNG")
    return output.getvalue()


def bake(name: str, finish: Finish):
    """Return manifest metadata and PNG bytes keyed by map role."""
    size = finish.size
    h, tint, gloss = finish.field(size)
    h = np.clip(h, 0, 1)
    # glTF tangent-space +Y points up, opposite image row order.
    slope = size * finish.relief_metres / (2 * finish.tile_metres)
    nx = (np.roll(h, 1, 1) - np.roll(h, -1, 1)) * slope
    ny = (np.roll(h, -1, 0) - np.roll(h, 1, 0)) * slope
    one = np.ones_like(h)
    n = np.stack((nx, ny, one), axis=-1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    # Very local cavity shading only. Avoid baking directional light into moving views.
    neighbours = sum(np.roll(h, step, axis) for axis in (0, 1) for step in (-3, 3)) / 4
    ao = 1 - .58*np.maximum(0, neighbours-h)
    images = {
        "base_color": _png(np.stack((tint, tint, tint), axis=-1)),
        "normal": _png(.5 + .5*n),
        "ormh": _png(np.stack((ao, 1-gloss, one, h), axis=-1)),
    }
    repeat = 1 / finish.tile_metres
    info = {
        "texCoord": 0, "scale": [repeat, repeat], "offset": [0, 0],
        "heightScaleMeters": finish.relief_metres, "normalStrength": finish.normal_strength,
        "maps": {
            "base_color": {"space": "sRGB", "channels": "RGB"},
            "normal": {"space": "linear", "channels": "XYZ"},
            "ormh": {"space": "linear", "channels": "RGA"},
        },
    }
    for key in images:
        info["maps"][key]["file"] = f"{name}/{key}.png"
    return info, images
