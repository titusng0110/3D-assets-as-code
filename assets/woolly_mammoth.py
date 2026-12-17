"""A low-poly woolly mammoth with a layered coat and curled ivory tusks."""

from itertools import pairwise
from math import cos, sin, sqrt, tau
from pathlib import Path
from random import Random
import sys

import bpy
import bmesh
from mathutils import Matrix, Vector
from mathutils.geometry import interpolate_bezier

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from lib.geometry import add_tube, bridge_rings, mesh_object
from lib.lod import export_lods
from lib.materials import pbr_material


# Stations along Y, with half-width, belly height and back height in metres.
BODY = (
    (-1.48, 0.54, 2.08, 3.56),
    (-1.26, 0.95, 1.69, 4.06),
    (-1.06, 1.12, 1.47, 4.37),
    (-0.90, 1.20, 1.41, 4.51),
    (-0.69, 1.26, 1.35, 4.56),
    (-0.46, 1.30, 1.29, 4.51),
    (-0.14, 1.32, 1.24, 4.38),
    (0.28, 1.31, 1.22, 4.18),
    (0.77, 1.25, 1.26, 3.91),
    (1.28, 1.05, 1.42, 3.56),
    (1.66, 0.81, 1.59, 3.22),
    (1.93, 0.50, 1.88, 2.99),
    (2.04, 0.20, 2.13, 2.79),
)
HEAD = (
    (-2.50, 0.31, 2.46, 3.13),
    (-2.38, 0.50, 2.35, 3.51),
    (-2.17, 0.67, 2.26, 3.76),
    (-1.91, 0.75, 2.22, 3.84),
    (-1.61, 0.69, 2.31, 3.79),
    (-1.31, 0.53, 2.58, 3.54),
    (-1.03, 0.49, 2.68, 3.48),
)
HEAD_PIVOT = Vector((0.0, -1.88, 2.52))
HEAD_PLACEMENT = (
    Matrix.Translation(HEAD_PIVOT + Vector((0.0, -0.14, 0.025)))
    @ Matrix.Diagonal((1.21, 1.02, 1.42, 1.0))
    @ Matrix.Translation(-HEAD_PIVOT)
)
COAT, OCHRE, RUSSET, SHADOW, HIDE, CREASE, EAR, NAIL, IVORY, SCLERA, IRIS, PUPIL = range(12)
BODY_SIDES = (22, 18, 14, 10, 8)
LEG_SIDES = (18, 14, 10, 8, 6)
BODY_STATIONS = (None, None, None, (0, 1, 3, 4, 6, 8, 10, 12), (0, 1, 4, 7, 10, 12))
HEAD_STATIONS = (None, None, None, (0, 1, 2, 3, 4, 6), (0, 2, 3, 6))
LEG_STATIONS = (None, None, (0, 1, 3, 4, 6, 7, 8, 10), (0, 1, 4, 6, 8, 10), (0, 1, 5, 10))
TRUNK_STATIONS = (None, None, None, (0, 1, 2, 4, 6, 7, 8, 9, 11, 12), (0, 1, 3, 6, 8, 10, 12))
TUSK_STATIONS = (None, None, None, (0, 1, 2, 4, 6, 7, 8, 10, 11, 12), (0, 2, 4, 6, 8, 10, 12))


def select_stations(profile, indices):
    return tuple(profile[i] for i in indices) if indices is not None else profile


def body_length(y):
    """Stretch the barrel and hindquarters from the front of the chest."""
    chest = BODY[0][0]
    return chest + (y - chest) * 1.18


def profile_at(profile, at):
    """Interpolate the parameters between two stations of a loft."""
    for (start, *first), (end, *second) in pairwise(profile):
        if start <= at <= end:
            fraction = (at - start) / (end - start)
            return tuple(a + (b - a) * fraction for a, b in zip(first, second, strict=True))
    raise ValueError(f"Surface sample {at} falls outside the loft")


