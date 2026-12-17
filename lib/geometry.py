"""Composable BMesh modelling operations in metres and radians."""

from collections.abc import Iterable, Sequence
from itertools import pairwise
from math import cos, floor, hypot, isfinite, sin, tau

import bpy
import bmesh
from bmesh.types import BMEdge, BMFace, BMesh, BMVert
from mathutils import Matrix, Quaternion, Vector

from lib.transforms import Vec3, _unit, _vector, align_axis, local_frame, set_pivot


def _count(value: int, name: str, minimum: int = 3) -> None:
    if type(value) is not int or value < minimum:
        raise ValueError(f"{name} must be an integer >= {minimum}")


def _size(value: float, name: str, *, allow_zero: bool = False) -> None:
    if not isfinite(value) or value < 0 or (not value and not allow_zero):
        qualifier = "non-negative" if allow_zero else "positive"
        raise ValueError(f"{name} must be finite and {qualifier}")


def _angle(value: float, name: str) -> None:
    if not isfinite(value):
        raise ValueError(f"{name} must be finite")


def _material(*indices: int) -> None:
    if any(type(index) is not int or index < 0 for index in indices):
        raise ValueError("material slot indices must be non-negative integers")


def _normal(points: Sequence[Vector]) -> Vector:
    # Subtract the first point to reduce cancellation on translated outlines.
    origin = points[0]
    normal = Vector((0, 0, 0))
    for a, b in pairwise(points[1:]):
        normal += (a - origin).cross(b - origin)
    return normal


def _ring(vertices: Sequence[BMVert]) -> None:
    if (len(vertices) < 3 or any(not isinstance(vertex, BMVert) or not vertex.is_valid for vertex in vertices)
            or len(set(vertices)) != len(vertices)):
        raise ValueError("each ring must contain at least three distinct, valid BMesh vertices")


def _angles(sides: int, phase: float) -> list[float]:
    _count(sides, "sides")
    _angle(phase, "phase")
    return [(phase % tau) + tau * i / sides for i in range(sides)]


def add_ring(mesh: BMesh, angles: Iterable[float], radii: Iterable[float], z: float) -> list[BMVert]:
    """Append one XY ring at z in the supplied angular order, with no closing duplicate."""
    angles, radii = tuple(angles), tuple(radii)
    if len(angles) != len(radii) or len(angles) < 3:
        raise ValueError("angles and radii must have the same length of at least three")
    _angle(z, "z")
    points = []
    for angle, radius in zip(angles, radii, strict=True):
        _angle(angle, "angle")
        _size(radius, "radius")
        points.append(_vector((radius * cos(angle), radius * sin(angle), z), "ring point"))
    # Check repeated angular rays even when their radii differ.
    ordered = sorted(angle % tau for angle in angles)
    if any(b - a < 1e-12 for a, b in pairwise([*ordered, ordered[0] + tau])):
        raise ValueError("ring angles must be distinct modulo one revolution")
    if len({tuple(point) for point in points}) != len(points) or not _normal(points).length:
        raise ValueError("ring samples must form a non-degenerate polygon")
    return [mesh.verts.new(point) for point in points]


def _wall_quads(first, second):
    return [(first[i], first[j], second[j], second[i]) for i, j in _edges(len(first))]


def _check_faces(mesh: BMesh, tuples: Iterable[Sequence[BMVert]]) -> None:
    seen = set()
    for vertices in tuples:
        key = frozenset(vertices)
        if len(key) != len(vertices) or not _normal([vertex.co for vertex in vertices]).length:
            raise ValueError("sections must form non-degenerate faces")
        if key in seen or mesh.faces.get(vertices) is not None:
            raise ValueError("sections would create a duplicate face")
        seen.add(key)


