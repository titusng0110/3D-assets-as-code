"""Four hand-pleated Cantonese siu mai in an open bamboo steamer."""

from itertools import accumulate, pairwise, repeat
from math import cos, exp, hypot, pi, radians, sin, sqrt, tau
from pathlib import Path
from random import Random
import sys

import bpy  # Initialize Blender before importing bmesh or mathutils.
import bmesh
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from mathutils.geometry import delaunay_2d_cdt

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from lib.detail import bake_detail, edge_wear
from lib.geometry import add_ellipsoid, add_panel, add_ring, add_tube, bevel_edges, bridge_rings, close_loft, mesh_object
from lib.lod import export_lods
from lib.materials import pbr_material


CANE, HONEY, CUT, SEAM, LASH, PAPER, DOUGH, LIP, PORK, SHRIMP, MINCE, ROE, AMBER, CORAL = range(14)
FLOOR_Z = .0184
LINER_Z = FLOOR_Z + .00022
LINER_RADIUS = .0775

# Feet of the basket define Z=0. Coordinates are in metres.
# (height, radius, material of the strip leading to the next station)
BASKET = (
    (.0040, .0772, HONEY), (.0011, .0781, CUT), (0, .0792, CUT),
    (0, .0836, HONEY), (.0011, .0844, HONEY), (.0032, .0847, CANE),
    (.0112, .0848, CANE), (.0209, .0849, CANE), (.0225, .0849, SEAM),
    (.0230, .0842, SEAM), (.0237, .0842, HONEY), (.0243, .0849, CANE),
    (.0340, .0848, CANE), (.0410, .0847, CANE), (.0430, .0847, SEAM),
    (.0436, .0843, HONEY), (.0470, .0843, HONEY), (.0481, .0840, CUT),
    (.0484, .0818, CANE), (.0528, .0818, CUT), (.0533, .08145, CUT),
    (.0533, .0800, CUT), (.0528, .07955, CANE), (.0400, .0792, CANE),
    (.0273, .0788, CANE), (.0214, .0783, HONEY), (.0147, .0775, HONEY),
)
BASKET_SECTIONS = {
    0: range(len(BASKET)),
    2: (0, 2, 3, 5, 8, 9, 11, 14, 15, 17, 18, 20, 21, 23, 26),
    3: (0, 2, 3, 5, 8, 9, 11, 17, 18, 20, 21, 26),
}
SPLICES = (3.92, 5.42)
# X, Y, wrapper radius, height, hand-pleat count, and random seed.
SIU_MAI = (
    (-.031, -.0265, .0219, .0326, 8, 721),
    (.027, -.0300, .0228, .0368, 7, 131),
    (-.025, .0330, .0214, .0392, 8, 538),
    (.031, .0250, .0223, .0351, 9, 391),
)


def palette():
    return (
        pbr_material("Split bamboo", "CFA975", roughness=.62, surface="bamboo", wear_color="F1D39F"),
        pbr_material("Toasted bamboo", "AC8051", roughness=.64, surface="bamboo", wear_color="DEB481"),
        pbr_material("Pale bamboo rim", "E3C490", roughness=.58, surface="bamboo", wear_color="F7D9A8"),
        pbr_material("Bamboo overlap seam", "906138", roughness=.68, surface="bamboo"),
        pbr_material("Rattan stitching", "6A4430", roughness=.71, surface="bamboo"),
        pbr_material("Steamer parchment", "F4EFE4", roughness=.86, surface="parchment", double_sided=True),
        pbr_material("Golden wonton wrapper", "EBAA25", roughness=.57, surface="dumpling_wrapper"),
        pbr_material("Folded wrapper lip", "F1BE42", roughness=.55, surface="dumpling_wrapper"),
        pbr_material("Steamed pork filling", "CAA18C", roughness=.46, surface="minced_filling"),
        pbr_material("Pale shrimp and fat", "E6C2A7", roughness=.43, surface="minced_filling"),
        pbr_material("Pink mince", "C98F7A", roughness=.44, surface="minced_filling"),
        pbr_material("Shrimp roe", "E6550E", roughness=.34),
        pbr_material("Amber shrimp roe", "F78213", roughness=.32),
        pbr_material("Coral shrimp roe", "CB3B15", roughness=.38),
    )


