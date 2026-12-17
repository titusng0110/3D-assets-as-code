"""Low-poly wooden barrel with a recessed plank lid and two iron hoops."""

from itertools import pairwise, repeat
from math import cos, sin, tau
from pathlib import Path
import sys

import bpy  # Initialize Blender before importing bmesh or mathutils.
import bmesh
from mathutils import Vector

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from lib.geometry import add_ring, bridge_rings, mesh_object
from lib.lod import export_lods
from lib.materials import pbr_material


STAVE_COLORS = (0, 2, 1, 0, 1, 2, 0, 1, 0, 2, 1, 0)
ANGLES = tuple(
    tau * (stave + offset) / len(STAVE_COLORS)
    for stave in range(len(STAVE_COLORS))
    for offset in (0.0, 0.035, 0.965)
)
BODY_PROFILE = (  # (height, radius), in metres
    (0.000, 0.298),
    (0.012, 0.315),
    (0.090, 0.334),
    (0.240, 0.368),
    (0.450, 0.385),
    (0.660, 0.368),
    (0.810, 0.334),
    (0.888, 0.315),
    (0.900, 0.298),
)
GROOVE = 3
IRON = 4


def add_body(mesh, angles, body_profile, *, detailed):
    profile = (
        (0.029, 0.264),
        (body_profile[0][0], 0.269),
        *body_profile,
        (body_profile[-1][0], 0.269),
        (0.854, 0.264),
    )
    seam_depths = [0.005 if i % 3 == 0 else 0.0 for i in range(len(angles))]
    rings = []
    for row, (z, radius) in enumerate(profile):
        if detailed and 2 <= row < len(profile) - 2:
            radii = (radius - depth for depth in seam_depths)
        else:
            radii = repeat(radius, len(angles))
        rings.append(add_ring(mesh, angles, radii, z))

    mesh.faces.new(rings[0][::-1]).material_index = 1
    mesh.faces.new(rings[-1]).material_index = GROOVE
    for row, (first, second) in enumerate(pairwise(rings)):
        for i, face in enumerate(bridge_rings(mesh, first, second)):
            if row in (0, len(rings) - 2) or (detailed and i % 3 != 1):
                face.material_index = GROOVE
            else:
                face.material_index = STAVE_COLORS[i // 3 if detailed else i]


def clip_at_x(points, x, side):
    """Keep the part of a convex polygon on the specified side of x."""
    clipped = []
    for start, end in zip(points[-1:] + points[:-1], points, strict=True):
        start_inside = side * (start.x - x) >= 0
        end_inside = side * (end.x - x) >= 0
        if start_inside != end_inside:
            clipped.append(start.lerp(end, (x - start.x) / (end.x - start.x)))
        if end_inside:
            clipped.append(end)
    return clipped


def add_lid(mesh, angles):
    outline = [0.260 * Vector((cos(angle), sin(angle))) for angle in angles]
    cuts = (-0.270, -0.159, -0.054, 0.071, 0.167, 0.270)
    for (left, right), color in zip(pairwise(cuts), (1, 0, 2, 0, 1), strict=True):
        plank = clip_at_x(clip_at_x(outline, left + 0.0015, 1), right - 0.0015, -1)
        bottom = [mesh.verts.new((point.x, point.y, 0.855)) for point in plank]
        top = [mesh.verts.new((point.x, point.y, 0.879)) for point in plank]
        mesh.faces.new(bottom[::-1]).material_index = GROOVE
        mesh.faces.new(top).material_index = color
        for face in bridge_rings(mesh, bottom, top):
            face.material_index = GROOVE


def body_radius(z):
    for (lower, lower_radius), (upper, upper_radius) in pairwise(BODY_PROFILE):
        if lower <= z <= upper:
            fraction = (z - lower) / (upper - lower)
            return lower_radius + fraction * (upper_radius - lower_radius)
    raise ValueError(f"Hoop height {z} is outside the barrel profile")


def add_hoop(mesh, angles, center, *, detailed):
    # The inner edge seats into the wood. The four outer rows form beveled edges.
    section = (
        (-0.041, -0.009),
        (-0.041, 0.009),
        (-0.034, 0.016),
        (0.034, 0.016),
        (0.041, 0.009),
        (0.041, -0.009),
    )
    if not detailed:
        section = ((-0.041, -0.009), (-0.041, 0.016), (0.041, 0.016), (0.041, -0.009))
    rings = []
    for offset, thickness in section:
        z = center + offset
        radius = body_radius(z) + thickness
        rings.append(add_ring(mesh, angles, repeat(radius, len(angles)), z))
    for first, second in pairwise([*rings, rings[0]]):
        for face in bridge_rings(mesh, first, second):
            face.material_index = IRON


def build_barrel(level=0) -> bpy.types.Object:
    materials = (
        pbr_material("Oak", "A76B38"),
        pbr_material("Dark oak", "91592F"),
        pbr_material("Light oak", "B97F49"),
        pbr_material("Recessed oak", "633C25", roughness=0.85),
        pbr_material("Iron", "697680", metallic=0.85, roughness=0.40),
    )
    detailed = level == 0
    angles = ANGLES if detailed else ANGLES[::3]
    profile = BODY_PROFILE if detailed else tuple(BODY_PROFILE[i] for i in (0, 2, 3, 4, 5, 6, 8))
    mesh = bmesh.new()
    try:
        add_body(mesh, angles, profile, detailed=detailed)
        add_lid(mesh, angles)
        add_hoop(mesh, angles, 0.175, detailed=detailed)
        add_hoop(mesh, angles, 0.725, detailed=detailed)
        return mesh_object("Barrel", mesh, materials)
    finally:
        mesh.free()


if __name__ == "__main__":
    export_lods(Path(__file__), build_barrel, levels=(0, 4))
