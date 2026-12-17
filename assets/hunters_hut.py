"""Low-poly timber hunting shelter with a reed roof and a stone hearth."""

from math import cos, pi, sin, tau
from pathlib import Path
from random import Random
import sys

import bpy
import bmesh
from mathutils import Vector

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from lib.geometry import add_cylinder, add_panel, add_tube, bridge_rings, mesh_object
from lib.detail import bake_detail, edge_wear
from lib.lod import export_lods
from lib.materials import pbr_material


EAVE = 1.76
RIDGE = 2.69
ROOF_DEPTH = 1.66
FIREPIT_POSITION = (0.86, -2.63, 0.0)


def timber(mesh, rng, start, end, radius, material=0, *, planted=False, level=0):
    """Give each pole a slight bow, taper and a contrasting cut end."""
    middle = Vector(start).lerp(Vector(end), 0.53)
    middle.x += rng.uniform(-0.019, 0.019)
    middle.y += rng.uniform(-0.019, 0.019)
    points = (start, middle, end) if level == 0 else (start, end)
    radii = (radius, radius * 0.94, radius * 0.77) if level == 0 else (radius, radius * 0.77)
    sides = {0: 7, 2: 5, 3: 5, 4: 4}[level]
    phase = rng.uniform(0, tau)
    if level == 0:
        rings = add_tube(mesh, points, radii, sides=sides, material=material,
                         start_material=2, end_material=2, phase=phase)
    else:
        rings = add_cylinder(mesh, start, end, radius, material, end_radius=radii[-1],
                             sides=sides, start_material=2, end_material=2, phase=phase)
    if planted:
        for vertex in rings[0]:
            vertex.co.z = 0.0


def lashing(mesh, x, y, z, radius, *, turns=4, level=0):
    """Bind a joint with one continuous wrap and two tucked rope ends."""
    if level >= 3:
        half_height = 0.0115 * turns
        add_cylinder(mesh, (x, y, z - half_height), (x, y, z + half_height), radius, 3,
                     sides=6 if level == 3 else 4)
        return
    steps = 9 if level == 0 else 6
    turns = turns if level == 0 else 2
    segments = turns * steps
    pitch = 0.023
    centers = [
        (x + radius * cos(tau * i / steps),
         y + 0.90 * radius * sin(tau * i / steps),
         z + pitch * (i / steps - turns / 2))
        for i in range(segments + 1)
    ]
    add_tube(mesh, centers, [0.012] * len(centers), sides=4, material=3)
    if level != 0:
        return

    knot_y = y - 0.89 * radius
    for side in (-1, 1):
        tail = (
            (x - side * 0.032, knot_y + 0.008, z + 0.034),
            (x + side * 0.008, knot_y - 0.014, z + 0.002),
            (x + side * 0.028, knot_y - 0.004, z - 0.041),
            (x + side * 0.049, knot_y + 0.002, z - 0.067 - 0.013 * side),
        )
        add_tube(mesh, tail, (0.012, 0.015, 0.011, 0.008), sides=4, material=3)


def add_board_wall(mesh, y, left, right, count):
    """Give distant end walls flat, individually coloured split-timber panels."""
    for i in range(count):
        a = left + (right - left) * i / count
        b = left + (right - left) * (i + 1) / count
        outline = [(a, y, 0), (b, y, 0), (b, y, 2.58 - 1.23 * abs(b)), (a, y, 2.58 - 1.23 * abs(a))]
        add_panel(mesh, outline, (0, 0.12, 0), (0, 4, 1)[i % 3])


