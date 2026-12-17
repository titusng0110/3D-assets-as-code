"""Low-poly wooden barrel with a recessed plank lid and two iron hoops."""

from itertools import pairwise, repeat
from math import atan2, cos, sin, tau
from pathlib import Path
import sys

import bpy  # Initialize Blender before importing bmesh or mathutils.
import bmesh
from mathutils import Vector

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from lib.geometry import add_panel, add_ring, bevel_edges, bridge_rings, close_loft, mesh_object, sample_profile
from lib.detail import bake_detail, edge_wear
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
HOOPS = (.175, .725)
HALF_BAND = .041
GROOVE = 3
IRON = 4


def add_body(mesh, angles, body_profile, *, detailed):
    if detailed:
        # Put a wood sample 2 mm beyond each iron edge for the contact shadow.
        heights = [center + side*(HALF_BAND + .002) for center in HOOPS for side in (-1, 1)]
        contact = [(z, *sample_profile(body_profile, z)) for z in heights]
        body_profile = sorted([*body_profile, *contact])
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

    _, walls, _ = close_loft(mesh, rings, GROOVE, start_material=1)
    for row, faces in enumerate(walls):
        for i, face in enumerate(faces):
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
        add_panel(mesh, [(point.x, point.y, 0.879) for point in plank],
                  (0, 0, -0.024), color, back_material=GROOVE, side_material=GROOVE)


def add_hoop(mesh, angles, center, *, detailed):
    section = ((-HALF_BAND, -.009), (-HALF_BAND, .016), (HALF_BAND, .016), (HALF_BAND, -.009))
    if detailed:
        # Support the narrow wear gradient while keeping the broad band dark.
        angles = tuple(tau*i/24 for i in range(24))
        section = (*section[:2], (-.024, .016), (.024, .016), *section[2:])
    rings = []
    for offset, thickness in section:
        z = center + offset
        (wood_radius,) = sample_profile(BODY_PROFILE, z)
        radius = wood_radius + thickness
        rings.append(add_ring(mesh, angles, repeat(radius, len(angles)), z))
    for first, second in pairwise([*rings, rings[0]]):
        for face in bridge_rings(mesh, first, second):
            face.material_index = IRON
    if detailed:
        outer = [mesh.edges.get((a, b)) for ring in (rings[1], rings[-2])
                 for a, b in pairwise([*ring, ring[0]])]
        bevel_edges(mesh, outer, .005)


def build_barrel(level=0) -> bpy.types.Object:
    materials = (
        pbr_material("Oak", "A76B38", surface="oak", wear_color="DDA873"),
        pbr_material("Dark oak", "91592F", surface="oak", wear_color="DDA873"),
        pbr_material("Light oak", "B97F49", surface="oak", wear_color="DDA873"),
        pbr_material("Recessed oak", "633C25", roughness=0.85),
        pbr_material("Iron", "697680", metallic=0.85, roughness=0.48, surface="iron", wear_color="C7CCD1"),
    )
    detailed = level == 0
    angles = ANGLES if detailed else ANGLES[::3]
    profile = BODY_PROFILE if detailed else tuple(BODY_PROFILE[i] for i in (0, 2, 3, 4, 5, 6, 8))
    mesh = bmesh.new()
    try:
        add_body(mesh, angles, profile, detailed=detailed)
        add_lid(mesh, angles)
        for center in HOOPS:
            add_hoop(mesh, angles, center, detailed=detailed)
        # Lay out twelve staves around the circumference. The grain follows Z
        # continuously through the bulge, with a single seam in a groove.
        uv = mesh.loops.layers.uv.new("UVMap")
        mesh.normal_update()
        for face in mesh.faces:
            if abs(face.normal.z) > .8:
                continue
            center = face.calc_center_median()
            angle = atan2(center.y, center.x)
            for loop in face.loops:
                x, y, z = loop.vert.co
                a = atan2(y, x)
                a += round((angle-a)/tau)*tau
                loop[uv].uv = (a/tau*2.34, z)
        barrel = mesh_object("Barrel", mesh, materials)
        wear = {}
        if detailed:
            # Keep the lid joints and vertical stave seams dark.
            edges = [e for e in mesh.edges if all(f.material_index == IRON for f in e.link_faces)
                     or all(v.co.z > .881 and v.co.xy.length > .28 for v in e.verts)]
            wear[barrel] = edge_wear(mesh, edges, .011, strength=.78, variation=.72)
        bake_detail([barrel], .065, samples=32, strength=.74 if detailed else .32, wear=wear)
        return barrel
    finally:
        mesh.free()


if __name__ == "__main__":
    export_lods(Path(__file__), build_barrel, levels=(0, 4))