def bridge_rings(mesh: BMesh, first: Sequence[BMVert], second: Sequence[BMVert]) -> list[BMFace]:
    """Connect disjoint, corresponding rings. Return wall quads in first-ring edge order.

    Order rings counterclockwise when viewed from the direction of travel for
    outward wall winding.
    """
    _ring(first)
    _ring(second)
    if len(first) != len(second):
        raise ValueError("rings must have equal vertex counts")
    if not set(first).isdisjoint(second):
        raise ValueError("rings must use disjoint vertices")
    quads = _wall_quads(first, second)
    _check_faces(mesh, quads)
    return [mesh.faces.new(quad) for quad in quads]


def close_loft(
    mesh: BMesh, rings: Iterable[Sequence[BMVert]], material: int, *,
    start_material: int | None = None, end_material: int | None = None, smooth: bool = False,
) -> tuple[BMFace, list[list[BMFace]], BMFace]:
    """Close ordered, disjoint sections. Return (start cap, wall rows, end cap).

    Use the winding of bridge_rings(). Wall rows follow successive section pairs.
    Caps are flat even when smooth=True.
    """
    first_index = material if start_material is None else start_material
    last_index = material if end_material is None else end_material
    _material(material, first_index, last_index)
    rings = list(rings)
    if len(rings) < 2:
        raise ValueError("loft requires at least two rings")
    used = set()
    for ring in rings:
        _ring(ring)
        if len(ring) != len(rings[0]):
            raise ValueError("loft rings must have equal vertex counts")
        if not used.isdisjoint(ring):
            raise ValueError("loft rings must use disjoint vertices")
        used.update(ring)
    ends = (list(reversed(rings[0])), rings[-1])
    walls = [_wall_quads(first, second) for first, second in pairwise(rings)]
    _check_faces(mesh, (*ends, *(quad for row in walls for quad in row)))

    start = mesh.faces.new(ends[0])
    end = mesh.faces.new(ends[1])
    start.material_index, end.material_index = first_index, last_index
    rows = []
    for quads in walls:
        faces = [mesh.faces.new(quad) for quad in quads]
        for face in faces:
            face.material_index, face.smooth = material, smooth
        rows.append(faces)
    return start, rows, end


def _validate_sections(sections):
    for first, second in pairwise(sections):
        for points in _wall_quads(first, second):
            if len({tuple(point) for point in points}) < 4 or not _normal(points).length:
                raise ValueError("adjacent sections must form non-degenerate faces")


def add_tube(
    mesh: BMesh, centers: Iterable[Vec3], radii: Iterable[float], *, sides: int, material: int,
    start_material: int | None = None, end_material: int | None = None,
    phase: float = 0.0, smooth: bool = False,
) -> list[list[BMVert]]:
    """Return capped sweep rings in path order using parallel-transported frames.

    Interior tangents bisect the adjacent unit segments. Phase is measured from
    +X of the first frame. Duplicate points and reversals are invalid. Sharp
    bends with large radii can self-intersect.
    """
    angles = _angles(sides, phase)
    _material(material, *(i for i in (start_material, end_material) if i is not None))
    points, radii = [_vector(point, "center") for point in centers], tuple(radii)
    if len(points) < 2 or len(points) != len(radii):
        raise ValueError("centers and radii must have the same length of at least two")
    for radius in radii:
        _size(radius, "radius")
    directions = [_unit(b - a, "path segment") for a, b in pairwise(points)]
    if any(a.dot(b) <= -1 + 1e-6 for a, b in pairwise(directions)):
        raise ValueError("path cannot reverse at a station")
    tangents = [directions[0], *((a + b).normalized() for a, b in pairwise(directions)), directions[-1]]
    x = align_axis(tangents[0]).col[0].copy()
    previous = tangents[0]
    sections = []
    for point, radius, z in zip(points, radii, tangents, strict=True):
        if previous.dot(z) <= -1 + 1e-6:
            raise ValueError("adjacent sweep tangents cannot be opposite")
        # Use the shortest rotation, then remove accumulated axial drift.
        x = previous.rotation_difference(z) @ x
        x = (x - x.dot(z) * z).normalized()
        y = z.cross(x)
        sections.append([_vector(point + radius * (cos(a) * x + sin(a) * y), "sweep point") for a in angles])
        previous = z
    _validate_sections(sections)
    rings = [[mesh.verts.new(point) for point in section] for section in sections]
    close_loft(mesh, rings, material, start_material=start_material, end_material=end_material, smooth=smooth)
    return rings


