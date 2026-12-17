"""An original robe-clad knight in a two-handed, forward kendo guard."""

from itertools import pairwise
from math import cos, hypot, sin, sqrt, tau
from pathlib import Path
import sys

import bpy
import bmesh
from mathutils import Matrix, Vector

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from lib.geometry import add_tube, bridge_rings, mesh_object
from lib.lod import export_lods
from lib.materials import pbr_material


TUNIC, LAPEL, SHADOW, LINEN, LEATHER, SOLE, SKIN, SKIN_SHADE, HAIR, HAIR_LIGHT, EYE, DARK, BRASS = range(13)
HILT_BASE = Vector((-0.027, -0.444, 1.135))
SABER_AXIS = Vector((0.22, -0.72, 0.66)).normalized()
SABER_ACROSS = Vector((0, 0, 1)).cross(SABER_AXIS).normalized()
SABER_UP = SABER_AXIS.cross(SABER_ACROSS)
EMITTER = 0.287
BLADE_LENGTH = 0.985
FEET = ((-0.207, -0.260), (0.203, 0.253))


def saber_point(distance):
    return HILT_BASE + SABER_AXIS * distance


def loft(mesh, stations, sides, material, *, edge_material=None, edge_rows=(), smooth=False):
    """Form closed clothing or anatomy from elliptical horizontal sections."""
    rings = []
    for z, x, y, rx, ry in stations:
        rings.append([
            mesh.verts.new((x + rx * cos(tau * i / sides), y + ry * sin(tau * i / sides), z))
            for i in range(sides)
        ])
    mesh.faces.new(rings[0][::-1]).material_index = material if edge_material is None else edge_material
    mesh.faces.new(rings[-1]).material_index = material
    for row, (a, b) in enumerate(pairwise(rings)):
        for face in bridge_rings(mesh, a, b):
            face.material_index = edge_material if row in edge_rows else material
            face.smooth = smooth


def panel(mesh, points, thickness, material, *, reverse_material=None):
    """Model an opaque cloth, leather, or face panel with a small return edge."""
    front = [mesh.verts.new(point) for point in points]
    return_offset = Vector(thickness)
    back = [mesh.verts.new(vertex.co + return_offset) for vertex in front]
    mesh.faces.new(front[::-1]).material_index = material
    back_color = material if reverse_material is None else reverse_material
    mesh.faces.new(back).material_index = back_color
    for face in bridge_rings(mesh, front, back):
        face.material_index = back_color


def front_y(stations, x, z):
    """Sample the front of an elliptical loft to seat fitted fabric or features."""
    for (low, *a), (high, *b) in pairwise(stations):
        if low <= z <= high:
            t = (z - low) / (high - low)
            center_x, center_y, rx, ry = (u + (v - u) * t for u, v in zip(a, b, strict=True))
            return center_y - ry * sqrt(max(0, 1 - ((x - center_x) / rx) ** 2))
    raise ValueError(f'Fitted detail at {z:.3f} m falls outside the loft')


def cloth_strip(mesh, stations, path, color, lift):
    """Lay a closed ribbon along the front of the chest."""
    rows = []
    for i, (x, z, width) in enumerate(path):
        bx, bz, _ = path[max(0, i - 1)]
        fx, fz, _ = path[min(i + 1, len(path) - 1)]
        scale = width / (2 * hypot(fx - bx, fz - bz))
        dx, dz = (bz - fz) * scale, (fx - bx) * scale
        points = [(x + side * dx, z + side * dz) for side in (-1, 1)]
        front = [(px, front_y(stations, px, pz) - lift, pz) for px, pz in points]
        rear = [(px, y + 0.012, pz) for px, y, pz in reversed(front)]
        rows.append([mesh.verts.new(point) for point in (*front, *rear)])
    mesh.faces.new(rows[0][::-1]).material_index = SHADOW
    mesh.faces.new(rows[-1]).material_index = SHADOW
    for first, second in pairwise(rows):
        for face in bridge_rings(mesh, first, second):
            face.material_index = color


def ellipsoid(mesh, position, scale, material, *, axis=(0, 0, 1), subdivisions=2):
    orientation = Vector(axis).to_track_quat('Z', 'Y').to_matrix().to_4x4()
    matrix = Matrix.Translation(position) @ orientation @ Matrix.Diagonal((*scale, 1))
    vertices = bmesh.ops.create_icosphere(mesh, subdivisions=subdivisions, radius=1, matrix=matrix)['verts']
    for vertex in vertices:
        for face in vertex.link_faces:
            face.material_index = material