def add_frame(mesh, rng, level):
    def pole(start, end, radius, material=0, *, planted=False):
        timber(mesh, rng, start, end, radius, material, planted=planted, level=level)

    # The front pair crosses above the roof, and the rear pair sits under the ridge.
    for y, tip, height, binding in ((-1.77, 0.135, 2.77, 2.59), (1.44, 0.055, 2.56, 2.46)):
        for side in (-1, 1):
            pole_y = y + 0.065 * side
            pole((side * 1.97, pole_y, 0.0), (-side * tip, pole_y, height), 0.104, planted=True)
        if level < 4 or y < 0:
            lashing(mesh, 0.0, y, binding, 0.133, turns=5, level=level)

    pole((0.0, -1.96, 2.58), (-0.022, 1.84, 2.60), 0.103)
    if level < 4:
        for side in (-1, 1):
            for x, z in ((1.50, 0.85), (0.80, 1.73)):
                pole((side * x, -1.83, z), (side * (x - 0.025), 1.55, z - 0.025), 0.072)

    front = -1.82
    pole((-1.03, front, 1.71), (1.09, front + 0.045, 1.68), 0.078)
    for side in (-1, 1):
        pole((side * 0.69, front + 0.04, 0.0), (side * 0.59, front + 0.045, 1.85), 0.082, 1, planted=True)
        lashing(mesh, side * 0.60, front + 0.02, 1.69, 0.105, level=level)
        if level < 4:
            lashing(mesh, side * 1.42, -1.75, 0.75, 0.117, turns=3, level=level)

    if level >= 3:
        add_board_wall(mesh, 1.31, -1.68, 1.68, 10 if level == 3 else 4)
        add_board_wall(mesh, -1.61, -1.69, -0.75, 4 if level == 3 else 2)
        add_board_wall(mesh, -1.61, 0.75, 1.69, 4 if level == 3 else 2)
        count = 5 if level == 3 else 1
        for side in (-1, 1):
            for i in range(count):
                a, b = (-1.56 + 2.88 * j / count for j in (i, i + 1))
                x = side * 1.67
                outline = [(x, a, 0), (x, b, 0), (x - side * 0.12, b, 0.78), (x - side * 0.12, a, 0.78)]
                add_panel(mesh, outline, (-side * 0.14, 0, 0), (0, 1, 4)[i % 3])
            if level == 3:
                pole((side * 1.641, -1.64, 0.36), (side * 1.634, 1.44, 0.34), 0.055)
        return

    # Split poles close the rear and flank the open doorway.
    for y, positions in (
        (1.37, [-1.64 + i * 0.164 for i in range(21)]),
        (-1.61, [side * x for side in (-1, 1) for x in (0.82, 0.99, 1.16, 1.33, 1.50, 1.66)]),
    ):
        for x in positions:
            height = 2.58 - 1.23 * abs(x) + rng.uniform(-0.045, 0.035)
            pole((x, y, 0.0), (x * 0.98, y + rng.uniform(-0.055, 0.055), height),
                 rng.uniform(0.097, 0.116), rng.choice((0, 0, 1, 4)), planted=True)

    for side in (-1, 1):
        x = side * 1.62
        for i in range(13):
            y = -1.48 + i * 0.224
            pole((x, y, 0.0), (x - side * 0.12, y + rng.uniform(-0.055, 0.055), rng.uniform(0.74, 0.89)),
                 rng.uniform(0.102, 0.121), rng.choice((0, 1, 4)), planted=True)
        pole((x + side * 0.021, -1.64, 0.36), (x + side * 0.014, 1.44, 0.34), 0.055)


def roof_vertex(run, y, lift):
    slope = abs(run)
    return (EAVE * run, y, RIDGE - 2.10 * slope + 0.105 * sin(pi * slope) + lift)


def thatch_patch(mesh, outline, *, lift, depth, color, center=None, crown=0.0, rim=None):
    """Build a solid thatch mat, with an optional raised centre on the face."""
    top = [mesh.verts.new(roof_vertex(run, y, lift)) for run, y in outline]
    bottom = [mesh.verts.new(roof_vertex(run, y, lift - depth)) for run, y in outline]
    rim = color if rim is None else rim
    mesh.faces.new(bottom[::-1]).material_index = rim
    if center is None:
        mesh.faces.new(top).material_index = color
    else:
        face_center = mesh.verts.new(roof_vertex(*center, lift + crown))
        for i, vertex in enumerate(top):
            mesh.faces.new((vertex, top[(i + 1) % len(top)], face_center)).material_index = color
    for face in bridge_rings(mesh, bottom, top):
        face.material_index = rim


def add_coarse_thatch(mesh, rng, level):
    """Keep the pitched outline with broad mats and fewer reed tips."""
    courses = ((0.012, 0.31), (0.25, 0.56), (0.49, 0.81), (0.74, 1.044)) if level == 3 else (
        (0.012, 0.40), (0.33, 0.75), (0.68, 1.044),
    )
    depth = ROOF_DEPTH + 0.018
    for side in (-1, 1):
        for row, (head, tip) in enumerate(courses):
            if level == 3:
                # Stagger the joins and vary the tips to retain the bundled-reed silhouette.
                offset = 0.16 if row % 2 else -0.16
                cuts = (-depth, -depth / 3 + offset, depth / 3 + offset, depth)
                offsets = (0.0, -0.027, 0.018, -0.021, 0.008)
            else:
                cuts = (-depth, depth)
                offsets = (0.0, 0.0, 0.0)
            for column, (left, right) in enumerate(zip(cuts[:-1], cuts[1:], strict=True)):
                fringe = [
                    (side * (tip + notch + rng.uniform(-0.009, 0.010)), left + (right - left) * i / (len(offsets) - 1))
                    for i, notch in enumerate(offsets)
                ]
                outline = [(side * head, left), *fringe, (side * head, right)]
                thatch_patch(mesh, outline, lift=0.10 - row * 0.025, depth=0.084,
                             color=2 + (row + column) % 2, rim=1)

    ridge = [(-0.125, -depth), (0, -depth), (0.127, -depth),
             (0.134, depth), (0, depth), (-0.122, depth)]
    thatch_patch(mesh, ridge, center=(0, 0), lift=0.155, depth=0.126, crown=0.017, color=3, rim=1)