def add_cylinder(
    mesh: BMesh, start: Vec3, end: Vec3, radius: float, material: int, *,
    end_radius: float | None = None, sides: int = 16, start_material: int | None = None,
    end_material: int | None = None, phase: float = 0.0, smooth: bool = False,
) -> list[list[BMVert]]:
    """Return start and end rings of a capped cylinder or frustum between centres."""
    return add_tube(mesh, (start, end), (radius, radius if end_radius is None else end_radius),
                    sides=sides, material=material, start_material=start_material,
                    end_material=end_material, phase=phase, smooth=smooth)


def add_box(
    mesh: BMesh, center: Vec3, size: Vec3, material: int, *,
    rotation: Matrix | Quaternion | None = None, smooth: bool = False,
) -> list[BMVert]:
    """Return eight corners, bottom then top, each CCW from local (-X, -Y)."""
    center = _vector(center, "center")
    size = _vector(size, "size")
    for dimension in size:
        _size(dimension, "size dimension")
    _material(material)
    if isinstance(rotation, Quaternion):
        if not all(map(isfinite, rotation)) or not rotation.magnitude:
            raise ValueError("rotation quaternion must be finite and nonzero")
        rotation = rotation.normalized().to_matrix()
    if rotation is None:
        rotation = Matrix.Identity(3)
    if (len(rotation), len(rotation[0])) != (3, 3) or not all(
        isfinite(value) for row in rotation for value in row
    ):
        raise ValueError("rotation must be a finite 3×3 rotation matrix or quaternion")
    identity = rotation.transposed() @ rotation
    if abs(rotation.determinant() - 1) > 1e-5 or any(
        abs(value - (row == col)) > 1e-5 for row, values in enumerate(identity) for col, value in enumerate(values)
    ):
        raise ValueError("rotation must be orthonormal and right-handed")
    hx, hy, hz = size * 0.5
    points = [_vector(center + rotation @ Vector((x, y, z)), "box corner")
              for z in (-hz, hz) for x, y in ((-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy))]
    _validate_sections((points[:4], points[4:]))
    vertices = [mesh.verts.new(point) for point in points]
    bottom, _, top = close_loft(mesh, (vertices[:4], vertices[4:]), material, smooth=smooth)
    bottom.smooth = top.smooth = smooth
    return vertices


def add_beam(
    mesh: BMesh, start: Vec3, end: Vec3, width: float, depth: float, material: int, *,
    up_hint: Vec3 = (0, 0, 1), roll: float = 0.0, smooth: bool = False,
) -> tuple[list[BMVert], list[BMVert]]:
    """Return the two end rings of a rectangular beam, width along X and depth along Y."""
    start, end = _vector(start, "start"), _vector(end, "end")
    _angle(roll, "roll")
    rotation = align_axis(end - start, up_hint) @ Matrix.Rotation(roll, 3, "Z")
    corners = add_box(mesh, start.lerp(end, 0.5), (width, depth, (end - start).length),
                      material, rotation=rotation, smooth=smooth)
    return corners[:4], corners[4:]


def add_ellipsoid(
    mesh: BMesh, center: Vec3, radii: Vec3, material: int, *, axis: Vec3 = (0, 0, 1),
    up_hint: Vec3 = (0, 1, 0), subdivisions: int = 2, smooth: bool = False,
) -> list[BMVert]:
    """Return new icosphere vertices, scaled by local semi-axes and oriented along axis."""
    radii = _vector(radii, "radii")
    for radius in radii:
        _size(radius, "radius")
    _count(subdivisions, "subdivisions", 1)
    _material(material)
    matrix = local_frame(center, axis, up_hint) @ Matrix.Diagonal((*radii, 1))
    vertices = bmesh.ops.create_icosphere(mesh, subdivisions=subdivisions, radius=1, matrix=matrix)["verts"]
    faces = dict.fromkeys(face for vertex in vertices for face in vertex.link_faces)
    for face in faces:
        face.material_index, face.smooth = material, smooth
    return vertices