def add_lower_body(mesh, level):
    sides = 12 if level == 0 else 8 if level == 3 else 6
    for side, (boot_x, boot_y) in enumerate(FEET):
        # The front knee carries the weight. The rear foot stays planted.
        leading = side == 0
        knee_x = -0.196 if leading else 0.190
        knee_y = -0.203 if leading else 0.155
        hip_x = -0.096 if leading else 0.097
        boot = (
            (0.000, boot_x, boot_y - 0.037, 0.077, 0.139),
            (0.030, boot_x, boot_y - 0.037, 0.083, 0.145),
            (0.079, boot_x, boot_y - 0.026, 0.082, 0.130),
            (0.122, boot_x, boot_y + 0.004, 0.067, 0.090),
            (0.255, boot_x, boot_y + 0.006, 0.064, 0.071),
            (0.299, boot_x, boot_y + 0.007, 0.077, 0.079),
        )
        if level == 4:
            boot = tuple(boot[i] for i in (0, 1, 3, 5))
        loft(mesh, boot, sides, LEATHER, edge_material=SOLE, edge_rows=(0,))

        leg = (
            (0.245, boot_x, boot_y + 0.006, 0.058, 0.061),
            (0.346, boot_x * 0.99, boot_y * 0.98, 0.068, 0.076),
            (0.470, knee_x, knee_y + (0.006 if leading else 0.018), 0.078, 0.086),
            (0.545, knee_x * 0.93, knee_y, 0.083, 0.091),
            (0.665, (hip_x + knee_x) * 0.50, knee_y * 0.57, 0.092, 0.102),
            (0.817, hip_x + (0.014 if leading else -0.014), knee_y * 0.17, 0.105, 0.116),
            (0.966, hip_x, 0.018, 0.098, 0.112),
        )
        if level >= 3:
            leg = tuple(leg[i] for i in ((0, 1, 3, 5, 6) if level == 3 else (0, 3, 5, 6)))
        loft(mesh, leg, sides, SHADOW, smooth=level < 4)

        if level == 0:
            loft(mesh, ((0.267, boot_x, boot_y + 0.006, 0.072, 0.077),
                        (0.291, boot_x, boot_y + 0.007, 0.079, 0.081)), 12, SOLE)


