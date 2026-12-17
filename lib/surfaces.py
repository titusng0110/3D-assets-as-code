"""Tileable procedural detail in physical units. Positive V points up the model."""

from dataclasses import dataclass
from io import BytesIO
from math import tau
from random import Random

import numpy as np
from PIL import Image, ImageDraw, ImageFilter


@dataclass(frozen=True)
class Finish:
    tile_metres: float
    relief_metres: float
    normal_strength: float
    size: int = 256


FINISHES = {
    "oak": Finish(.78, .003, .80, 512),
    "iron": Finish(.36, .00055, .7),
    "bark": Finish(.65, .009, .75, 512),
    "reed": Finish(.54, .008, .80, 512),
    "stone": Finish(.48, .007, .75),
    "linen": Finish(.22, .0011, .8),
    "trim": Finish(.065, .0008, .8),
    "leather": Finish(.24, .0012, .65),
    "wool": Finish(.72, .005, .78, 512),
    "hide": Finish(.43, .005, .70),
    "scales": Finish(1.06, .005, .55, 512),
    "membrane": Finish(1.5, .002, .5),
}


def _noise(rng, u, v, columns, rows):
    """Smooth periodic value noise, including at warped coordinates outside [0,1]."""
    grid = rng.random((rows, columns))
    x, y = u*columns, v*rows
    i, j = np.floor(x).astype(int), np.floor(y).astype(int)
    a, b = x-i, y-j
    a, b = a*a*(3-2*a), b*b*(3-2*b)
    def row(k):
        return grid[k % rows, i % columns]*(1-a) + grid[k % rows, (i+1) % columns]*a
    return row(j)*(1-b) + row(j+1)*b