def _panel_outline(points, direction):
    size = max(hypot(*(point - points[0])) for point in points)
    if not size or len({tuple(point) for point in points}) != len(points):
        raise ValueError("panel outline must contain distinct points")
    normal = _normal(points)
    if not normal.length or abs(normal.normalized().dot(direction)) <= 1e-6:
        raise ValueError("panel outline must enclose area transverse to the extrusion")
    if any(abs((point - points[0]).dot(normal.normalized())) > size * 0.15 for point in points):
        raise ValueError("panel outline must be approximately planar")

    basis = align_axis(direction).transposed()
    xy = [(basis @ (point - points[0])).xy for point in points]
    edges = list(pairwise([*xy, xy[0]]))
    epsilon = size * size * 1e-8

    def touches(a, b, c):
        return abs((b - a).cross(c - a)) <= epsilon and (c - a).dot(c - b) <= epsilon

    for i, (a, b) in enumerate(edges):
        if (b - a).length <= size * 1e-8:
            raise ValueError("panel outline has an edge parallel to the extrusion")
        for j in range(i + 2, len(edges)):
            if i == 0 and j == len(edges) - 1:
                continue
            c, d = edges[j]
            first = ((b - a).cross(c - a), (b - a).cross(d - a))
            second = ((d - c).cross(a - c), (d - c).cross(b - c))
            crosses = min(first) < -epsilon and max(first) > epsilon and min(second) < -epsilon and max(second) > epsilon
            if crosses or touches(a, b, c) or touches(a, b, d) or touches(c, d, a) or touches(c, d, b):
                raise ValueError("panel outline must be simple in projection along the extrusion")
    return normal


def add_panel(
    mesh: BMesh, outline: Iterable[Vec3], offset: Vec3, material: int, *,
    back_material: int | None = None, side_material: int | None = None,
) -> tuple[list[BMVert], list[BMVert]]:
    """Extrude a simple, approximately planar polygon. Return front and back in input order.

    Concave outlines and either input winding are supported. The offset must
    have a component normal to the outline.
    """
    sides = material if side_material is None else side_material
    back_index = material if back_material is None else back_material
    _material(material, sides, back_index)
    points = [_vector(point, "outline point") for point in outline]
    delta = _vector(offset, "offset")
    direction = _unit(delta, "offset")
    if len(points) < 3:
        raise ValueError("panel outline requires at least three points")
    normal = _panel_outline(points, direction)
    rear = [_vector(point + delta, "back outline point") for point in points]
    _validate_sections((points, rear))
    front, back = ([mesh.verts.new(point) for point in ring] for ring in (points, rear))
    rings = (front, back) if normal.dot(direction) > 0 else (front[::-1], back[::-1])
    close_loft(mesh, rings, sides, start_material=material, end_material=back_index)
    return front, back


def add_loft(
    mesh: BMesh, stations: Iterable[Sequence[float]], sides: int, material: int, *,
    start_material: int | None = None, end_material: int | None = None,
    phase: float = 0.0, smooth: bool = False,
) -> list[list[BMVert]]:
    """Return capped XY ellipses from (z, cx, cy, rx, ry) stations in caller order.

    Heights are monotonic in either direction. Equal heights support radial
    steps between nested sections; callers keep these sections from crossing.
    """
    angles = _angles(sides, phase)
    _material(material, *(i for i in (start_material, end_material) if i is not None))
    stations = list(stations)
    if len(stations) < 2 or any(len(station) != 5 for station in stations):
        raise ValueError("loft requires at least two (z, cx, cy, rx, ry) stations")
    sections = []
    for z, cx, cy, rx, ry in stations:
        _size(rx, "radius_x")
        _size(ry, "radius_y")
        sections.append([_vector((cx + rx * cos(a), cy + ry * sin(a), z), "loft point") for a in angles])
    heights = [station[0] for station in stations]
    ascending = heights[0] < heights[-1]
    if heights[0] == heights[-1] or heights != sorted(heights, reverse=not ascending):
        raise ValueError("loft heights must be monotonic with distinct endpoint heights")
    _validate_sections(sections)
    rings = [[mesh.verts.new(point) for point in section] for section in sections]
    ordered = rings if ascending else [ring[::-1] for ring in rings]
    close_loft(mesh, ordered, material, start_material=start_material, end_material=end_material, smooth=smooth)
    return rings