def add_tunic(mesh, level):
    sides = 14 if level == 0 else 10 if level == 3 else 8
    torso = (
        (0.880, 0.000, 0.025, 0.172, 0.116),
        (0.982, 0.000, 0.014, 0.159, 0.115),
        (1.079, 0.006, 0.010, 0.170, 0.122),
        (1.205, 0.003, 0.032, 0.191, 0.125),
        (1.367, 0.000, 0.033, 0.233, 0.134),
        (1.443, -0.002, 0.029, 0.206, 0.114),
        (1.491, -0.005, 0.018, 0.106, 0.086),
    )
    if level == 4:
        torso = tuple(torso[i] for i in (0, 1, 3, 4, 6))
    loft(mesh, torso, sides, TUNIC, smooth=level < 4)
    loft(mesh, ((1.462, 0, 0.014, 0.070, 0.065), (1.507, 0, 0.000, 0.060, 0.058),
                (1.585, 0, -0.011, 0.049, 0.050)), sides, SKIN_SHADE)
    loft(mesh, ((1.470, 0, 0.013, 0.085, 0.076), (1.514, 0, 0.001, 0.072, 0.066)), sides, SHADOW)

    # The two diagonal lapels cross over a linen inset and tuck into the obi.
    cloth_strip(mesh, torso, ((0.004, 1.476, 0.154), (0.006, 1.427, 0.139),
                              (0.014, 1.378, 0.087), (0.020, 1.326, 0.024)), LINEN, 0.007)
    cloth_strip(mesh, torso, ((0.103, 1.467, 0.059), (0.059, 1.409, 0.057),
                              (-0.017, 1.321, 0.052), (-0.082, 1.226, 0.048),
                              (-0.126, 1.057, 0.043)), SHADOW, 0.016)
    cloth_strip(mesh, torso, ((-0.104, 1.466, 0.068), (-0.066, 1.407, 0.065),
                              (-0.009, 1.329, 0.057), (0.065, 1.245, 0.053),
                              (0.131, 1.133, 0.044), (0.124, 1.040, 0.040)), LAPEL, 0.030)

    # Split front skirts and a shorter back vent allow the stance to read clearly.
    for side, swing, drop, color in ((-1, -0.083, 0.041, TUNIC), (1, 0.006, 0.0, LAPEL)):
        front = ((side * 0.153, -0.103, 1.004), (side * 0.041, -0.125, 1.002),
                 (side * 0.044, -0.137 + swing * 0.36, 0.846),
                 (side * 0.058, -0.139 + swing, 0.699 - drop),
                 (side * 0.194, -0.099 + swing, 0.720 - drop), (side * 0.207, -0.067, 0.866))
        panel(mesh, front, (0, 0.023, 0), color, reverse_material=SHADOW)
        rear = ((side * 0.014, 0.125, 1.004), (side * 0.154, 0.102, 1.004),
                (side * 0.196, 0.150, 0.719), (side * 0.037, 0.175, 0.688))
        panel(mesh, rear, (0, -0.023, 0), TUNIC, reverse_material=SHADOW)

    belt = ((0.960, 0, 0.013, 0.177, 0.139), (0.972, 0, 0.013, 0.183, 0.145),
            (1.031, 0, 0.013, 0.181, 0.145), (1.046, 0, 0.013, 0.175, 0.136))
    loft(mesh, belt if level < 4 else (belt[0], belt[2]), sides, LEATHER)
    panel(mesh, ((-0.048, -0.139, 0.981), (0.047, -0.139, 0.981), (0.047, -0.139, 1.023),
                 (-0.048, -0.139, 1.023)), (0, 0.012, 0), BRASS)
    if level < 4:
        for side in (-1, 1):
            x = side * 0.158
            pouch = ((0.887, x, 0.062, 0.048, 0.038), (0.906, x, 0.063, 0.052, 0.042),
                     (0.992, x, 0.068, 0.050, 0.043), (1.009, x, 0.065, 0.041, 0.037))
            loft(mesh, pouch, 6, LEATHER, edge_material=SOLE, edge_rows=(2,))


def add_guard(mesh, level):
    # Hands are stacked along the hilt, with the front hand steering the blade.
    for side, distance, shoulder, elbow, wrist in (
        (-1, 0.199, (-0.211, 0.016, 1.410), (-0.267, -0.212, 1.238), (-0.042, -0.545, 1.238)),
        (1, 0.089, (0.211, 0.025, 1.407), (0.279, -0.147, 1.184), (0.048, -0.444, 1.179)),
    ):
        shoulder, elbow, wrist = (Vector(point) for point in (shoulder, elbow, wrist))
        palm = saber_point(distance)
        path = (shoulder, shoulder.lerp(elbow, 0.38), elbow, elbow.lerp(wrist, 0.46), wrist)
        radii = (0.083, 0.072, 0.063, 0.067, 0.046)
        if level == 4:
            path, radii = (shoulder, elbow, wrist), (radii[0], radii[2], radii[-1])
        add_tube(mesh, path, radii, sides=12 if level == 0 else 8 if level == 3 else 6,
                 material=TUNIC, smooth=level < 4)
        sleeve_axis = (wrist - elbow).normalized()
        if level < 4:
            add_tube(mesh, (wrist - sleeve_axis * 0.065, wrist - sleeve_axis * 0.053, wrist + sleeve_axis * 0.009),
                     (0.058, 0.059, 0.047), sides=12 if level == 0 else 8, material=LEATHER, ends=SOLE)
        add_tube(mesh, (wrist - sleeve_axis * 0.011, palm), (0.035, 0.030),
                 sides=8 if level == 0 else 6, material=SKIN)
        ellipsoid(mesh, palm + SABER_ACROSS * (side * 0.019), (0.038, 0.031, 0.044), SKIN,
                  axis=SABER_AXIS, subdivisions=2 if level == 0 else 1)

        fingers = (-0.026, -0.008, 0.010, 0.027) if level == 0 else (-0.017, 0.017) if level == 3 else ()
        for i, offset in enumerate(fingers):
            base = palm + offset * SABER_AXIS
            # Individual curved knuckles close around the hilt.
            points = [base + SABER_ACROSS * (side * across) + SABER_UP * up for across, up in (
                (0.033, 0.016), (0.014, 0.034), (-0.012, 0.031), (-0.029, 0.013))]
            radius = (0.0120 - i * 0.0007) if level == 0 else 0.014
            add_tube(mesh, points, (radius, radius, radius * 0.94, radius * 0.82), sides=5,
                     material=SKIN, ends=SKIN_SHADE, smooth=True)
        if level == 0:
            thumb = (palm + side * 0.029 * SABER_ACROSS - 0.024 * SABER_UP,
                     palm + 0.027 * SABER_AXIS + side * 0.016 * SABER_ACROSS - 0.031 * SABER_UP,
                     palm + 0.034 * SABER_AXIS - side * 0.010 * SABER_ACROSS - 0.027 * SABER_UP)
            add_tube(mesh, thumb, (0.017, 0.014, 0.011), sides=6, material=SKIN, smooth=True)


