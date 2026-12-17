"""Small BMesh helpers for procedural meshes in metres."""

from itertools import pairwise
from math import cos, sin, tau

import bpy  # Initializes Blender's bundled modules when run from Python.
import bmesh
from mathutils import Vector


def add_ring(mesh, angles, radii, z):
    """Create a counterclockwise ring with one radius per angle."""
    return [
        mesh.verts.new(Vector((radius * cos(angle), radius * sin(angle), z)))
        for angle, radius in zip(angles, radii, strict=True)
    ]


def bridge_rings(mesh, first, second):
    """Join corresponding vertices of two equally sized closed rings."""
    faces = []
    for i in range(len(first)):
        j = (i + 1) % len(first)
        faces.append(mesh.faces.new((first[i], first[j], second[j], second[i])))
    return faces


def add_tube(mesh, centers, radii, *, sides, material, ends=None, phase=0.0, smooth=False):
    """Sweep a capped polygon along a path and return its vertex rings."""
    points = [Vector(point) for point in centers]
    angles = [phase + tau * i / sides for i in range(sides)]
    tangents = [
        (points[min(i + 1, len(points) - 1)] - points[max(i - 1, 0)]).normalized()
        for i in range(len(points))
    ]
    tangent = tangents[0]
    normal = tangent.orthogonal().normalized()
    rings = []
    for point, radius, direction in zip(points, radii, tangents, strict=True):
        normal = tangent.rotation_difference(direction) @ normal
        tangent = direction
        binormal = tangent.cross(normal)
        rings.append([
            mesh.verts.new(point + radius * (cos(angle) * normal + sin(angle) * binormal))
            for angle in angles
        ])

    cap_material = material if ends is None else ends
    mesh.faces.new(rings[0][::-1]).material_index = cap_material
    mesh.faces.new(rings[-1]).material_index = cap_material
    for first, second in pairwise(rings):
        for face in bridge_rings(mesh, first, second):
            face.material_index = material
            face.smooth = smooth
    return rings


def mesh_object(name, source, materials):
    """Link a BMesh as an object with outward normals and an origin at zero."""
    bmesh.ops.recalc_face_normals(source, faces=list(source.faces))
    mesh = bpy.data.meshes.new(name)
    source.to_mesh(mesh)
    mesh.update()
    for material in materials:
        mesh.materials.append(material)
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    return obj
