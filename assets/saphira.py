"""Saphira Brightscales, a young sapphire dragon poised to take flight."""

from itertools import pairwise
from math import cos, pi, sin, tau
from pathlib import Path
from random import Random
import sys

import bpy
import bmesh
from mathutils import Vector
from mathutils.geometry import interpolate_bezier

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from lib.geometry import (
    add_ellipsoid, add_lathe, add_loft, add_tube, close_loft, mesh_object,
    polygon_direction, sample_profile,
)
from lib.detail import bake_detail
from lib.lod import export_lods
from lib.materials import pbr_material
from lib.transforms import mirror_geometry


# Y, lateral offset, half-width, belly and dorsal heights. She faces -Y.
BODY = (
    (-5.32, 0, .30, 3.96, 4.68), (-5.00, 0, .44, 3.78, 4.77),
    (-4.55, 0, .48, 3.33, 4.69), (-4.12, 0, .51, 2.94, 4.51),
    (-3.55, 0, .56, 2.55, 4.10), (-2.95, 0, .63, 2.18, 3.76),
    (-2.32, 0, .81, 1.71, 3.57), (-1.64, 0, 1.01, 1.39, 3.64),
    (-.90, 0, 1.07, 1.35, 3.70), (0, 0, 1.00, 1.44, 3.45),
    (.88, 0, .97, 1.52, 3.20), (1.64, 0, 1.01, 1.50, 3.07),
    (2.29, 0, .83, 1.56, 2.83), (2.87, .025, .65, 1.61, 2.63),
    (3.58, .12, .51, 1.43, 2.27), (4.45, .31, .39, 1.11, 1.79),
    (5.44, .62, .30, .78, 1.32), (6.45, 1.02, .23, .54, .97),
    (7.48, 1.46, .18, .44, .76), (8.43, 1.68, .12, .46, .68),
    (9.20, 1.66, .078, .57, .71), (9.83, 1.38, .042, .71, .79),
    (10.42, .90, .009, .88, .90),
)
SKULL = (
    (-6.72, 0, .026, 4.25, 4.30), (-6.61, 0, .25, 4.18, 4.48),
    (-6.31, 0, .31, 4.17, 4.51), (-5.98, 0, .34, 4.18, 4.59),
    (-5.68, 0, .45, 4.14, 4.76), (-5.35, 0, .57, 4.13, 4.92),
    (-5.04, 0, .54, 4.13, 4.91), (-4.82, 0, .41, 4.17, 4.78),
    (-4.72, 0, .23, 4.26, 4.67),
)
JAW = (
    (-6.68, 0, .10, 4.11, 4.22), (-6.52, 0, .235, 4.00, 4.19),
    (-6.12, 0, .29, 3.93, 4.16), (-5.75, 0, .34, 3.89, 4.15),
    (-5.38, 0, .47, 3.91, 4.21), (-5.06, 0, .46, 4.01, 4.26),
    (-4.85, 0, .24, 4.17, 4.30),
)

# Z, centre X/Y and half-width/depth. Feet are on Z=0 in every export.
FORELEG = (
    (0, .86, -2.00, .23, .34), (.14, .87, -1.98, .33, .49),
    (.31, .88, -1.88, .31, .44), (.53, .91, -1.69, .21, .28),
    (1.02, .97, -1.50, .22, .25), (1.47, 1.02, -1.36, .30, .31),
    (1.90, .98, -1.53, .39, .45), (2.33, .81, -1.65, .47, .53),
    (2.74, .61, -1.63, .40, .51), (3.02, .47, -1.57, .26, .38),
)
HINDLEG = (
    (0, 1.02, 1.74, .26, .36), (.15, 1.02, 1.78, .36, .50),
    (.33, 1.05, 1.92, .33, .43), (.66, 1.11, 2.36, .23, .29),
    (.96, 1.17, 2.38, .27, .31), (1.32, 1.24, 2.04, .35, .41),
    (1.71, 1.25, 1.61, .49, .59), (2.08, 1.09, 1.53, .56, .70),
    (2.52, .88, 1.70, .51, .68), (2.84, .65, 1.75, .36, .51),
    (3.00, .51, 1.73, .23, .34),
)
BODY_SECTIONS = {
    0: range(len(BODY)), 2: (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 22),
    3: (0, 1, 3, 5, 7, 8, 10, 11, 13, 15, 17, 18, 20, 22),
    4: (0, 1, 3, 5, 7, 8, 11, 13, 15, 17, 18, 20, 22),
}
BODY_SIDES = {0: 40, 2: 20, 3: 12, 4: 6}
DETAIL_SIDES = {0: 9, 2: 6, 3: 5, 4: 3}