def add_lathe(
    mesh: BMesh, profile: Iterable[tuple[float, float]], material: int, *,
    origin: Vec3 = (0, 0, 0), axis: Vec3 = (0, 0, 1),
    sides: int = 24, phase: float = 0.0, caps: bool = True, smooth: bool = False,
) -> list[list[BMVert]]:
    """Revolve ordered (axial position, radius) stations; return rings or singleton poles.

    Profiles may step radially or turn back along the axis, but must not cross
    themselves or overlap their end caps. Only endpoints may have radius zero.
    """
    angles = _angles(sides, phase)
    frame = local_frame(origin, axis)
    _material(material)
    profile = list(profile)
    if len(profile) < 2:
        raise ValueError("lathe requires at least two profile stations")
    for i, (height, radius) in enumerate(profile):
        _angle(height, "axial position")
        _size(radius, "radius", allow_zero=True)
        if radius == 0 and 0 < i < len(profile) - 1:
            raise ValueError("zero-radius stations are only allowed at the ends")
    if any(a == b or a[1] == b[1] == 0 for a, b in pairwise(profile)):
        raise ValueError("adjacent lathe stations must form a surface")
    # The signed volume integral identifies the outside of a reversed profile.
    volume = sum((z2 - z1) * (r1 * r1 + r1 * r2 + r2 * r2)
                 for (z1, r1), (z2, r2) in pairwise(profile))
    if not volume and caps:
        raise ValueError("a capped lathe profile must enclose nonzero volume")
    ascending = volume > 0 or (not volume and profile[-1][1] < profile[0][1])
    if not ascending:
        angles = [angles[0] - (angle - angles[0]) for angle in angles]
    sections = []
    for height, radius in profile:
        vectors = (Vector((0, 0, height)),) if not radius else (
            Vector((radius * cos(a), radius * sin(a), height)) for a in angles
        )
        sections.append([_vector(frame @ v, "lathe point") for v in vectors])
    for a, b in pairwise(sections):
        if len(a) > 1 and len(b) > 1:
            _validate_sections((a, b))
    rings = [[mesh.verts.new(point) for point in section] for section in sections]
    for a, b in pairwise(rings):
        if len(a) == 1:
            faces = [mesh.faces.new((a[0], b[j], b[i])) for i, j in _edges(sides)]
        elif len(b) == 1:
            faces = [mesh.faces.new((a[i], a[j], b[0])) for i, j in _edges(sides)]
        else:
            faces = bridge_rings(mesh, a, b)
        for face in faces:
            face.material_index, face.smooth = material, smooth
    if caps:
        if len(rings[0]) > 1:
            mesh.faces.new(rings[0][::-1]).material_index = material
        if len(rings[-1]) > 1:
            mesh.faces.new(rings[-1]).material_index = material
    return rings


def _edges(count: int):
    return zip(range(count), (*range(1, count), 0), strict=True)


def add_torus(
    mesh: BMesh, center: Vec3, major_radius: float, minor_radius: float, material: int, *,
    axis: Vec3 = (0, 0, 1), major_segments: int = 24, minor_segments: int = 8,
    phase: float = 0.0, smooth: bool = False,
) -> list[list[BMVert]]:
    """Return centreline-ordered sections of a closed torus. Phase rotates the major sweep."""
    _count(major_segments, "major_segments")
    _count(minor_segments, "minor_segments")
    _size(major_radius, "major_radius")
    _size(minor_radius, "minor_radius")
    if major_radius <= minor_radius:
        raise ValueError("major_radius must exceed minor_radius")
    _material(material)
    # Keep the default Z-axis torus at X/Y phase zero.
    frame = local_frame(center, axis, (0, 1, 0))
    major, minor = _angles(major_segments, phase), _angles(minor_segments, 0)
    sections = []
    for angle in major:
        sections.append([_vector(frame @ Vector(((major_radius + minor_radius * cos(b)) * cos(angle),
                                                 (major_radius + minor_radius * cos(b)) * sin(angle),
                                                 -minor_radius * sin(b))), "torus point") for b in minor])
    _validate_sections([*sections, sections[0]])
    rings = [[mesh.verts.new(point) for point in section] for section in sections]
    for i, j in _edges(len(rings)):
        for face in bridge_rings(mesh, rings[i], rings[j]):
            face.material_index, face.smooth = material, smooth
    return rings