def add_thatch(mesh, rng, level):
    if level >= 3:
        add_coarse_thatch(mesh, rng, level)
        return
    courses = ((0.022, 0.26), (0.205, 0.46), (0.395, 0.665), (0.600, 0.858), (0.789, 1.036))
    for side in (-1, 1):
        # A dark lining closes the underside between the irregular reed bundles.
        bounds = (-ROOF_DEPTH + 0.055, ROOF_DEPTH - 0.055)
        lining = [(side * run, y) for y in bounds for run in (0.007, 0.32, 0.66, 0.995)]
        lining[4:] = reversed(lining[4:])
        thatch_patch(mesh, lining, center=(side * 0.5, 0.0), lift=-0.032, depth=0.087, color=0)

        for row, (start, end) in enumerate(courses):
            count = (11 if level == 0 else 7) + row % 2
            width = 2 * ROOF_DEPTH / count
            for column in range(count):
                y = -ROOF_DEPTH + width * (column + 0.5) + rng.uniform(-0.021, 0.021)
                head = start + rng.uniform(-0.015, 0.015)
                tip = end + rng.uniform(-0.023, 0.020)
                lift = 0.104 - row * 0.022 + rng.uniform(-0.012, 0.012)
                edge = (  # Offsets across each bundle, with uneven cut reed tips at the eave.
                    (head, -0.53), (tip - 0.038, -0.56), (tip + 0.012, -0.33),
                    (tip - 0.024, -0.17), (tip, 0.090), (tip - 0.019, 0.22),
                    (tip + 0.006, 0.42), (tip - 0.035, 0.56), (head + 0.013, 0.50),
                )
                outline = [(side * run, y + across * width) for run, across in edge]
                center = (side * (head + 0.52 * (tip - head)), y)
                color = rng.choice((1, 1, 2, 2, 3))
                thatch_patch(mesh, outline, center=center, lift=lift, depth=0.063,
                             crown=0.021, color=color, rim=1)

                # Individual reeds are in the bake. Keep the staggered bundle tips.

    # A folded row of bundles closes the ridge and follows its slight waviness.
    count = 15 if level == 0 else 11
    for i in range(count):
        y = -ROOF_DEPTH + (i + 0.5) * (2 * ROOF_DEPTH / count)
        width = rng.uniform(0.116, 0.137) * 15 / count
        left = rng.uniform(0.098, 0.137)
        right = rng.uniform(0.105, 0.141)
        cap = [(-left, y - width), (0, y - width - 0.025), (right, y - width + 0.012),
               (right * 0.94, y + width), (0, y + width + 0.02), (-left * 0.87, y + width)]
        thatch_patch(mesh, cap, center=(0, y), lift=rng.uniform(0.137, 0.157), depth=0.132,
                     crown=0.017, color=rng.choice((2, 3, 3)), rim=1)


def rock(mesh, rng, x, y, z, width, length, height, heading, color, top=None, *, level=0):
    """Create a chipped stone from three irregular, bevelled rings."""
    c, s = cos(heading), sin(heading)
    samples = [(tau * i / 7, rng.uniform(0.86, 1.15)) for i in range(7)]
    selected = {0: range(7), 2: (0, 1, 3, 4, 6), 3: (0, 1, 3, 4, 6), 4: (0, 2, 4, 6)}[level]
    rings = []
    for scale, elevation, skew in ((0.73, 0.0, 0.0), (1.0, 0.39, -0.04), (0.67, 0.83, 0.11)):
        points = []
        for angle, variation in samples:
            u = width * (scale * variation * cos(angle) + skew)
            v = length * scale * variation * sin(angle)
            dz = height * rng.uniform(-0.17, 0.17) if elevation else 0.0
            points.append((x + c * u - s * v, y + s * u + c * v, z + height * elevation + dz))
        if level < 3 or scale != 1.0:
            rings.append([mesh.verts.new(points[i]) for i in selected])

    mesh.faces.new(rings[0][::-1]).material_index = color
    peak = mesh.verts.new((x + 0.13 * width, y - 0.12 * length, z + height))
    for i, vertex in enumerate(rings[-1]):
        mesh.faces.new((vertex, rings[-1][(i + 1) % len(selected)], peak)).material_index = color if top is None else top
    for first, second in zip(rings[:-1], rings[1:], strict=True):
        for face in bridge_rings(mesh, first, second):
            face.material_index = color