SAPPHIRE, DORSAL, AZURE, THROAT, SCALE_LIGHT, SCALE_DARK, MEMBRANE, WEB_EDGE, BONE, CREASE, IRIS, GLINT = range(12)


def make_materials():
    return (
        pbr_material("Sapphire scales", surface="scales", color="12459C", metallic=.13, roughness=.46),
        pbr_material("Deep blue dorsal scales", surface="scales", color="102F71", metallic=.15, roughness=.45),
        pbr_material("Azure flank scales", surface="scales", color="1B5BA9", metallic=.14, roughness=.44),
        pbr_material("Pale blue throat", surface="scales", color="3979B1", metallic=.08, roughness=.52),
        pbr_material("Brilliant scale facets", "2172C1", metallic=.24, roughness=.37),
        pbr_material("Indigo scale facets", "16387D", metallic=.16, roughness=.43),
        pbr_material("Blue wing membrane", "4B82C5", roughness=.48, opacity=.88, double_sided=True, surface="membrane"),
        pbr_material("Blue wing margin", "3769A7", roughness=.49, opacity=.91, double_sided=True, surface="membrane"),
        pbr_material("Polished ivory", "E3D8BE", roughness=.34),
        pbr_material("Mouth, nostrils and pupils", "111D39", roughness=.42),
        pbr_material("Ice-blue irises", "76D8F5", metallic=.14, roughness=.24),
        pbr_material("Eye catchlight", "C6F5FF", roughness=.22),
    )


def section_point(section, heading, sides, lift=0):
    y, cx, width, low, high = section
    up, across = polygon_direction(heading, sides)
    return Vector((cx + across * (width + lift), y,
                   (low + high) / 2 + up * ((high - low) / 2 + lift)))


def add_lengthwise_loft(mesh, profile, sides, colors):
    # From dorsal to +X and then ventral, CCW looking towards -Y.
    rings = [
        [mesh.verts.new(section_point(section, tau * i / sides, sides)) for i in range(sides)]
        for section in profile
    ]
    _, walls, _ = close_loft(mesh, rings, colors[1], smooth=True)
    for row in walls:
        for i, face in enumerate(row):
            up = cos(tau * (i + .5) / sides)
            face.material_index = colors[0] if up > .65 else colors[2] if up < -.51 else colors[1]


def sweep(mesh, points, radii, sides, material=SAPPHIRE):
    add_tube(mesh, points, radii, sides=sides, material=material, smooth=True)


def curved_point(mesh, root, tip, radius, sides, material=BONE, *, curve=None):
    root, tip = Vector(root), Vector(tip)
    if sides == 3 or curve is None:
        axis = tip - root
        add_lathe(mesh, ((0, radius), (axis.length, 0)), material, origin=root, axis=axis, sides=sides)
    else:
        bend = root.lerp(tip, .52) + Vector(curve)
        sweep(mesh, (root, bend, tip), (radius, .55 * radius, .025 * radius), sides, material)


# (Longitudinal step, angular step, embossing) for an overlapping shield scale.
SCALE_RIM = (
    (-.50, -.24, -.20), (-.18, -.53, .04), (.24, -.43, .16),
    (.68, 0, .24), (.24, .43, .16), (-.18, .53, .04),
)


def add_scale(mesh, sample, at, heading, length, width, rise, color):
    rim = [
        mesh.verts.new(sample(at + down * length, heading + across * width, lift * rise))
        for down, across, lift in SCALE_RIM
    ]
    crown = mesh.verts.new(sample(at + length * .10, heading, rise))
    underside = mesh.verts.new(sample(at, heading, -.32 * rise))
    for a, b in pairwise((*rim, rim[0])):
        mesh.faces.new((a, crown, b)).material_index = color
        mesh.faces.new((a, b, underside)).material_index = color