def _strokes(size, fur):
    """Draw tapered hairs or forked checks. Wrap strokes across tile boundaries."""
    rng = Random(524 if fur else 766)
    canvas = Image.new("L", (size, size), 120 if fur else 0)
    draw = ImageDraw.Draw(canvas)

    def stroke(points, width, tone):
        for dx in (0, -size if points[0][0] > size/2 else size):
            for dy in (0, -size):
                shifted = [(round(x+dx), round(y+dy)) for x, y in points]
                draw.line(shifted, fill=tone, width=width)
                if width > 1:
                    draw.line(shifted[:len(points)//2], fill=tone, width=width+1)

    for _ in range(5500 if fur else 25):
        x, y = rng.random()*size, rng.random()*size
        length = size*rng.uniform(.035, .31)
        drift = rng.uniform(-.13, .13) if fur else rng.uniform(-.05, .05)
        points = []
        for t in np.linspace(0, 1, 17):
            z = y + length*t
            if fur:
                # Nearby strands follow the same locks, with flyaways at the ends.
                warp = 5*np.sin(tau*(2*z/size + .34*np.sin(tau*4*x/size)))
                warp += 1.4*np.sin(tau*(6*z/size + 9*x/size))
            else:
                x += rng.uniform(-1.0, 1.0)
                warp = 0
            points.append((x + warp + t*t*drift*length, z))
        if fur:
            stroke(points, 1 if rng.random() < .8 else 2, rng.randint(12, 244))
        else:
            stroke(points, rng.choice((1, 1, 2)), rng.randint(145, 255))
            stroke([(px + i*.93, py) for i, (px, py) in enumerate(points[6:])], 1, 135)
    return np.asarray(canvas.filter(ImageFilter.GaussianBlur(.58))) / 255


def _field(name, size):
    """Return relief, sRGB tint and gloss variation from the same physical features."""
    rng = np.random.default_rng(917)
    v, u = np.mgrid[:size, :size] / size
    noise = lambda x, y: _noise(rng, u, v, x, y)
    cloud = noise(5, 5)
    grit = rng.random(u.shape)
    if name in ("oak", "bark"):
        # Bend growth rings around knots. Splits and pores cut into the same field.
        axis = u + .043*(noise(6, 3)-.5) + .008*noise(19, 6)
        knot = np.zeros_like(u)
        for x, y in ((.22, .64), (.78, .21)):
            dx, dy = u-x, v-y
            r = np.hypot(dx, dy*.55)
            axis -= .78*dx*np.exp(-190*r*r)
            knot += np.exp(-950*r*r)*(.65+.35*np.cos(460*r))
        lines = (.5+.5*np.sin(tau*(24*axis + .16*noise(18, 7))))**5
        grain = _noise(rng, axis, v, 170, 7)
        cracks = _strokes(size, False)
        if name == "bark":
            lines = np.maximum(lines, (1-_noise(rng, axis, v, 23, 6))**3)
        h = .63 + .17*grain + .07*grit - .27*lines - .58*cracks - .31*knot
        return h, .76+.21*grain+.07*grit-.16*lines-.56*cracks-.37*knot, .25*h
    if name == "wool":
        hair = _strokes(size, True)
        clumps = _noise(rng, u+.05*cloud, v, 30, 4)
        h = .48*clumps + .46*hair + .06*grit
        return h, .42+.48*hair+.24*clumps+.04*grit, .18*hair
    if name == "reed":
        reed = 52*u + .35*noise(13, 3)
        stalk = np.sqrt(1-(2*(reed % 1)-1)**2)
        tone = _noise(rng, (np.floor(reed)+.5)/52, v, 52, 3)
        return .8*stalk+.2*tone, .43+.34*stalk+.29*tone+.05*grit, .22*stalk
    if name in ("linen", "trim"):
        # Twill bands reverse diagonal direction down the bolt.
        threads = 12 if name == "trim" else 32
        x = threads*u + .16*cloud
        y = threads*v + .16*noise(7, 6)
        twill = np.abs((x/4) % 2 - 1)*4
        over = .5+.5*np.cos(tau*(twill+y)/4)
        yarn = .5+.5*(over*np.cos(tau*x)+(1-over)*np.cos(tau*y))
        h = .70*yarn+.13*grit+.17*cloud
        tint = .48+.39*h+.18*noise(threads, 4)+.08*grit+.09*over
        if name == "trim":
            # Paired running stitches and a dark woven border follow the lapel UVs.
            edge = np.minimum(u, 1-u)
            thread = np.exp(-((edge-.095)/.023)**2)*np.clip(3*np.sin(tau*7*v)+1, 0, 1)
            tint = tint*(.7+.3*(edge>.13))+.47*thread
            h = .55*h+.4*thread+.04*(edge>.13)
        return h, tint, .19*h
    if name == "scales":
        # A curved overlapping edge for each staggered row, with irregular facets.
        x = 8*u + .25*(cloud-.5)
        y = 10*v + .27*(noise(5, 6)-.5)
        h = np.zeros_like(u)
        shade = np.zeros_like(u)
        variation = rng.random((10, 8))
        for row in (np.floor(y)-1, np.floor(y)):
            column = x+.5*row
            dx = 2*(column % 1)-1
            dy = y-row
            rim = 1.38-.38*dx**2-dy
            inside = (dy >= 0) & (rim >= 0)
            crown = np.sqrt(1-dx**2)*np.minimum(1, 2.5*dy)
            h = np.where(inside, (.35+.6*crown)*np.clip(7*rim, 0, 1), h)
            face = variation[row.astype(int) % 10, np.floor(column).astype(int) % 8]
            shade = np.where(inside, .65+.24*face+.1*crown, shade)
        return .97*h+.03*grit, shade*(.79+.21*h), .09*h
    if name == "membrane":
        veins = np.exp(-90*(noise(12, 7)-.5)**2)
        return .28*veins+.65*cloud+.07*grit, .83+.16*cloud-.075*veins, .09*cloud
    if name == "iron":
        scuff = noise(6, 128)
        pits = np.maximum(0, noise(50, 50)-.7)*2
        return .5+.24*scuff-.45*pits, .78+.2*scuff-.48*pits, .39*scuff
    if name == "stone":
        h = .33*cloud+.31*noise(15, 18)+.26*noise(51, 49)+.1*grit
        return h, .54+.5*h+.12*grit, .13*h
    if name in ("leather", "hide"):
        crease = np.exp(-120*(noise(9, 32 if name == "hide" else 11)-.5)**2)
        h = .47+.29*noise(74, 71)+.17*grit-.35*crease
        return h, .65+.35*h+.11*cloud, .32*h
    raise ValueError(f"Unknown finish {name}")


def _png(rgb):
    output = BytesIO()
    Image.fromarray(np.rint(np.clip(rgb, 0, 1)*255).astype("uint8")).save(output, format="PNG")
    return output.getvalue()


def bake(name):
    finish = FINISHES[name]
    size = finish.size
    h, tint, gloss = _field(name, size)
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