def polygon_direction(heading: float, sides: int) -> tuple[float, float]:
    """Sample the unit polygon by interpolating its adjacent vertices, CCW from +X.

    Heading selects an edge and its linear interpolation fraction. The result
    lies on that edge and generally points at a slightly different angle.
    """
    _count(sides, "sides")
    _angle(heading, "heading")
    step = tau / sides
    index = (heading % tau) / step
    first = floor(index)
    angle, weight = first * step, index - first
    return (cos(angle) * (1 - weight) + cos(angle + step) * weight,
            sin(angle) * (1 - weight) + sin(angle + step) * weight)


def sample_profile(stations: Sequence[Sequence[float]], at: float) -> tuple[float, ...]:
    """Interpolate columns after the coordinate in strictly increasing profile stations."""
    _angle(at, "profile coordinate")
    for first, second in pairwise(stations):
        start, end = first[0], second[0]
        if start >= end:
            raise ValueError("profile station coordinates must increase")
        if start <= at <= end:
            weight = (at - start) / (end - start)
            return tuple(a + (b - a) * weight for a, b in zip(first[1:], second[1:], strict=True))
    raise ValueError(f"profile coordinate {at} falls outside the stations")


def bevel_edges(mesh: BMesh, edges: Iterable[BMEdge], width: float, *, segments: int = 1):
    """Bevel selected manifold edges with a local offset in metres. Return new faces."""
    _count(segments, "segments", 1)
    if isinstance(width, bool) or not isinstance(width, (float, int)):
        raise ValueError("width must be a number")
    _size(width, "width")
    selected = list(edges)
    if not selected or any(not isinstance(e, BMEdge) or not e.is_valid for e in selected):
        raise ValueError("Select live BMesh edges")
    if len(set(selected)) != len(selected) or not set(selected).issubset(mesh.edges):
        raise ValueError("Select distinct edges belonging to this mesh")
    if any(not e.is_contiguous or e.calc_length() == 0 for e in selected):
        raise ValueError("Bevel needs nonzero, consistently wound manifold edges")
    mesh.normal_update()
    result = bmesh.ops.bevel(mesh, geom=selected, affect="EDGES", offset_type="OFFSET",
                             offset=width, segments=segments, profile=.5, clamp_overlap=True,
                             material=-1)
    mesh.normal_update()
    return tuple(result["faces"])


def mesh_object(
    name: str, source: BMesh, materials: Sequence[bpy.types.Material], *,
    pivot: Vec3 | None = None, recalculate_normals: bool = False,
) -> bpy.types.Object:
    """Link a mesh object in the active scene without taking BMesh ownership.

    Primitives already have outward winding. Recalculation is an explicit option
    for custom geometry. The caller owns source and is responsible for freeing it.
    """
    if any(not 0 <= face.material_index < max(1, len(materials)) for face in source.faces):
        raise ValueError("face material index exceeds the supplied material slots")
    pivot = _vector(pivot, "pivot") if pivot is not None else None
    if recalculate_normals:
        bmesh.ops.recalc_face_normals(source, faces=list(source.faces))
    mesh = bpy.data.meshes.new(name)
    for material in materials:
        mesh.materials.append(material)
    source.to_mesh(mesh)
    mesh.update()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    if pivot is not None:
        set_pivot(obj, pivot)
    return obj