def add_scales(mesh, profile, sides, level, *, head=False):
    rng = Random(158 if head else 962)
    start, end = (-6.47, -4.99) if head else (-4.92, 8.73)
    at = start
    row = 0

    def sample(y, heading, lift):
        return section_point((y, *sample_profile(profile, y)), heading, sides, lift)

    while at < end:
        _, width, low, high = sample_profile(profile, at)
        step = max(.105, .195 * width) if head else max(.15, .237 * width)
        # Preserve large armour plates along the crest. The tile fills the flanks.
        step *= (1 if head else 1.23) if level == 0 else 2.60
        count = max(8, round(tau * (width + (high - low) / 2) / (2.15 * step)))
        ring_step = tau / count

        for column in range(count):
            angle = (column + .5 * (row % 2)) * ring_step
            if cos(angle) < (-.58 if head else .32) or (head and cos(angle) < .36 and -5.79 < at < -5.02):
                continue
            angle += rng.uniform(-.08, .08) * ring_step
            up = cos(angle)
            colors = (DORSAL, DORSAL, SCALE_DARK, SAPPHIRE) if up > .68 else (
                SAPPHIRE, SAPPHIRE, AZURE, AZURE, SCALE_LIGHT, SCALE_DARK
            )
            relief = .72 if up < -.18 or level == 2 else 1
            add_scale(mesh, sample, at, angle, step * rng.uniform(.85, 1.15),
                      ring_step * rng.uniform(.92, 1.07), relief * step * rng.uniform(.065, .13),
                      rng.choice(colors))
        row += 1
        at += step
    if not head and level == 0:
        for i in range(13):
            y = -4.70 + i * .245
            add_scale(mesh, sample, y, pi, .256, 1.16, .036, THROAT)


def add_leg_scales(mesh, profile, sides):
    rng = Random(264)

    def sample(z, heading, lift):
        x, y, width, depth = sample_profile(profile, z)
        across, forward = polygon_direction(heading, sides)
        return Vector((x + across * (width + lift), y + forward * (depth + lift), z))

    for row in (7, 8, 9, 10, 11):
        height = .37 + row * .169
        _, _, width, depth = sample_profile(profile, height)
        count = max(10, round(tau * (width + depth) / .32))
        step = tau / count
        for col in range(count):
            heading = (col + .5 * (row % 2)) * step
            if cos(heading) >= -.31:
                add_scale(mesh, sample, height, heading, .174, step, .022,
                          rng.choice((SAPPHIRE, SAPPHIRE, AZURE, SCALE_DARK)))


def add_dorsal_spines(mesh, profile, level):
    stations = (-4.69, -4.29, -3.84, -3.35, -2.80, -1.55, -.98, -.40, .19, .80, 1.39,
                1.99, 2.60, 3.23, 3.86, 4.49, 5.14, 5.78, 6.42, 7.08, 7.75, 8.40,
                9.03, 9.55, 10.02)
    for y in stations[::2 if level == 4 else 1]:
        x, width, _, high = sample_profile(profile, y)
        height = .60 * width + .065
        # The shoulder hollow leaves a wider gap in the row of spines.
        curved_point(mesh, (x, y, high - .08 * width), (x, y + .49 * height, high + height),
                     .20 * width, DETAIL_SIDES[level],
                     curve=(0, -.075 * width, .06 * width) if level <= 2 else None)


def add_head_side(mesh, level):
    sides = DETAIL_SIDES[level]
    curved_point(mesh, (.24, -6.30, 4.24), (.31, -6.21, 3.90), .082, sides,
                 curve=(.033, -.051, -.016))
    curved_point(mesh, (.38, -5.03, 4.72), (.65, -4.20, 5.48), .18, sides,
                 curve=(.055, .04, .085))
    curved_point(mesh, (.43, -5.14, 4.35), (.84, -4.58, 4.48), .135, sides, DORSAL,
                 curve=(.11, -.054, .03))

    eye = Vector((.350 if level == 4 else .417, -5.68, 4.55))
    outward = Vector((.89, -.41, .13)).normalized()
    subdivisions = {0: 3, 2: 2, 3: 1, 4: 1}[level]
    if level < 4:
        add_ellipsoid(mesh, eye, (.233, .130, .10), CREASE, axis=outward, up_hint=(0, 0, 1),
                      subdivisions=subdivisions, smooth=True)
    add_ellipsoid(mesh, eye + outward * .074, (.164, .090, .058), IRIS, axis=outward,
                  up_hint=(0, 0, 1), subdivisions=2 if level <= 2 else 1, smooth=True)
    add_ellipsoid(mesh, eye + outward * .130, (.030, .080, .017), CREASE, axis=outward,
                  up_hint=(0, 0, 1), subdivisions=1, smooth=True)
    if level < 4:
        sweep(mesh, ((.320, -5.92, 4.57), (.443, -5.73, 4.65), (.510, -5.49, 4.69),
                     (.485, -5.24, 4.68)), (.038, .065, .088, .042), sides)
        add_ellipsoid(mesh, (.228, -6.47, 4.431), (.083, .039, .024), CREASE,
                      axis=(.72, -.33, .61), up_hint=(0, 0, 1),
                      subdivisions=2 if level <= 2 else 1, smooth=True)
    if level <= 2:
        add_ellipsoid(mesh, eye + outward * .141 + Vector((0, -.025, .038)),
                      (.026, .023, .011), GLINT, axis=outward, subdivisions=1, smooth=True)
        curved_point(mesh, (.46, -5.27, 4.26), (.72, -4.77, 4.19), .094, sides, SAPPHIRE)
        curved_point(mesh, (.28, -5.32, 4.84), (.35, -4.95, 5.08), .086, sides)
        for y, x in ((-6.00, .32), (-5.85, .35), (-5.70, .39)):
            curved_point(mesh, (x, y, 4.205), (x + .014, y + .05, 4.07), .034, sides)