def add_head(mesh, level):
    profile = (
        (1.553, 0, -0.036, 0.041, 0.048),
        (1.576, 0, -0.022, 0.064, 0.065),
        (1.627, 0, -0.010, 0.076, 0.085),
        (1.676, 0, -0.006, 0.088, 0.087),
        (1.727, 0, -0.003, 0.090, 0.090),
        (1.781, 0, 0.001, 0.084, 0.089),
        (1.814, 0, 0.004, 0.062, 0.066),
    )
    if level == 4:
        profile = tuple(profile[i] for i in (0, 1, 3, 4, 6))
    loft(mesh, profile, 16 if level == 0 else 10 if level == 3 else 8, SKIN, smooth=level < 4)

    def feature(x, z, lift=0.0):
        return (x, front_y(profile, x, z) - lift, z)

    for side in (-1, 1):
        if level < 4:
            ellipsoid(mesh, (side * 0.086, -0.005, 1.649), (0.017, 0.025, 0.031), SKIN_SHADE,
                      subdivisions=1 if level == 3 else 2)
        outline = [feature(side * x, z, 0.004) for x, z in ((0.014, 1.683), (0.035, 1.698),
                                                           (0.064, 1.689), (0.046, 1.677))]
        panel(mesh, outline, (0, 0.009, 0), DARK)
        if level < 4:
            white = [feature(side * x, z, 0.007) for x, z in ((0.020, 1.684), (0.035, 1.694),
                                                             (0.059, 1.689), (0.045, 1.680))]
            panel(mesh, white, (0, 0.006, 0), EYE)
            ellipsoid(mesh, feature(side * 0.033, 1.687, 0.008), (0.008, 0.005, 0.008), DARK, subdivisions=1)
            brow = [feature(side * x, z, 0.005) for x, z in ((0.012, 1.706), (0.032, 1.720),
                                                            (0.059, 1.720), (0.066, 1.712), (0.035, 1.713))]
            panel(mesh, brow, (0, 0.008, 0), HAIR)

    rim = [mesh.verts.new(feature(x, z, -0.004)) for x, z in ((0.000, 1.709), (-0.022, 1.652),
                                                            (0.000, 1.646), (0.021, 1.653))]
    tip = mesh.verts.new(feature(0, 1.657, 0.027))
    mesh.faces.new(rim[::-1]).material_index = SKIN
    for i, point in enumerate(rim):
        mesh.faces.new((point, rim[(i + 1) % len(rim)], tip)).material_index = SKIN if i in (0, 3) else SKIN_SHADE
    if level < 4:
        lip = [feature(x, z, 0.002) for x, z in ((-0.020, 1.626), (0, 1.624), (0.020, 1.627))]
        add_tube(mesh, lip, (0.0015, 0.0032, 0.0015), sides=5, material=SKIN_SHADE)
    add_hair(mesh, level)


def add_hair(mesh, level):
    sides = 16 if level == 0 else 12 if level == 3 else 8
    hairline = []
    crown = []
    sweep = []
    for i in range(sides):
        angle = tau * i / sides
        x, y = cos(angle), sin(angle)
        front = max(0, -y)
        line_z = 1.717 + 0.061 * front - 0.018 * max(0, y) + 0.012 * x - 0.014 * max(0, -x) * front
        hairline.append(mesh.verts.new((0.096 * x, 0.008 + 0.103 * y, line_z)))
        sweep.append(mesh.verts.new((-0.004 + 0.100 * x, 0.015 + 0.101 * y,
                                     1.785 + 0.028 * front + 0.008 * x)))
        crown.append(mesh.verts.new((-0.018 + 0.061 * x, 0.019 + 0.064 * y, 1.836 + 0.009 * y - 0.006 * x)))
    mesh.faces.new(hairline[::-1]).material_index = HAIR
    for a, b in pairwise((hairline, sweep, crown)):
        for i, face in enumerate(bridge_rings(mesh, a, b)):
            face.material_index = HAIR_LIGHT if i % 5 == 1 else HAIR
    crest = mesh.verts.new((-0.020, 0.020, 1.852))
    for i, vertex in enumerate(crown):
        mesh.faces.new((vertex, crown[(i + 1) % sides], crest)).material_index = HAIR_LIGHT if i % 4 == 1 else HAIR