def basket_wall(mesh, level, uv):
    profile = tuple(BASKET[i] for i in BASKET_SECTIONS[level])
    sides = {0: 96, 2: 40, 3: 24}[level]
    angles = [tau*i/sides for i in range(sides)]
    if level == 0:
        angles = sorted((*angles, *(a+offset for a in SPLICES for offset in (-.009, 0, .21))))
    ring_size = len(angles)
    rings = []
    for index, (z, r, _) in zip(BASKET_SECTIONS[level], profile, strict=True):
        if level == 0 and 5 <= index <= 14:
            start = SPLICES[int(index >= 11)]
            radii = [r + .00064*max(0, 1-((angle-start) % tau)/.21) for angle in angles]
        else:
            radii = repeat(r, ring_size)
        rings.append(add_ring(mesh, angles, radii, z))
    widths = accumulate(hypot(b[0]-a[0], b[1]-a[1]) for a, b in pairwise((*profile, profile[0])))
    v0 = 0.0
    for (a, b), (_, _, material), v1 in zip(pairwise((*rings, rings[0])), profile, widths, strict=True):
        for i, face in enumerate(bridge_rings(mesh, a, b)):
            face.material_index, face.smooth = material, True
            # Three repeats around the cane, with the grain following the bent strip.
            j = (i+1) % ring_size
            u0, u1 = .51*angles[i]/tau, .51*angles[j]/tau if j else .51
            mapping = dict(zip((a[i], a[j], b[j], b[i]),
                               ((u0, v0), (u1, v0), (u1, v1), (u0, v1)), strict=True))
            for loop in face.loops:
                loop[uv].uv = mapping[loop.vert]
        v0 = v1


def add_base_slats(mesh, level, uv):
    span = .0794
    count = 13 if level < 3 else 9
    pitch = .151/count
    for i in range(count):
        middle = pitch*(i-(count-1)/2)
        a, b = middle-.42*pitch, middle+.42*pitch
        ra, rb = sqrt(span**2-a**2), sqrt(span**2-b**2)
        material = (CANE, CUT, CANE, HONEY)[i % 4]
        top, _ = add_panel(mesh, ((a, -ra, FLOOR_Z), (b, -rb, FLOOR_Z),
                         (b, rb, FLOOR_Z), (a, ra, FLOOR_Z)),
                         (0, 0, -.0044), material, back_material=material, side_material=HONEY)
        if level == 0:
            edges = [mesh.edges.get((x, y)) for x, y in pairwise((*top, top[0]))]
            bevel_edges(mesh, edges, .00055)
    for y in (-.035, .035):
        x = sqrt(span**2-(abs(y)+.003)**2) + .0015
        z = FLOOR_Z-.0042
        add_panel(mesh, ((-x, y-.003, z), (x, y-.003, z),
                         (x, y+.003, z), (-x, y+.003, z)), (0, 0, -.004), HONEY)
    # The split boards run along Y, the two pins supporting them run along X.
    for face in mesh.faces:
        across_pins = face.calc_center_median().z < FLOOR_Z-.0043
        for loop in face.loops:
            x, y, z = loop.vert.co
            loop[uv].uv = (x, y+z) if across_pins else (y, x+z)


def add_lashes(mesh, level):
    # Stitch the ends of each bent strip through the side, below the lip.
    for seam, base in zip(SPLICES, (.0124, .0327), strict=True):
        for lift in (-.0031, .0015, .0055) if level == 0 else (0,):
            z = base+lift
            arc = ((-.041, .0845, z-.0015), (-.021, .0857, z-.0008),
                   (.022, .0858, z+.0010), (.040, .0851, z+.0016))
            points = [(r*cos(seam+a), r*sin(seam+a), h) for a, r, h in arc]
            add_tube(mesh, points, repeat(.00048, len(points)), sides=6 if level == 0 else 4,
                     material=LASH, smooth=True)


def build_basket(level, materials):
    mesh = bmesh.new()
    try:
        uv = mesh.loops.layers.uv.new("UVMap")
        add_base_slats(mesh, level, uv)
        basket_wall(mesh, level, uv)
        if level < 3:
            add_lashes(mesh, level)
        wear = None
        if level == 0:
            edges = [edge for edge in mesh.edges
                     if all(v.co.xy.length > .081 and v.co.z < .006 for v in edge.verts)]
            wear = edge_wear(mesh, edges, .0016, min_angle=radians(14), strength=.55, seed=24)
        basket = mesh_object("Bamboo Steamer", mesh, materials)
        return basket, wear
    finally:
        mesh.free()


def paper_height(x, y):
    r = hypot(x, y)/LINER_RADIUS
    wave = .00023*(1 + sin(129*x+55*y)*cos(175*y-27*x))
    edge = r**8*(.0010+.0014*sin(82*x+57*y)**2)
    return LINER_Z + wave + edge