def add_head(mesh, level):
    sides = {0: 32, 2: 16, 3: 10, 4: 6}[level]
    skull = SKULL if level < 3 else SKULL[0:2] + SKULL[3:7] + SKULL[-1:]
    jaw = JAW if level < 3 else JAW[::2]
    add_lengthwise_loft(mesh, skull, sides, (DORSAL, SAPPHIRE, SAPPHIRE))
    add_lengthwise_loft(mesh, jaw, sides, (CREASE, AZURE, THROAT))
    if level < 4:
        mouth = tuple((y, cx, width * .91, high - .04, high + .095) for y, cx, width, _, high in jaw)
        add_lengthwise_loft(mesh, mouth, sides, (CREASE,) * 3)
    if level == 0:
        add_scales(mesh, skull, sides, level, head=True)


def add_feet_and_legs(mesh, level):
    sides = {0: 20, 2: 12, 3: 8, 4: 5}[level]
    for profile in (FORELEG, HINDLEG):
        if level == 4:
            indices = (0, 1, 3, 6, 8, 10) if profile is HINDLEG else (0, 1, 4, 7, 9)
        elif level == 3:
            indices = (0, 1, 3, 5, 7, 9, 10) if profile is HINDLEG else (0, 1, 3, 4, 6, 7, 9)
        else:
            indices = range(len(profile))
        sections = tuple(profile[i] for i in indices)
        add_loft(mesh, sections, sides, SAPPHIRE, smooth=True)
        if level == 0:
            add_leg_scales(mesh, sections, sides)
        _, x, y, width, depth = profile[1]
        toes = (-1.0, 0, 1.0) if level < 4 else (-.65, .65)
        for toe in toes:
            root = (x + toe * width * .68, y - depth * .62, .16)
            end = (root[0] + toe * .10, y - depth - .34 + .10 * abs(toe), .033)
            curved_point(mesh, root, end, .107, DETAIL_SIDES[level], curve=(0, -.02, .06))
            if level <= 2:
                add_ellipsoid(mesh, (root[0], root[1] + .01, .17), (.116, .155, .115), AZURE,
                              subdivisions=2 if level == 0 else 1, smooth=True)


WING_SHOULDER = (.62, -1.58, 2.89)
WING_ELBOW = (2.32, -.96, 4.41)
WING_WRIST = (4.55, -2.11, 5.72)
# Each digit has a tip, two Bezier handles, and a radius at the wrist.
WING_DIGITS = (
    ((9.47, -.51, 5.91), (5.95, -2.31, 6.10), (8.27, -1.70, 6.09), .160),
    ((9.02, 1.80, 5.06), (5.84, -1.72, 5.82), (7.96, .72, 5.61), .136),
    ((7.19, 3.01, 4.10), (5.24, -.93, 5.49), (6.76, 1.89, 4.74), .120),
    ((4.99, 3.69, 3.34), (4.63, -.35, 5.42), (5.20, 2.40, 3.92), .103),
    ((2.75, 3.46, 2.69), (4.33, -.29, 5.44), (3.50, 2.02, 3.13), .092),
    ((.76, 1.77, 2.40), (3.75, -.80, 5.24), (2.04, .39, 3.00), .080),
)
WING_RESOLUTION = {0: (12, 10), 2: (6, 6), 3: (4, 4), 4: (2, 3)}