def polygon_direction(heading, sides):
    step = tau / sides
    index = heading // step
    angle = index * step
    weight = (heading - angle) / step
    return (sin(angle) * (1 - weight) + sin(angle + step) * weight,
            cos(angle) * (1 - weight) + cos(angle + step) * weight)


def body_point(profile, sides, y, heading, lift=0.0):
    width, low, high = profile_at(profile, y)
    x, up = polygon_direction(heading, sides)
    return Vector((x * (width + lift), y, (high + low) * 0.5 + up * ((high - low) * 0.5 + lift)))


def leg_point(profile, sides, heading, z, lift=0.0):
    x, y, across, depth = profile_at(profile, z)
    dx, dy = polygon_direction(heading, sides)
    return Vector((x + dx * (across + lift), y + dy * (depth + lift), z))


def cap_loft(mesh, rings, color, bands=(), *, smooth=False):
    mesh.faces.new(rings[0][::-1]).material_index = color
    mesh.faces.new(rings[-1]).material_index = color
    for first, second in pairwise(rings):
        for sector, face in enumerate(bridge_rings(mesh, first, second)):
            face.material_index = bands[sector * len(bands) // len(first)] if bands else color
            face.smooth = smooth


def add_torso(mesh, profile, sample, bands, sides):
    angles = [tau * i / sides for i in range(sides)]
    rings = [[mesh.verts.new(sample(y, angle)) for angle in angles] for y, *_ in profile]
    cap_loft(mesh, rings, COAT, bands, smooth=True)


def fur_faces(mesh, outline, keel, underside, color):
    """Give each tapered lock a raised ridge and a closed underside."""
    rim = [mesh.verts.new(point) for point in outline]
    top = mesh.verts.new(keel)
    bottom = mesh.verts.new(underside)
    for i, vertex in enumerate(rim):
        next_vertex = rim[(i + 1) % len(rim)]
        face = mesh.faces.new((vertex, next_vertex, top))
        face.material_index = color
        face.smooth = True
        face = mesh.faces.new((next_vertex, vertex, bottom))
        face.material_index = SHADOW
        face.smooth = True


LOCK_EDGES = (
    (0.0, -0.35, -0.050), (0.22, -0.46, 0.006), (0.46, -0.37, 0.016),
    (0.74, -0.20, 0.030), (0.96, -0.047, 0.044), (1.0, 0.059, 0.051),
    (0.95, 0.145, 0.046), (0.67, 0.25, 0.028), (0.32, 0.43, 0.006), (0.0, 0.35, -0.050),
)


def flowing_lock(mesh, root, tip, width, normal, color):
    root, tip, normal = Vector(root), Vector(tip), Vector(normal).normalized()
    across = (tip - root).cross(normal).normalized()
    outline = [
        root.lerp(tip, down) + across * (width * edge) + normal * (0.65 * lift)
        for down, edge, lift in LOCK_EDGES
    ]
    middle = root.lerp(tip, 0.45)
    fur_faces(mesh, outline, middle + normal * 0.054, middle - normal * 0.046, color)


CLUMP_OUTLINE = (  # (distance down the clump, displacement across it, height off the coat)
    (0.00, -0.32, -0.046), (0.18, -0.49, -0.012), (0.49, -0.47, 0.023),
    (0.73, -0.36, 0.037), (0.96, -0.20, 0.061), (0.85, -0.095, 0.037),
    (0.99, 0.015, 0.061), (1.00, 0.13, 0.066), (0.89, 0.27, 0.051),
    (0.57, 0.45, 0.030), (0.25, 0.43, 0.001), (0.00, 0.32, -0.046),
)
CLUMP_RIM = tuple(
    tuple(a + (b - a) * blend for a, b in zip(first, second, strict=True))
    for first, second in pairwise((*CLUMP_OUTLINE, CLUMP_OUTLINE[0]))
    for blend in (0.20, 0.80)
)


def pelt_clump(mesh, sample, rng, across, start, width, length, drift, color, scales, layer_lift, rim):
    """Lay an asymmetric, rounded clump onto the sampled body or leg surface."""
    curl = rng.uniform(-0.26, 0.26) * width
    flip = rng.choice((-1, 1))
    taper = rng.uniform(-0.19, 0.19)
    loft = rng.uniform(0.050, 0.083)
    if not rim:
        return  # Consume the same shape samples even when this clump is omitted.

    def point(down, edge, rise):
        lateral = across + width * flip * edge + drift * down + curl * sin(tau * down / 2)
        drop = length * down * (1 + taper * edge * down)
        stacking = layer_lift * min(1.0, down * 4)
        return mesh.verts.new(sample(lateral, start + drop, rise + stacking))

    shell = [point(down, edge, rise) for down, edge, rise in rim]
    previous = shell
    for scale in scales:
        crown = loft * sqrt(1 - scale ** 2)
        ring = []
        for down, edge, rise in rim:
            advance = 0.44 + (down - 0.44) * scale
            cross = edge * scale
            grain = 0.006 * cos(tau * (3.65 * cross + 0.25 * advance)) * sin(tau * advance / 2)
            ring.append(point(advance, cross, crown + rise * scale + grain))
        for face in bridge_rings(mesh, previous, ring):
            face.material_index = color
            face.smooth = True
        previous = ring

    top = point(0.44, 0.0, loft + 0.006)
    bottom = point(0.45, 0.0, -0.051)
    for i in range(len(shell)):
        j = (i + 1) % len(shell)
        upper = mesh.faces.new((previous[i], previous[j], top))
        upper.material_index = color
        upper.smooth = True
        lower = mesh.faces.new((shell[i], bottom, shell[j]))
        lower.material_index = SHADOW
        lower.smooth = True


def lay_clumps(mesh, rng, sample, level, *, span, starts, widths, lengths, flow, jitter, colors, broad_width=0.0):
    """Overlap variable-width clumps along staggered root lines."""
    for layer, start in enumerate(starts):
        across = span[0] + rng.uniform(0, widths[0] * 0.50)
        index = 0
        while across < span[1]:
            width = rng.uniform(*widths)
            scales = (0.80, 0.56, 0.29) if width >= broad_width else (0.72, 0.38)
            rim = CLUMP_RIM
            cover = width
            if level == 1:
                rim, scales = CLUMP_OUTLINE, (0.55,)
            elif level == 2:
                rim, scales = CLUMP_OUTLINE[::2] if (index + layer) % 2 == 0 else (), ()
                cover *= 1.24
            elif level == 3:
                # Retain broad groups at the mantle and hem instead of isolated locks everywhere.
                hem = layer == 0 or layer == len(starts) - 2
                interval = 2 if len(starts) > 3 else 4
                rim, scales = CLUMP_OUTLINE[::2] if hem and (index + layer) % interval == 0 else (), ()
                cover *= 1.43
            pelt_clump(mesh, sample, rng, across, start + rng.uniform(-jitter, jitter),
                       cover, rng.uniform(*lengths), rng.uniform(*flow), rng.choice(colors), scales, 0.018 * layer, rim)
            across += width * rng.uniform(0.56, 0.87)
            index += 1


def add_coat(mesh, rng, level):
    bands = (OCHRE, COAT, COAT, COAT, SHADOW, SHADOW, SHADOW,
             SHADOW, SHADOW, SHADOW, COAT, COAT, COAT, OCHRE)
    sides = BODY_SIDES[level]
    profile = select_stations(BODY, BODY_STATIONS[level])
    if level >= 3:
        # Keep the underside of the wool in the base silhouette after shedding clumps.
        profile = tuple((y, width * 1.035, low - 0.14 * width, high) for y, width, low, high in profile)

    def torso_surface(y, heading, lift=0):
        point = body_point(profile, sides, y, heading, lift)
        point.y = body_length(y)
        if level >= 3:
            fringe = max(0.0, -cos(heading)) * abs(sin(heading))
            point.z -= 0.20 * fringe * (0.5 + 0.5 * cos(tau * (y + 0.12 * sin(heading)) / 0.63))
        return point

    add_torso(mesh, profile, torso_surface, bands, sides)
    if level == 4:
        return

    # The shoulder mantle, abdominal coat and rump have different lengths and flow.
    for side in (-1, 1):
        def side_of_body(y, heading, lift):
            # Below the ribs the clumps hang with gravity instead of curling under the belly.
            limit = 2.02
            sample = torso_surface(y, side * min(heading, limit), lift)
            hem = max(0.0, heading - limit)
            return sample + Vector((-side * 0.24 * hem, 0.0, -1.39 * hem))

        front = -1.18 if level <= 1 else -1.12
        back = 1.70 if level <= 1 else 1.62
        lay_clumps(mesh, rng, side_of_body, level, span=(front, -0.34), starts=(1.70, 1.28, 0.83, 0.43, 0.055),
                   widths=(0.21, 0.43), lengths=(0.57, 1.05), flow=(-0.11, 0.16), jitter=0.137,
                   colors=(COAT, COAT, COAT, OCHRE, RUSSET, SHADOW))
        lay_clumps(mesh, rng, side_of_body, level, span=(-0.53, 1.13), starts=(1.72, 1.28, 0.81, 0.42, 0.095),
                   widths=(0.24, 0.46), lengths=(0.53, 0.99), flow=(0.045, 0.20), jitter=0.157,
                   colors=(COAT, COAT, OCHRE, OCHRE, SHADOW))
        lay_clumps(mesh, rng, side_of_body, level, span=(0.97, back), starts=(1.60, 1.17, 0.77, 0.32, 0.06),
                   widths=(0.18, 0.35), lengths=(0.46, 0.83), flow=(0.01, 0.15), jitter=0.126,
                   colors=(COAT, COAT, COAT, OCHRE, SHADOW))


def ellipsoid(mesh, center, size, color, *, outward=(0, 0, 1), subdivisions=2, smooth=False):
    normal = Vector(outward).normalized()
    axes = normal.to_track_quat('Z', 'Y').to_matrix().to_4x4()
    transform = Matrix.Translation(center) @ axes @ Matrix.Diagonal((*size, 1.0))
    vertices = bmesh.ops.create_icosphere(mesh, subdivisions=subdivisions, radius=1.0, matrix=transform)['verts']
    for vertex in vertices:
        for face in vertex.link_faces:
            face.material_index = color
            face.smooth = smooth


def leg_profile(side, rear):
    # Feet are slightly staggered, with broader shoulder/haunch rings above the knees.
    shift = 0.14 * side + (body_length(1.28) if rear else -0.98)
    outer = 0.69 if rear else 0.75
    shape = (
        (0.00, 0.000, 0.00, 0.280, 0.340), (0.13, 0.000, 0.015, 0.354, 0.392),
        (0.23, 0.016, 0.043, 0.341, 0.372),
        (0.36, 0.028, 0.065, 0.312, 0.322), (0.65, 0.057, 0.14 if rear else 0.070, 0.268, 0.278),
        (0.81, 0.050, 0.054 if rear else 0.026, 0.281, 0.305),
        (0.99, 0.026, -0.09 if rear else -0.015, 0.318, 0.350),
        (1.35, 0.004, -0.20 if rear else 0.010, 0.400, 0.480),
        (1.80, -0.035, -0.18 if rear else 0.080, 0.490, 0.555),
        (2.17, -0.12, -0.11 if rear else 0.099, 0.472, 0.535),
        (2.48, -0.20, -0.02 if rear else 0.155, 0.322, 0.382),
    )
    return [
        (z, side * (outer + x), shift + y,
         width * (1 + max(0, z - 0.68) * (0.081 if rear else 0.117)),
         depth * (1 + max(0, z - 0.68) * (0.073 if rear else 0.115)))
        for z, x, y, width, depth in shape
    ]


def add_legs(mesh, rng, level):
    sides = LEG_SIDES[level]
    for rear in (False, True):
        for side in (-1, 1):
            profile = select_stations(leg_profile(side, rear), LEG_STATIONS[level])

            def leg_surface(heading, downward, lift):
                return leg_point(profile, sides, heading, -downward, lift)

            rings = [
                [mesh.verts.new(leg_point(profile, sides, tau * i / sides, z)) for i in range(sides)]
                for z, *_ in profile
            ]
            cap_loft(mesh, rings, COAT, smooth=True)
            for face in {face for vertex in rings[0] for face in vertex.link_faces}:
                face.material_index = HIDE

            if level < 3:
                for direction in (-0.56, 0.0, 0.56):
                    angle = tau / 2 + direction
                    nail = leg_point(profile, sides, angle, 0.115, 0.008)
                    ellipsoid(mesh, nail, (0.083, 0.102, 0.046), NAIL,
                              outward=(sin(angle), cos(angle), 0.08), subdivisions=2 if level == 0 else 1, smooth=True)
            if level == 4:
                continue

            seam = rng.uniform(-0.30, 0.27)
            lay_clumps(mesh, rng, leg_surface, level, span=(seam, seam + tau - 0.26),
                       starts=(-1.05, -1.54, -2.04), widths=(0.68, 1.24),
                       lengths=(0.49, 0.865), flow=(-0.26, 0.25), jitter=0.113,
                       colors=(COAT, COAT, COAT, OCHRE, SHADOW), broad_width=0.91)


def add_ear(mesh, side, level):
    outline = [(0.58, -1.68, 3.36), (0.83, -1.62, 3.41), (1.01, -1.53, 3.28),
               (1.00, -1.55, 3.04), (0.88, -1.62, 2.87), (0.67, -1.76, 2.92)]
    rim = [Vector((side * x, y, z)) for x, y, z in outline]
    center = Vector((side * 0.81, -1.72, 3.15))
    if level == 4:
        fur_faces(mesh, [rim[i] for i in (0, 1, 3, 4)], center, center + Vector((0, 0.125, 0)), EAR)
        return
    outside = [mesh.verts.new(point) for point in rim]
    inside = [mesh.verts.new(point.lerp(center, 0.26)) for point in rim]
    for face in bridge_rings(mesh, outside, inside):
        face.material_index = COAT
    tip = mesh.verts.new(center)
    back = mesh.verts.new(center + Vector((0, 0.125, 0)))
    for i, vertex in enumerate(inside):
        j = (i + 1) % len(inside)
        mesh.faces.new((vertex, inside[j], tip)).material_index = EAR
        mesh.faces.new((outside[i], back, outside[j])).material_index = SHADOW


def add_eye(mesh, side, level):
    center = Vector((side * 0.625, -2.184, 3.235))
    outward = Vector((side * 0.80, -0.59, 0.07)).normalized()
    glance = Vector((-side * 0.035, -0.040, 0.006))
    across = Vector((side * 0.59, 0.80, 0.0)).normalized()
    if level == 4:
        eye = center + outward * 0.075
        up = Vector((0, 0, 0.071))
        fur_faces(mesh, (eye - across * 0.12, eye + up, eye + across * 0.12, eye - up),
                  eye + outward * 0.025, center - outward * 0.035, PUPIL)
        return
    subdivisions = 2 if level <= 1 else 1
    if level < 3:
        ellipsoid(mesh, center, (0.181, 0.105, 0.070), CREASE, outward=outward, subdivisions=subdivisions)
    ellipsoid(mesh, center + outward * 0.042, (0.136, 0.070, 0.042), SCLERA,
              outward=outward, subdivisions=subdivisions)
    iris = center + outward * 0.072 + glance
    if level < 3:
        ellipsoid(mesh, iris, (0.078, 0.062, 0.025), IRIS, outward=outward, subdivisions=subdivisions)
    ellipsoid(mesh, iris + outward * 0.019, (0.054, 0.047, 0.014), PUPIL,
              outward=outward, subdivisions=subdivisions)
    if level <= 1:
        ellipsoid(mesh, iris + outward * 0.033 + Vector((0, -0.019, 0.023)),
                  (0.019, 0.018, 0.010), SCLERA, outward=outward)
    if level == 3:
        ridge = center + outward * 0.078 + Vector((0, 0, 0.075))
        up = Vector((0, 0, 0.058))
        fur_faces(mesh, (ridge - across * 0.17 - up * 0.4, ridge + up,
                         ridge + across * 0.18 + up * 0.5, ridge - up),
                  ridge + outward * 0.036, ridge - outward * 0.065, COAT)
        return

    # A heavy brow overhangs the upper lid and rises towards the temple.
    brow = [center + across * x + outward * depth + Vector((0, 0, height))
            for x, depth, height in ((-0.19, 0.002, 0.073), (-0.068, 0.045, 0.090),
                                      (0.064, 0.045, 0.115), (0.188, -0.007, 0.123))]
    add_tube(mesh, brow, (0.045, 0.067, 0.076, 0.048), sides=8, material=COAT)


def add_head(mesh, rng, level):
    first_head_vertex = len(mesh.verts)
    profile = select_stations(HEAD, HEAD_STATIONS[level])
    sides = BODY_SIDES[level]
    add_torso(mesh, profile, lambda y, heading: body_point(profile, sides, y, heading),
              (OCHRE, COAT, COAT, COAT, COAT, SHADOW, SHADOW,
               SHADOW, SHADOW, COAT, COAT, COAT, COAT, OCHRE), sides)
    for side in (-1, 1):
        add_ear(mesh, side, level)
        add_eye(mesh, side, level)
        if level >= 3:
            continue
        for x, y, z, color in ((0.46, -1.48, 3.38, OCHRE), (0.46, -1.29, 3.30, COAT),
                               (0.42, -1.11, 3.22, COAT)):
            flowing_lock(mesh, (side * x, y, z), (side * (x + 0.10), y + 0.12, z - 0.72),
                         0.19, (side, 0, 0.17), color)
        for i, (root, tip) in enumerate((
            ((0.48, -1.38, 3.09), (0.70, -1.50, 2.01)),
            ((0.72, -1.59, 3.09), (0.91, -1.73, 2.29)),
            ((0.68, -1.79, 3.00), (0.84, -1.89, 2.20)),
            ((0.66, -1.72, 2.95), (0.76, -1.83, 2.03)),
            ((0.55, -2.10, 3.02), (0.69, -2.19, 2.32)),
            ((0.43, -2.29, 2.84), (0.51, -2.44, 2.28)),
            ((0.28, -2.42, 2.98), (0.34, -2.56, 2.46)),
        )):
            flowing_lock(mesh, (side * root[0], *root[1:]), (side * tip[0], *tip[1:]),
                         rng.uniform(0.186, 0.26), (side * 0.80, -0.60, 0.05), (COAT, OCHRE, SHADOW)[i % 3])

        flowing_lock(mesh, (side * 0.49, -2.164, 3.52), (side * 0.79, -2.075, 3.343),
                     0.22, (side * 0.76, -0.64, 0.09), COAT)
        for i in range(4):
            x = 0.14 + i * 0.17
            root = (side * (x - 0.05), -1.94 + i * 0.045, 3.83 - i * 0.079)
            tip = (side * (x + 0.034), -2.50 + i * 0.089, 3.27 + i * 0.061)
            flowing_lock(mesh, root, tip, 0.20, (side * 0.42, -0.89, 0.25), (OCHRE, RUSSET, COAT, OCHRE)[i])

    if level < 3:
        flowing_lock(mesh, (0.12, -1.83, 3.86), (-0.16, -2.51, 3.30), 0.23, (0, -0.77, 0.64), RUSSET)
    for vertex in list(mesh.verts)[first_head_vertex:]:
        vertex.co = HEAD_PLACEMENT @ vertex.co


def fit_to_head(profile, weights):
    """Move and thicken the roots of a sweep with the head, fading into its own shape."""
    centers = []
    radii = []
    for i, (x, y, z, radius) in enumerate(profile):
        weight = weights[i] if i < len(weights) else 0.0
        point = Vector((x, y, z))
        centers.append(point.lerp(HEAD_PLACEMENT @ point, weight))
        radii.append(radius * (1 + 0.14 * weight))
    return centers, radii


def sample_sweep(path, radii, steps):
    """Round the path between profile stations while preserving the radius taper."""
    padded = [path[0], *path, path[-1]]
    centers = []
    widths = []
    for i, (radius, next_radius) in enumerate(pairwise(radii)):
        before, start, end, after = padded[i:i + 4]
        arc = interpolate_bezier(start, start + (end - before) / 6,
                                 end - (after - start) / 6, end, steps + 1)
        centers.extend(arc[:-1])
        widths.extend(radius + (next_radius - radius) * j / steps for j in range(steps))
    return [*centers, path[-1]], [*widths, radii[-1]]


def add_trunk(mesh, level):
    profile = (
        (0.00, -2.27, 2.83, 0.357), (0.00, -2.53, 2.67, 0.371),
        (0.021, -2.68, 2.46, 0.342), (0.045, -2.78, 2.20, 0.316),
        (0.068, -2.84, 1.91, 0.281), (0.087, -2.89, 1.61, 0.246),
        (0.113, -2.97, 1.31, 0.216), (0.14, -3.06, 1.06, 0.186),
        (0.162, -3.15, 0.84, 0.167), (0.173, -3.23, 0.64, 0.155),
        (0.17, -3.237, 0.49, 0.147), (0.158, -3.207, 0.42, 0.133),
        (0.145, -3.176, 0.377, 0.117),
    )
    path, radii = fit_to_head(profile, (1.0, 1.0, 0.83, 0.62, 0.38, 0.15))
    root = path[0]
    path = [Vector((p.x, root.y + (p.y - root.y) * 1.08, root.z + (p.z - root.z) * 1.08)) for p in path]
    stations = TRUNK_STATIONS[level]
    steps = (3, 2, 1, 1, 1)[level]
    path, radii = sample_sweep(select_stations(path, stations),
                               [radius * 1.11 for radius in select_stations(radii, stations)], steps)
    sides = (24, 18, 14, 10, 6)[level]
    rings = add_tube(mesh, path, radii, sides=sides, material=HIDE, smooth=True)
    if level >= 3:
        return

    # Stagger the trunk folds across the front, narrowing them towards the tip.
    folds = ((2, 0, 5), (3, 0, 5), (4, 0, 4), (4, 2, 4), (5, 1, 4),
             (6, 0, 3), (7, 0, 3), (8, 1, 3), (10, 0, 2))
    for station, step, width in folds[::level + 1]:
        i = station * steps + min(step, steps - 1)
        width = max(1, round(width * sides / 24))
        center = path[i]
        front = min(range(sides), key=lambda j: rings[i][j].co.y)
        arc = [rings[i][(front + j) % sides].co.lerp(rings[i + 1][(front + j) % sides].co,
                                                      0.32 * (j / width) ** 2)
               for j in range(-width, width + 1)]
        points = [center.lerp(point, 1.005) for point in arc]
        thicknesses = [0.004] + [0.009] * (len(points) - 2) + [0.004]
        add_tube(mesh, points, thicknesses, sides=6, material=CREASE, smooth=True)

    outward = (path[-1] - path[-2]).normalized()
    for x in (-0.046, 0.046):
        position = path[-1] + Vector((x, 0, 0)) + outward * 0.005
        ellipsoid(mesh, position, (0.030, 0.040, 0.010), CREASE,
                  outward=outward, subdivisions=3 - level, smooth=True)


def add_tusks(mesh, level):
    # The heavy roots sweep out and down before lifting into broad, open curves.
    profile = (
        (0.45, -2.10, 2.53, 0.223), (0.59, -2.34, 2.32, 0.251),
        (0.81, -2.67, 2.09, 0.232), (1.05, -3.03, 1.89, 0.205),
        (1.28, -3.43, 1.81, 0.178), (1.49, -3.81, 1.84, 0.150),
        (1.64, -4.10, 1.96, 0.123), (1.74, -4.32, 2.14, 0.097),
        (1.77, -4.47, 2.34, 0.076), (1.74, -4.57, 2.54, 0.055),
        (1.66, -4.60, 2.72, 0.036), (1.56, -4.60, 2.85, 0.014),
        (1.52, -4.588, 2.90, 0.003),
    )
    for side in (-1, 1):
        mirrored = []
        for i, (x, y, z, radius) in enumerate(profile):
            asymmetry = (i / (len(profile) - 1)) ** 2 * side
            mirrored.append((side * x, y + 0.056 * asymmetry, z + 0.067 * asymmetry, radius))
        path, radii = fit_to_head(mirrored, (1.0, 0.90, 0.65, 0.37, 0.13))
        root = path[0]
        path = [Vector((p.x, root.y + (p.y - root.y) * 1.15, root.z + (p.z - root.z) * 1.04)) for p in path]
        stations = TUSK_STATIONS[level]
        path, radii = sample_sweep(select_stations(path, stations), select_stations(radii, stations),
                                  steps=(3, 2, 2, 1, 1)[level])
        add_tube(mesh, path, radii, sides=(18, 14, 10, 8, 5)[level], material=IVORY, smooth=True)


def add_tail(mesh, level):
    path = [Vector((x, body_length(y), z))
            for x, y, z in ((0, 1.92, 2.60), (-0.075, 2.16, 2.44), (-0.16, 2.31, 2.16), (-0.20, 2.38, 1.91))]
    radii = (0.125, 0.106, 0.076, 0.056)
    if level == 4:
        path, radii = select_stations(path, (0, 1, 3)), select_stations(radii, (0, 1, 3))
    path, radii = sample_sweep(path, radii, steps=2 if level <= 1 else 1)
    add_tube(mesh, path, radii, sides=(12, 8, 7, 6, 4)[level], material=COAT, smooth=True)
    if level >= 3:
        return
    for offset in (-0.073, 0.0, 0.072):
        flowing_lock(mesh, (-0.19 + offset, body_length(2.353), 2.10),
                     (-0.27 + 1.28 * offset, body_length(2.49), 1.62 + abs(offset)), 0.145, (0, 1, 0), SHADOW)


def build_mammoth(level=0) -> bpy.types.Object:
    palette = (
        ("Umber coat", "714832", 0.94), ("Ochre wool", "8E5A38", 0.95),
        ("Russet guard hairs", "A76A42", 0.93), ("Dark underwool", "503228", 0.96),
        ("Trunk and feet", "634438", 0.84), ("Skin creases", "402922", 0.88),
        ("Inner ear", "986549", 0.89), ("Toenails", "8F7564", 0.81),
        ("Ivory tusks", "DFCCA6", 0.59), ("Eye white and glint", "FFF1CE", 0.38),
        ("Amber iris", "AF6829", 0.47), ("Pupil", "201616", 0.29),
    )
    materials = [pbr_material(label, color, roughness=roughness) for label, color, roughness in palette]
    mesh = bmesh.new()
    rng = Random(42)
    try:
        add_coat(mesh, rng, level)
        add_legs(mesh, rng, level)
        add_head(mesh, rng, level)
        add_trunk(mesh, level)
        add_tusks(mesh, level)
        add_tail(mesh, level)
        if level >= 2:
            merge = {RUSSET: OCHRE, NAIL: HIDE, EAR: COAT}
            if level >= 3:
                merge.update({RUSSET: COAT, OCHRE: COAT, CREASE: HIDE, IRIS: PUPIL})
            for face in mesh.faces:
                face.material_index = merge.get(face.material_index, face.material_index)
        return mesh_object("Woolly mammoth", mesh, materials)
    finally:
        mesh.free()


if __name__ == "__main__":
    export_lods(Path(__file__), build_mammoth)