def build_liner(level, materials):
    """Constrain the triangulation to the sheet edge and actual perforations."""
    mesh = bmesh.new()
    try:
        sides = {0: 104, 2: 48, 3: 24}[level]
        points = []
        for i in range(sides):
            a = tau*i/sides
            r = LINER_RADIUS*(1+.010*sin(9*a+.4)+.007*cos(15*a))
            points.append(Vector((r*cos(a), r*sin(a))))
        boundaries = [tuple(range(sides))]
        rim_holes = tuple((.065*cos(tau*i/16+.18), .065*sin(tau*i/16+.18)) for i in range(16))
        inner_holes = ((0, 0), (-.023, 0), (.024, .0006), (.001, .027), (-.001, -.026))
        holes = (*rim_holes[::2 if level == 3 else 1], *inner_holes)
        hole_sides = {0: 16, 2: 8, 3: 6}[level]
        for i, (x, y) in enumerate(holes):
            radius = .00225+.00034*sin(i*2.2)
            boundaries.append(tuple(range(len(points), len(points)+hole_sides)))
            points.extend(Vector((x+radius*cos(tau*j/hole_sides), y+radius*sin(tau*j/hole_sides)))
                          for j in range(hole_sides))
        spacing = {0: .0052, 2: .011, 3: .020}[level]
        extent = int(LINER_RADIUS/spacing)
        for row in range(-extent, extent+1):
            for column in range(-extent, extent+1):
                x, y = spacing*(column+.5*(row % 2)), spacing*row
                if hypot(x, y) < LINER_RADIUS*.98 and all(hypot(x-a, y-b) > .003 for a, b in holes):
                    points.append(Vector((x, y)))

        patch, _, triangles, _, _, origins = delaunay_2d_cdt(points, [], boundaries, 1, 1e-7)
        vertices = [mesh.verts.new((x, y, paper_height(x, y))) for x, y in patch]
        uv = mesh.loops.layers.uv.new("UVMap")
        for corners, source in zip(triangles, origins, strict=True):
            if source != [0]:
                continue
            face = mesh.faces.new([vertices[i] for i in corners])
            face.material_index, face.smooth = PAPER, True
            face.normal_update()
            if face.normal.z < 0:
                face.normal_flip()
            for loop in face.loops:
                loop[uv].uv = loop.vert.co.xy
        return mesh_object("Steam Paper", mesh, materials)
    finally:
        mesh.free()


# (Fraction of height, broad radius, amplitude of the pleat, inner-lip inset).
WRAPPER = (
    (.00, .69, .014, 0), (.04, .81, .033, 0), (.15, .92, .049, 0),
    (.29, .992, .080, 0), (.49, .96, .116, 0), (.66, .876, .156, 0),
    (.77, .891, .195, 0), (.845, .92, .225, 0), (.904, .973, .249, 0),
    (.948, .995, .251, 0), (.957, .987, .244, .041), (.936, .980, .239, .071),
    (.864, .933, .213, .068), (.734, .891, .156, .062), (.550, .867, .079, .065),
)
WRAPPER_SECTIONS = {
    0: range(len(WRAPPER)),
    2: (0, 2, 4, 5, 7, 9, 10, 11, 13, 14),
    3: (0, 2, 4, 6, 9, 10, 11, 14),
}
# Some loose corners curl back over the upper wrapper while others turn in.
# Each pair describes the amount of radial travel and downward roll at a station.
LIP_CURL = (
    (0, 0), (0, 0), (0, 0), (0, 0), (0, 0), (0, 0), (0, 0),
    (.035, 0), (.080, -.008), (.220, .117), (.219, .117), (.190, .113),
    (.086, .043), (.017, 0), (0, 0),
)


def hand_pleats(rng, count, steps, phase):
    weights = [rng.uniform(.53, 1.49) for _ in range(count)]
    total = sum(weights)
    previous = 0.0
    for width in (w/total for w in weights):
        depth = rng.uniform(.37, 1.36)
        lift = rng.uniform(.024, .23)
        skew = rng.uniform(-.39, .39)
        curl = rng.uniform(-.63, 1.09)
        for i in range(steps):
            t = i/steps
            angle = phase + tau*(previous + width*(t-.123*sin(tau*t)))
            arch = sin(pi*t)
            rib = arch**1.55*(1 + skew*sin(tau*t))
            yield angle, rib*depth, arch**1.25*lift, skew*arch*width, curl*arch**1.7
        previous += width