def add_wing_patch(mesh, wrist, left, right, span_samples, hollow):
    """Share digit edges and scallop the free edge toward the wrist."""
    previous = None
    for k, (a, b) in enumerate(zip(left, right, strict=True), 1):
        reach = k / len(left)
        row = [a]
        for i in range(1, span_samples):
            across = i / span_samples
            bow = sin(pi * across)
            point = a.co.lerp(b.co, across)
            point += (wrist.co - point) * (hollow * bow * reach ** 4)
            point.z += .115 * bow * sin(pi * reach)
            row.append(mesh.verts.new(point))
        row.append(b)
        for i in range(span_samples):
            points = (wrist, row[i], row[i + 1]) if previous is None else (
                previous[i], row[i], row[i + 1], previous[i + 1]
            )
            face = mesh.faces.new(points)
            face.material_index = WEB_EDGE if k == len(left) and span_samples > 3 else MEMBRANE
            face.smooth = True
        previous = row


def add_wing(mesh, level):
    length_samples, span_samples = WING_RESOLUTION[level]
    sides = DETAIL_SIDES[level]
    wrist = mesh.verts.new(WING_WRIST)
    digits = []
    for tip, first_handle, second_handle, width in WING_DIGITS:
        points = interpolate_bezier(Vector(WING_WRIST), Vector(first_handle),
                                    Vector(second_handle), Vector(tip), length_samples + 1)
        digits.append([mesh.verts.new(point) for point in points[1:]])
        # The same sampled curves locate the ribs and the seams of the membrane.
        radii = tuple(width * (1 - .95 * (i / length_samples) ** .72) for i in range(len(points)))
        sweep(mesh, points, radii, sides)
    for i, (left, right) in enumerate(pairwise(digits)):
        add_wing_patch(mesh, wrist, left, right, span_samples, (.12, .18, .19, .17, .08)[i])

    arm_radii = (.35, .28, .235, .18)
    arm = (WING_SHOULDER, (1.44, -1.22, 3.68), WING_ELBOW, WING_WRIST)
    if level == 4:
        arm, arm_radii = arm[::2] + (arm[-1],), arm_radii[::2] + (arm_radii[-1],)
    sweep(mesh, arm, arm_radii, sides, DORSAL)
    # The inner web meets the arm at the elbow and the flank along its lower edge.
    arm_edge = []
    for k in range(1, length_samples + 1):
        reach = k / length_samples
        if reach <= .50:
            point = Vector(WING_WRIST).lerp(Vector(WING_ELBOW), reach * 2)
        else:
            point = Vector(WING_ELBOW).lerp(Vector(WING_SHOULDER), (reach - .50) * 2)
        arm_edge.append(mesh.verts.new(point))
    add_wing_patch(mesh, wrist, digits[-1], arm_edge, span_samples, 0)

    curved_point(mesh, WING_WRIST, (4.57, -2.62, 6.10), .135, sides, curve=(0, -.035, .05))
    outer_talons = {0: range(5), 2: range(5), 3: (0, 1, 3), 4: (0,)}
    for i in outer_talons[level]:
        x, y, z = WING_DIGITS[i][0]
        curved_point(mesh, (x - .07, y - .035, z), (x + .18, y + .10, z - .085),
                     .055 if i < 2 else .038, sides, curve=(.018, 0, .025))


def build_asset(level):
    profile = tuple(BODY[i] for i in BODY_SECTIONS[level])
    body_sides = BODY_SIDES[level]
    materials = make_materials()
    mesh = bmesh.new()
    try:
        # Build one side first so reflection preserves both the anatomy and face winding.
        add_feet_and_legs(mesh, level)
        add_wing(mesh, level)
        add_head_side(mesh, level)
        mirror_geometry(mesh, tuple(mesh.faces))

        add_lengthwise_loft(mesh, profile, body_sides, (DORSAL, SAPPHIRE, THROAT))
        add_head(mesh, level)
        add_dorsal_spines(mesh, profile, level)
        if level <= 2:
            add_scales(mesh, profile, body_sides, level)
        dragon = mesh_object("Saphira", mesh, materials)
        bake_detail([dragon], .19, samples=12, strength=.30)
    finally:
        mesh.free()


if __name__ == "__main__":
    export_lods(Path(__file__), build_asset, levels=(0, 2, 3, 4))