def blade_material(name, color, strength, *, opacity=1.0):
    material = pbr_material(name, color, roughness=0.5)
    shader = material.node_tree.nodes.get('Principled BSDF')
    shader.inputs['Emission Color'].default_value = material.diffuse_color
    shader.inputs['Emission Strength'].default_value = strength
    if opacity < 1:
        shader.inputs['Alpha'].default_value = opacity
        material.surface_render_method = 'BLENDED'
        material.use_backface_culling = True
    return material


def add_saber(mesh, level):
    sides = 14 if level == 0 else 10 if level == 3 else 6
    grip = (0.0, 0.016, 0.050, 0.238, 0.259, EMITTER)
    radii = (0.027, 0.031, 0.022, 0.022, 0.033, 0.030)
    add_tube(mesh, [saber_point(point) for point in grip], radii, sides=sides, material=0, smooth=level < 4)
    if level < 4:
        for start, end, radius, color in ((0.014, 0.033, 0.030, 1), (0.040, 0.056, 0.025, 1),
                                          (0.232, 0.246, 0.027, 2), (0.251, 0.280, 0.0335, 1)):
            add_tube(mesh, (saber_point(start), saber_point(end)), (radius, radius), sides=sides, material=color)
    # The pale core and translucent emissive sheath read without a post-processing pass.
    blade = (EMITTER, EMITTER + 0.024, EMITTER + BLADE_LENGTH - 0.020, EMITTER + BLADE_LENGTH)
    add_tube(mesh, [saber_point(d) for d in blade], (0.014, 0.014, 0.013, 0.003),
             sides=sides, material=3, smooth=True)
    glow = (*blade[:-1], blade[-1] + 0.004)
    add_tube(mesh, [saber_point(d) for d in glow], (0.021, 0.022, 0.021, 0.002),
             sides=sides, material=4, smooth=True)


def build_knight(level):
    palette = (
        ('Slate tunic', '494D55'), ('Wrapped lapel', '68717B'), ('Deep charcoal linen', '30333B'),
        ('Sand linen', 'C2AD89'), ('Weathered leather', '50392D'), ('Dark boot leather', '2E2729'),
        ('Warm skin', 'D79D73'), ('Skin shadow', 'AF764F'), ('Sandy brown hair', '795238'),
        ('Hair highlights', '97704F'), ('Eye white', 'EBDDC8'), ('Deep brown', '33241F'),
        ('Brushed brass', 'A7824E'),
    )
    materials = [pbr_material(name, color, roughness=0.83, metallic=0.55 if i == BRASS else 0.0)
                 for i, (name, color) in enumerate(palette)]
    knight = bmesh.new()
    try:
        add_lower_body(knight, level)
        add_tunic(knight, level)
        add_guard(knight, level)
        add_head(knight, level)
        mesh_object('Jedi knight', knight, materials)
    finally:
        knight.free()

    saber = bmesh.new()
    try:
        add_saber(saber, level)
        pivot = saber_point(0.089)
        for vertex in saber.verts:
            vertex.co -= pivot
        lightsaber = mesh_object('Lightsaber', saber, (
            pbr_material('Blackened hilt', '343941', metallic=0.68, roughness=0.43),
            pbr_material('Machined emitter', 'ADB9C1', metallic=0.82, roughness=0.38),
            pbr_material('Emitter accent', 'B28B50', metallic=0.65, roughness=0.43),
            blade_material('Green blade core', 'B6FFD2', 2.1),
            blade_material('Green blade sheath', '19EF67', 1.4, opacity=0.42),
        ))
        lightsaber.location = pivot
    finally:
        saber.free()


if __name__ == '__main__':
    export_lods(Path(__file__), build_knight, levels=(0, 3, 4))