def add_wrapper(mesh, center, radius, height, pleats, level, phase, uv):
    cx, cy, base = center
    indices = WRAPPER_SECTIONS[level]
    rows = []
    for index in indices:
        z, body, fold, inset = WRAPPER[index]
        radial_curl, rolled_down = LIP_CURL[index]
        ring = []
        for angle, rib, flare, skew, curl in pleats:
            twist = .19*z + .11*sin(3*angle+phase)*z*z + skew*z*z
            turned = angle + twist
            irregular = .068*cos(2*angle+phase) + .048*cos(3*angle-.83*phase)
            wrinkle = .052*rib*sin(17*z+6*angle+phase)*sin(pi*z)
            wide = radius*(body-inset + fold*rib + irregular + radial_curl*curl
                           + wrinkle + .027*sin(3*angle+9*z+phase))
            rim = z - rolled_down*curl + z**2*(.083*sin(angle+phase)
                                             + z*(flare+.049*sin(3*angle)+.025*cos(5*angle)))
            lean = .14*radius*z*z
            ring.append(mesh.verts.new((cx+lean*cos(phase)+wide*cos(turned),
                                        cy+lean*sin(phase)+wide*sin(turned), base+height*rim)))
        rows.append(ring)

    _, walls, _ = close_loft(mesh, rows, DOUGH, smooth=True)
    sides = len(pleats)
    for j, faces in enumerate(walls):
        for i, face in enumerate(faces):
            if indices[j] >= 9:
                face.material_index = LIP
            a, b = i, (i+1) % sides
            u0, u1 = radius*tau*i/sides, radius*tau*(i+1)/sides
            v0 = height*(WRAPPER[indices[j]][0] if indices[j] <= 9 else 1.93-WRAPPER[indices[j]][0])
            v1 = height*(WRAPPER[indices[j+1]][0] if indices[j+1] <= 9 else 1.93-WRAPPER[indices[j+1]][0])
            coords = dict(zip((rows[j][a], rows[j][b], rows[j+1][b], rows[j+1][a]),
                              ((u0, v0), (u1, v0), (u1, v1), (u0, v1)), strict=True))
            for loop in face.loops:
                loop[uv].uv = coords[loop.vert]
    # Sample the actual inner walls where the surface of the filling meets the wrapper.
    inner = [row for index, row in reversed(tuple(zip(indices, rows, strict=True))) if index >= 11]
    mouth = []
    for j, (angle, *_) in enumerate(pleats):
        target = min(base+height*(.885+.048*sin(angle+phase)+.031*sin(4*angle+.6)),
                     inner[-1][j].co.z-.00055)
        for lower, upper in pairwise(inner):
            a, b = lower[j].co, upper[j].co
            if a.z <= target <= b.z:
                point = a.lerp(b, (target-a.z)/(b.z-a.z))
                inset = Vector((point.x-cx, point.y-cy, 0)).normalized()*.00017
                mouth.append(point-inset)
                break
        else:
            raise ValueError("Filling edge falls outside the wrapper's inner wall")
    return mouth


def filling_height(x, y, phase):
    """A compressed, moist mince surface with rounded chunks at several scales."""
    radial = min(1, hypot(x, y))
    large = sin(9*x+3*y+phase)*cos(10*y+4*x-.7*phase)
    medium = cos(21*x-14*y+phase)*sin(17*y+9*x-.8*phase)
    fine = sin(43*x+27*y+phase)*cos(39*y-14*x)
    rough = .038*large + .024*medium + .014*fine
    return .895 + .079*(1-radial**2) + rough*(1-.5*radial)


def add_filling(mesh, center, radius, height, mouth, level, phase, uv):
    cx, cy, base = center
    rings = []
    steps = {0: 19, 2: 6, 3: 3}[level]
    for i in range(steps+1):
        distance = 1 if i <= 1 else (steps+1-i)/steps
        row = []
        for edge in mouth:
            t = .72 if i == 0 else distance
            x, y = t*(edge.x-cx), t*(edge.y-cy)
            height_at = base+height*filling_height(x/radius, y/radius, phase)
            z = base+height*.58 if i == 0 else height_at + (edge.z-height_at)*distance**5
            row.append(mesh.verts.new((cx+x, cy+y, z)))
        rings.append(row)
    _, walls, cap = close_loft(mesh, rings, PORK, smooth=True)
    mesh.faces.remove(cap)
    peak = mesh.verts.new((cx, cy, base+height*filling_height(0, 0, phase)))
    top = []
    for a, b in pairwise((*rings[-1], rings[-1][0])):
        face = mesh.faces.new((a, b, peak))
        face.material_index, face.smooth = PORK, True
        top.append(face)
    for j, faces in enumerate(walls[1:], 1):
        top.extend(faces)
        for i, face in enumerate(faces):
            if level == 0:
                angle = tau*i/len(mouth)
                field = sin(5*angle+j*.46)*cos(4*angle-j*.61)
                if field > .75:
                    face.material_index = SHRIMP
                elif field < -.81:
                    face.material_index = MINCE
    vertices = [v for row in rings[1:] for v in row] + [peak]
    ids = {vert: i for i, vert in enumerate(vertices)}
    for face in top:
        for loop in face.loops:
            loop[uv].uv = (loop.vert.co.x-cx, loop.vert.co.y-cy)
    return BVHTree.FromPolygons([v.co for v in vertices], [[ids[v] for v in f.verts] for f in top])


