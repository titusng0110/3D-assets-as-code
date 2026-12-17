"""Right-handed frames and explicit transformations for procedural geometry."""

from collections.abc import Iterable, Sequence
from math import hypot, isfinite
from typing import Literal

import bpy
import bmesh
from bmesh.types import BMEdge, BMFace, BMesh, BMVert
from mathutils import Matrix, Vector

Vec3 = Sequence[float] | Vector


def _vector(value: Vec3, name: str) -> Vector:
    vector = Vector(value)
    if len(vector) != 3 or not all(map(isfinite, vector)):
        raise ValueError(f"{name} must contain three finite coordinates")
    return vector


def _unit(vector: Vector, name: str) -> Vector:
    length = hypot(*vector)
    if not length:
        raise ValueError(f"{name} must be nonzero")
    return Vector(component / length for component in vector)


def align_axis(direction: Vec3, up_hint: Vec3 = (0, 0, 1)) -> Matrix:
    """Return a right-handed rotation with +Z along direction and +Y towards up_hint.

    Near-parallel hints fall back to the least aligned world axis, with X, Y, Z
    tie order.
    """
    z = _unit(_vector(direction, "direction"), "direction")
    up = _unit(_vector(up_hint, "up_hint"), "up_hint")
    x = up.cross(z)
    if x.length < 1e-6:
        index = min(range(3), key=lambda i: abs(z[i]))
        up = Vector(float(i == index) for i in range(3))
        x = up.cross(z)
    x = x.normalized()
    return Matrix((x, z.cross(x), z)).transposed()


def local_frame(origin: Vec3, forward: Vec3, up_hint: Vec3 = (0, 0, 1)) -> Matrix:
    """Return the rigid local-to-world 4×4 transform at origin, with +Z forward."""
    matrix = align_axis(forward, up_hint).to_4x4()
    matrix.translation = _vector(origin, "origin")
    return matrix


def transform_vertices(vertices: Iterable[BMVert], matrix: Matrix) -> list[BMVert]:
    """Transform unique vertices in first-seen order and return them.

    This changes coordinates only. A reflection requires reversing face winding
    separately, or using mirror_geometry().
    """
    if (len(matrix), len(matrix[0])) not in ((3, 3), (4, 4)) or not all(
        isfinite(value) for row in matrix for value in row
    ):
        raise ValueError("matrix must be a finite 3×3 or 4×4 matrix")
    ordered = list(dict.fromkeys(vertices))
    points = [_vector(matrix @ vertex.co, "transformed vertex") for vertex in ordered]
    for vertex, point in zip(ordered, points, strict=True):
        vertex.co = point
    return ordered


def mirror_geometry(
    mesh: BMesh,
    geometry: Iterable[BMVert | BMEdge | BMFace],
    *,
    axis: Literal["X", "Y", "Z"] = "X",
    offset: float = 0.0,
    duplicate: bool = True,
) -> tuple[list[BMVert], list[BMEdge], list[BMFace]]:
    """Reflect explicit faces, edges and vertices across a coordinate plane.

    Faces include their edges and vertices, and edges include their vertices.
    Returns (vertices, edges, faces) in each kind's first-seen order. In-place
    selections must include every edge and face incident to their vertices.
    Copies keep materials and smoothing and are never welded to the original.
    """
    if axis not in ("X", "Y", "Z"):
        raise ValueError("axis must be X, Y or Z")
    if not isfinite(offset):
        raise ValueError("offset must be finite")
    selected = list(dict.fromkeys(geometry))
    if any(not isinstance(element, (BMVert, BMEdge, BMFace)) or not element.is_valid for element in selected):
        raise ValueError("geometry must contain valid BMesh vertices, edges or faces")
    faces = [element for element in selected if isinstance(element, BMFace)]
    edges = list(dict.fromkeys(
        [element for element in selected if isinstance(element, BMEdge)]
        + [edge for face in faces for edge in face.edges]
    ))
    vertices = list(dict.fromkeys(
        [element for element in selected if isinstance(element, BMVert)]
        + [vertex for edge in edges for vertex in edge.verts]
    ))
    if vertices and not set(mesh.verts).issuperset(vertices):
        raise ValueError("mirror geometry must belong to the supplied mesh")
    if not duplicate:
        edge_set, face_set = set(edges), set(faces)
        if any(edge not in edge_set for vertex in vertices for edge in vertex.link_edges) or any(
            face not in face_set for vertex in vertices for face in vertex.link_faces
        ):
            raise ValueError("in-place reflection cannot move vertices shared with unselected geometry")
    component = "XYZ".index(axis)
    positions = [2 * offset - vertex.co[component] for vertex in vertices]
    if not all(isfinite(position) for position in positions):
        raise ValueError("reflected positions must be finite")
    if duplicate and vertices:
        result = bmesh.ops.duplicate(mesh, geom=[*vertices, *edges, *faces])
        vertices = [result["vert_map"][vertex] for vertex in vertices]
        edges = [result["edge_map"][edge] for edge in edges]
        faces = [result["face_map"][face] for face in faces]
    for vertex, position in zip(vertices, positions, strict=True):
        vertex.co[component] = position
    for face in faces:
        face.normal_flip()
        face.normal_update()
    return vertices, edges, faces


def set_pivot(obj: bpy.types.Object, pivot: Vec3) -> None:
    """Move a static mesh origin to a world point without moving its surface.

    Ordinary object parenting and shared mesh data are supported. Shared data
    is copied only when needed. Objects with children, non-object parenting,
    animation, constraints, modifiers, shape keys or singular transforms are
    rejected.
    """
    target = _vector(pivot, "pivot")
    if obj.type != "MESH":
        raise ValueError("pivot relocation requires a mesh object")
    if (obj.children or obj.parent_type != "OBJECT" or obj.animation_data or obj.constraints
            or obj.modifiers or obj.data.shape_keys):
        raise ValueError("pivot relocation requires a static mesh without children, modifiers or shape keys")
    bpy.context.view_layer.update()
    try:
        local_offset = obj.matrix_world.inverted() @ target
    except ValueError as error:
        raise ValueError("object transform must be invertible") from error
    if not local_offset.length_squared:
        return
    parent_offset = obj.matrix_basis.to_3x3() @ local_offset
    if obj.data.users > 1:
        obj.data = obj.data.copy()
    obj.data.transform(Matrix.Translation(-local_offset))
    obj.location += parent_offset
    bpy.context.view_layer.update()