def add_firepit(mesh, rng, level):
    rock(mesh, rng, 0.0, 0.0, 0.0, 0.38, 0.38, 0.041, 0, 2, level=level)
    for i in range(11):
        angle = tau * (i + rng.uniform(-0.12, 0.12)) / 11
        radius = rng.uniform(0.368, 0.408)
        rock(mesh, rng, radius * cos(angle), radius * sin(angle), 0.0,
             rng.uniform(0.132, 0.163), rng.uniform(0.128, 0.163), rng.uniform(0.145, 0.245),
             angle + rng.uniform(-0.24, 0.24), rng.choice((0, 0, 1)), top=1, level=level)

    logs = (
        ((-0.21, -0.14, 0.074), (0.22, 0.14, 0.055)),
        ((-0.15, 0.20, 0.053), (0.17, -0.13, 0.117)),
        ((-0.23, 0.02, 0.059), (0.12, -0.20, 0.076)),
    )
    for start, end in (logs if level < 4 else logs[:2]):
        add_cylinder(mesh, start, end, 0.043, 3, end_radius=0.033,
                     sides=6 if level < 3 else 4, start_material=2, end_material=2)
    embers = ((-0.11, 0.05), (-0.031, -0.078), (0.084, 0.035), (0.136, 0.104), (0.03, 0.139))
    for x, y in (embers if level == 0 else embers[::2] if level == 2 else ()):
        rock(mesh, rng, x, y, 0.038, 0.028, 0.024, rng.uniform(0.022, 0.040), rng.uniform(0, tau), 4, level=level)


def build_part(name, builder, palette, seed, level, wear=None) -> bpy.types.Object:
    materials = [pbr_material(label, hex_color, roughness=roughness, surface=surface,
                              wear_color="D3A679" if surface in ("oak", "bark") else None)
                 for label, hex_color, roughness, surface in palette]
    mesh = bmesh.new()
    try:
        builder(mesh, Random(seed), level)
        if builder is add_thatch:
            # Run the stalks from ridge to eave on both sides of the roof.
            mesh.normal_update()
            uv = mesh.loops.layers.uv.new("UVMap")
            for face in mesh.faces:
                if abs(face.normal.z) < .3:
                    continue
                for loop in face.loops:
                    x, y, z = loop.vert.co
                    loop[uv].uv = (y, -abs(x) * (1 + (2.1/EAVE)**2)**.5)
        obj = mesh_object(name, mesh, materials, recalculate_normals=True)
        if wear is not None and level == 0:
            # Select cut ends, never the long facets around each pole.
            tips = [e for e in mesh.edges if any(f.material_index == 2 for f in e.link_faces)]
            wear[obj] = edge_wear(mesh, tips, .04, strength=.24, variation=.85)
        return obj
    finally:
        mesh.free()


def build_hut(level=0):
    wear = {}
    frame = build_part("Timber frame and lashings", add_frame, (
        ("Weathered bark", "76513A", 0.91, "bark"), ("Split timber", "986B43", 0.87, "oak"),
        ("Cut ends", "B28B60", 0.92, None), ("Flax lashings", "C5A772", 0.90, None),
        ("Dark timber", "5A3C2B", 0.95, "oak"),
    ), seed=21, level=level, wear=wear)
    roof = build_part("Layered reed thatch", add_thatch, (
        ("Reed lining", "75613F", 0.98, "reed"), ("Brown reeds", "A7753E", 0.93, "reed"),
        ("Dry reeds", "BC8947", 0.92, "reed"), ("Golden reeds", "C99C59", 0.90, "reed"),
        ("Straw tips", "DCB575", 0.92, "reed"),
    ), seed=62, level=level)
    hearth = build_part("Stone firepit", add_firepit, (
        ("Basalt", "686763", 0.94, "stone"), ("Weathered stone", "8D8880", 0.93, "stone"),
        ("Ash", "474039", 0.98, None), ("Charred wood", "302722", 0.97, None),
        ("Embers", "C3582C", 0.89, None),
    ), seed=126, level=level)
    hearth.location = FIREPIT_POSITION
    bake_detail([frame, roof, hearth], .36, samples=16, strength=.42, wear=wear)


if __name__ == "__main__":
    export_lods(Path(__file__), build_hut, levels=(0, 2, 3, 4))