def add_mince_and_roe(mesh, center, radius, height, level, phase, rng, filling):
    cx, cy, base = center
    down = Vector((0, 0, -1))

    def seat(x, y):
        point, _, _, _ = filling.ray_cast(Vector((cx+x, cy+y, base+height*1.5)), down)
        return point

    # Low islands of chopped shrimp and meat sit partly inside the mince.
    shape_rng = Random(round(phase*1234))
    for i in range(27):
        angle = tau*rng.random()
        radial = rng.uniform(.22, .80)
        x, y = radial*cos(angle), radial*sin(angle)
        width, length, depth = rng.uniform(.0011, .0030), rng.uniform(.0009, .0023), rng.uniform(.0008, .0017)
        material = rng.choice((PORK, SHRIMP, SHRIMP, MINCE))
        if i < {0: 27, 2: 5, 3: 0}[level]:
            point = seat(radius*x, radius*y)
            if point is None:
                continue
            anchor = point + down*.00042
            bits = add_ellipsoid(mesh, anchor, (width, length, depth), material, axis=(.21, -.28, 1),
                                 subdivisions=2 if level == 0 else 1, smooth=True)
            for vertex in bits:
                vertex.co = anchor+(vertex.co-anchor)*shape_rng.uniform(.82, 1.13)

    roe_rng = Random(round(phase*10000))
    ox, oy = roe_rng.uniform(-.0025, .0025), roe_rng.uniform(-.0029, .0029)
    lower, upper = {0: (42, 22), 2: (16, 7), 3: (6, 2)}[level]
    for count, spread, lift in ((lower, .0045, 0), (upper, .0029, .00095)):
        for i in range(count):
            angle = i*pi*(3-sqrt(5)) + phase + roe_rng.uniform(-.25, .25)
            distance = spread*sqrt((i+.52)/count)*roe_rng.uniform(.90, 1.09)
            x, y = ox+distance*cos(angle), oy+distance*sin(angle)
            point = seat(x, y)
            bead = roe_rng.uniform(.00060, .00101) * {0: 1, 2: 1.27, 3: 1.58}[level]
            pigment = roe_rng.choice((ROE, ROE, ROE, AMBER, CORAL))
            add_ellipsoid(mesh, point - down*(lift+bead*.47),
                          (bead, bead*roe_rng.uniform(.82, 1.12), bead*.86), pigment,
                          subdivisions=2 if level == 0 and i % 3 == 0 else 1, smooth=True)


def build_dumpling(number, spec, level, materials):
    x, y, radius, height, fold_count, seed = spec
    center = (x, y, paper_height(x, y)-.00019)
    rng = Random(seed)
    phase = rng.uniform(0, tau)
    steps = {0: 18, 2: 5, 3: 2}[level]
    pleats = tuple(hand_pleats(rng, fold_count, steps, phase))
    mesh = bmesh.new()
    try:
        uv = mesh.loops.layers.uv.new("UVMap")
        mouth = add_wrapper(mesh, center, radius, height, pleats, level, phase, uv)
        filling = add_filling(mesh, center, radius, height, mouth, level, phase, uv)
        add_mince_and_roe(mesh, center, radius, height, level, phase, rng, filling)
        return mesh_object(f"Siu Mai {number:02d}", mesh, materials, pivot=center)
    finally:
        mesh.free()


def build_asset(level):
    materials = palette()
    basket, wear = build_basket(level, materials)
    paper = build_liner(level, materials)
    food = [build_dumpling(i, spec, level, materials) for i, spec in enumerate(SIU_MAI, 1)]
    bake_detail((basket, paper, *food), .011, samples=24 if level == 0 else 14,
                strength=.54, bias=.00008, wear={basket: wear} if wear is not None else None)


if __name__ == "__main__":
    export_lods(Path(__file__), build_asset, levels=(0, 2, 3))
