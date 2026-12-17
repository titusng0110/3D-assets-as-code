"""Local, static surface masks. Distances are in metres, colours stay in the package."""

from heapq import heappop, heappush
from math import cos, isfinite, pi, radians, sin, sqrt
from random import Random

import bpy
from mathutils import Vector
from mathutils.bvhtree import BVHTree
import numpy as np

from lib.geometry import _count, _size


def _unit(value):
    if not isfinite(value) or not 0 <= value <= 1:
        raise ValueError("Expected a finite value in [0, 1]")


def edge_wear(mesh, edges, distance, *, strength=1.0, min_angle=radians(35), variation=.35, seed=0):
    """Return a weight per BMesh vertex in index order. Run after the final topology edit."""
    _size(distance, "distance")
    _unit(strength)
    _unit(variation)
    if not 0 <= min_angle < pi:
        raise ValueError("min_angle must be in [0, pi)")
    mesh.normal_update()
    mesh.verts.index_update()
    verts = list(mesh.verts)
    selected = set(edges)
    if not selected.issubset(mesh.edges):
        raise ValueError("Wear edges must belong to the mesh")
    # A multi-source distance walk follows connected surfaces, never jumping a gap.
    weights = [0.0] * len(verts)
    queue = []
    for edge in selected:
        if not edge.is_contiguous or edge.calc_length() == 0:
            continue
        angle = edge.calc_face_angle_signed()
        if angle <= min_angle:
            continue
        for vertex in edge.verts:
            heappush(queue, (-min(1., angle / (pi/2)), vertex.index))
    while queue:
        neg, index = heappop(queue)
        if -neg <= weights[index]:
            continue
        weights[index] = -neg
        for edge in verts[index].link_edges:
            other = edge.other_vert(verts[index]).index
            candidate = -neg - edge.calc_length()/distance
            if candidate > weights[other]:
                heappush(queue, (-candidate, other))
    rng = Random(seed)
    return [strength*w*(1 - variation*rng.random()) for w in weights]


def _hemisphere(samples):
    # Equal-area strata on the disk projected onto a cosine-weighted hemisphere.
    for i in range(samples):
        r = sqrt((i+.5)/samples)
        angle = i*pi*(3-sqrt(5))
        yield Vector((r*cos(angle), r*sin(angle), sqrt(1-r*r)))


def bake_detail(objects, distance, *, samples=12, strength=.5, bias=.0001, wear=None):
    """Trace world-space accessibility across the supplied meshes and store both masks.

    Return raw accessibility per object in vertex order. Strength controls how much
    of the occlusion is retained for display. Optional wear maps objects to weights.
    """
    _count(samples, "samples", 1)
    _size(distance, "distance")
    _size(bias, "bias")
    _unit(strength)
    objects = tuple(objects)
    if not objects or bias >= distance or any(obj.type != 'MESH' for obj in objects):
        raise ValueError("Supply mesh objects and a bias smaller than the ray distance")
    if len({obj.data for obj in objects}) != len(objects):
        raise ValueError("Each object needs its own mesh to store local exposure")
    wear = {} if wear is None else wear
    for obj, values in wear.items():
        if obj not in objects or len(values) != len(obj.data.vertices):
            raise ValueError("Expected one wear value per receiver vertex")
        for value in values:
            _unit(value)

    bpy.context.view_layer.update()
    points, triangles, normals = [], [], []
    for obj in objects:
        mesh = obj.data
        offset = len(points)
        transform = obj.matrix_world
        normal_matrix = transform.to_3x3().inverted().transposed()
        points.extend(transform @ v.co for v in mesh.vertices)
        normals.extend((normal_matrix @ v.normal).normalized() for v in mesh.vertices)
        triangles.extend(tuple(offset+i for i in tri.vertices) for tri in mesh.loop_triangles)
    tree = BVHTree.FromPolygons(points, triangles, all_triangles=True)
    rays = list(_hemisphere(samples))
    accessibility = {}
    start = 0
    for obj in objects:
        mesh = obj.data
        exposure = []
        for i in range(start, start+len(mesh.vertices)):
            normal = normals[i]
            origin = points[i] + normal*bias
            frame = normal.to_track_quat('Z', 'Y').to_matrix()
            blocked = 0.
            for ray in rays:
                hit = tree.ray_cast(origin, frame @ ray, distance)[3]
                if hit is not None:
                    blocked += max(0., 1 - hit/distance)
            exposure.append(max(0., 1 - blocked/samples))
        start += len(exposure)
        accessibility[obj] = exposure
        # The Blender exporter carries a scalar as one float. Integers through
        # 65535 are exact. lib.package reuses these four bytes as UNORM8x4.
        red = np.rint((1-strength*(1-np.asarray(exposure)))*255)
        green = np.rint(np.asarray(wear.get(obj, 0))*255)
        layer = mesh.attributes.get("_DETAIL") or mesh.attributes.new("_DETAIL", "FLOAT", "POINT")
        layer.data.foreach_set("value", (red+256*green).astype("float32"))
    return accessibility
