"""Tileable surface recipes. Each returns height, sRGB tint and gloss arrays."""

from math import tau
from random import Random

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

from lib.baking import periodic_noise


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


def _tile(size):
    rng = np.random.default_rng(917)
    v, u = np.mgrid[:size, :size] / size

    def noise(x, y):
        return periodic_noise(rng, u, v, x, y)

    cloud = noise(5, 5)
    grit = rng.random(u.shape)
    return rng, u, v, noise, cloud, grit


def wood(size, *, bark=False):
    rng, u, v, noise, _, grit = _tile(size)
    # Bend growth rings around knots. Splits and pores cut into the same field.
    axis = u + .043*(noise(6, 3)-.5) + .008*noise(19, 6)
    knot = np.zeros_like(u)
    for x, y in ((.22, .64), (.78, .21)):
        dx, dy = u-x, v-y
        r = np.hypot(dx, dy*.55)
        axis -= .78*dx*np.exp(-190*r*r)
        knot += np.exp(-950*r*r)*(.65+.35*np.cos(460*r))
    lines = (.5+.5*np.sin(tau*(24*axis + .16*noise(18, 7))))**5
    grain = periodic_noise(rng, axis, v, 170, 7)
    cracks = _strokes(size, False)
    if bark:
        lines = np.maximum(lines, (1-periodic_noise(rng, axis, v, 23, 6))**3)
    h = .63 + .17*grain + .07*grit - .27*lines - .58*cracks - .31*knot
    return h, .76+.21*grain+.07*grit-.16*lines-.56*cracks-.37*knot, .25*h


def wool(size):
    rng, u, v, _, cloud, grit = _tile(size)
    hair = _strokes(size, True)
    clumps = periodic_noise(rng, u+.05*cloud, v, 30, 4)
    h = .48*clumps + .46*hair + .06*grit
    return h, .42+.48*hair+.24*clumps+.04*grit, .18*hair


def reed(size):
    rng, u, v, noise, _, grit = _tile(size)
    reed = 52*u + .35*noise(13, 3)
    stalk = np.sqrt(1-(2*(reed % 1)-1)**2)
    tone = periodic_noise(rng, (np.floor(reed)+.5)/52, v, 52, 3)
    return .8*stalk+.2*tone, .43+.34*stalk+.29*tone+.05*grit, .22*stalk


def weave(size, *, trim=False):
    _, u, v, noise, cloud, grit = _tile(size)
    # Twill bands reverse diagonal direction down the bolt.
    threads = 12 if trim else 32
    x = threads*u + .16*cloud
    y = threads*v + .16*noise(7, 6)
    twill = np.abs((x/4) % 2 - 1)*4
    over = .5+.5*np.cos(tau*(twill+y)/4)
    yarn = .5+.5*(over*np.cos(tau*x)+(1-over)*np.cos(tau*y))
    h = .70*yarn+.13*grit+.17*cloud
    tint = .48+.39*h+.18*noise(threads, 4)+.08*grit+.09*over
    if trim:
        # Paired running stitches and a dark woven border follow the lapel UVs.
        edge = np.minimum(u, 1-u)
        thread = np.exp(-((edge-.095)/.023)**2)*np.clip(3*np.sin(tau*7*v)+1, 0, 1)
        tint = tint*(.7+.3*(edge>.13))+.47*thread
        h = .55*h+.4*thread+.04*(edge>.13)
    return h, tint, .19*h


def scales(size):
    rng, u, v, noise, cloud, grit = _tile(size)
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


def membrane(size):
    _, _, _, noise, cloud, grit = _tile(size)
    veins = np.exp(-90*(noise(12, 7)-.5)**2)
    return .28*veins+.65*cloud+.07*grit, .83+.16*cloud-.075*veins, .09*cloud


def iron(size):
    _, _, _, noise, _, _ = _tile(size)
    scuff = noise(6, 128)
    pits = np.maximum(0, noise(50, 50)-.7)*2
    return .5+.24*scuff-.45*pits, .78+.2*scuff-.48*pits, .39*scuff


def stone(size):
    _, _, _, noise, cloud, grit = _tile(size)
    h = .33*cloud+.31*noise(15, 18)+.26*noise(51, 49)+.1*grit
    return h, .54+.5*h+.12*grit, .13*h


def skin(size, *, hide=False):
    _, _, _, noise, cloud, grit = _tile(size)
    crease = np.exp(-120*(noise(9, 32 if hide else 11)-.5)**2)
    h = .47+.29*noise(74, 71)+.17*grit-.35*crease
    return h, .65+.35*h+.11*cloud, .32*h


def bamboo(size):
    _, _, v, noise, cloud, grit = _tile(size)
    # Long fibres run along U, with a few quiet growth bands across the split cane.
    fibres = noise(5, 138)
    bands = .5+.5*np.sin(tau*(19*v + .26*noise(5, 9)))
    narrow = np.maximum(0, .68-fibres)**2
    patina = np.clip(1.9*(noise(8, 14)-.61), 0, 1)**1.4
    height = .44+.29*fibres+.13*bands+.09*grit-.23*narrow
    return height, .81+.12*fibres+.08*bands+.05*cloud-.18*narrow-.22*patina, .14*height


def dumpling_wrapper(size):
    _, _, _, noise, cloud, grit = _tile(size)
    ripples = noise(12, 22)
    dimples = noise(37, 33)
    damp = np.clip((.55*cloud+.45*noise(7, 15)-.32)/.39, 0, 1)
    film = damp*damp*(3-2*damp)
    height = .38+.42*ripples+.12*film+.06*dimples+.015*grit
    return height, .94+.045*ripples+.035*dimples-.095*film, .055+.19*film


def minced_filling(size):
    _, _, _, noise, cloud, grit = _tile(size)
    grains = noise(23, 25)
    creases = np.exp(-86*(grains-.46)**2)
    height = .24+.34*noise(10, 12)+.32*grains+.09*grit-.16*creases
    return height, .73+.19*cloud+.13*grains-.08*creases, .10+.22*grains


def parchment(size):
    _, _, _, noise, cloud, grit = _tile(size)
    fibres = .5*(noise(48, 119)+noise(117, 51))
    height = .32+.34*fibres+.10*grit
    return height, .92+.06*cloud+.055*fibres, .075*cloud
