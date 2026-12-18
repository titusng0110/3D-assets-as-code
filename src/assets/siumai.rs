//! Four hand-pleated Cantonese siu mai in a slatted bamboo steamer.
use blender::mathutils::{bvhtree::BVHTree, geometry::delaunay_2d_cdt};
use pipeline::prelude::*;
use std::f32::consts::{PI, TAU};

const CANE: usize = 0;
const HONEY: usize = 1;
const CUT: usize = 2;
const SEAM: usize = 3;
const LASH: usize = 4;
const PAPER: usize = 5;
const DOUGH: usize = 6;
const LIP: usize = 7;
const PORK: usize = 8;
const SHRIMP: usize = 9;
const MINCE: usize = 10;
const ROE: usize = 11;
const AMBER: usize = 12;
const CORAL: usize = 13;
const FLOOR_Z: f32 = 0.0184;
const LINER_Z: f32 = FLOOR_Z + 0.00022;
const LINER_RADIUS: f32 = 0.0775;
const SPLICES: [f32; 2] = [3.92, 5.42];

fn palette() -> Result<Vec<Material>> {
    #[rustfmt::skip]
    let finishes = [
       ("Split bamboo", "CFA975", 0.62, Some("bamboo"), Some("F1D39F")),
       ("Toasted bamboo", "AC8051", 0.64, Some("bamboo"), Some("DEB481")),
       ("Pale bamboo rim", "E3C490", 0.58, Some("bamboo"), Some("F7D9A8")),
       ("Bamboo overlap seam", "906138", 0.68, Some("bamboo"), None),
       ("Rattan stitching", "6A4430", 0.71, Some("bamboo"), None),
       ("Steamer parchment", "F4EFE4", 0.86, Some("parchment"), None),
       ("Golden wonton wrapper", "EBAA25", 0.57, Some("dumpling_wrapper"), None),
       ("Folded wrapper lip", "F1BE42", 0.55, Some("dumpling_wrapper"), None),
       ("Steamed pork filling", "CAA18C", 0.46, Some("minced_filling"), None),
       ("Pale shrimp and fat", "E6C2A7", 0.43, Some("minced_filling"), None),
       ("Pink mince", "C98F7A", 0.44, Some("minced_filling"), None),
       ("Shrimp roe", "E6550E", 0.34, None, None),
       ("Amber shrimp roe", "F78213", 0.32, None, None),
       ("Coral shrimp roe", "CB3B15", 0.38, None, None),
    ];
    finishes
        .into_iter()
        .enumerate()
        .map(|(i, (name, color, roughness, surface, wear_color))| {
            pbr_material(
                name,
                color,
                MaterialArgs {
                    roughness,
                    surface,
                    wear_color,
                    double_sided: i == PAPER,
                    ..Default::default()
                },
            )
        })
        .collect()
}

// Each profile station gives height, radius and material to the next station.
#[rustfmt::skip]
const BASKET:[(f32,f32,usize);27]=[
    (0.0040, 0.0772, HONEY), (0.0011, 0.0781, CUT), (0., 0.0792, CUT),
    (0., 0.0836, HONEY), (0.0011, 0.0844, HONEY), (0.0032, 0.0847, CANE),
    (0.0112, 0.0848, CANE), (0.0209, 0.0849, CANE), (0.0225, 0.0849, SEAM),
    (0.0230, 0.0842, SEAM), (0.0237, 0.0842, HONEY), (0.0243, 0.0849, CANE),
    (0.0340, 0.0848, CANE), (0.0410, 0.0847, CANE), (0.0430, 0.0847, SEAM),
    (0.0436, 0.0843, HONEY), (0.0470, 0.0843, HONEY), (0.0481, 0.0840, CUT),
    (0.0484, 0.0818, CANE), (0.0528, 0.0818, CUT), (0.0533, 0.08145, CUT),
    (0.0533, 0.0800, CUT), (0.0528, 0.07955, CANE), (0.0400, 0.0792, CANE),
    (0.0273, 0.0788, CANE), (0.0214, 0.0783, HONEY), (0.0147, 0.0775, HONEY),
];

/// Both the wrapper and the bamboo use continuous UVs around a closed ring.
/// The last quad ends at the full tile length rather than interpolating back to zero.
fn strip_uv(mesh: &mut BMesh, face: usize, uv: usize, [u0, u1]: [f32; 2], [v0, v1]: [f32; 2]) {
    for (&corner, [u, v]) in
        mesh.faces[face]
            .loops
            .iter()
            .zip([[u0, v0], [u1, v0], [u1, v1], [u0, v1]])
    {
        mesh.loops[corner][uv].uv = Vec2::new(u, v);
    }
}

fn basket_wall(mesh: &mut BMesh, lod: u8, uv: usize) -> Result<()> {
    let (sides, indices): (usize, Vec<usize>) = match lod {
        0 => (96, (0..BASKET.len()).collect()),
        2 => (
            40,
            vec![0, 2, 3, 5, 8, 9, 11, 14, 15, 17, 18, 20, 21, 23, 26],
        ),
        _ => (24, vec![0, 2, 3, 5, 8, 9, 11, 17, 18, 20, 21, 26]),
    };
    let mut angles: Vec<_> = (0..sides).map(|i| TAU * i as f32 / sides as f32).collect();
    if lod == 0 {
        for seam in SPLICES {
            angles.extend([seam - 0.009, seam, seam + 0.21]);
        }
        angles.sort_by(f32::total_cmp);
    }
    let mut rings = Vec::with_capacity(indices.len());
    for &index in &indices {
        let (z, r, _) = BASKET[index];
        let mut radii = vec![r; angles.len()];
        if lod == 0 && (5..=14).contains(&index) {
            let start = SPLICES[usize::from(index >= 11)];
            for (r, &a) in radii.iter_mut().zip(&angles) {
                *r += 0.00064 * (1. - (a - start).rem_euclid(TAU) / 0.21).max(0.);
            }
        }
        rings.push(add_ring(mesh, &angles, &radii, z)?);
    }
    let mut v0 = 0.;
    for row in 0..rings.len() {
        let next = (row + 1) % rings.len();
        let (z0, r0, material) = BASKET[indices[row]];
        let (z1, r1, _) = BASKET[indices[next]];
        let v1 = v0 + (z1 - z0).hypot(r1 - r0);
        for (i, face) in bridge_rings(mesh, &rings[row], &rings[next])?
            .into_iter()
            .enumerate()
        {
            mesh.faces[face].material_index = material;
            mesh.faces[face].smooth = true;
            let u0 = 0.51 * angles[i] / TAU;
            let u1 = 0.51 * angles.get(i + 1).copied().unwrap_or(TAU) / TAU;
            strip_uv(mesh, face, uv, [u0, u1], [v0, v1]);
        }
        v0 = v1;
    }
    Ok(())
}

fn add_base_slats(mesh: &mut BMesh, lod: u8, uv: usize) -> Result<()> {
    let span: f32 = 0.0794;
    let count = if lod < 3 { 13 } else { 9 };
    let pitch = 0.151 / count as f32;
    for i in 0..count {
        let middle = pitch * (i as f32 - (count - 1) as f32 / 2.);
        let (a, b) = (middle - 0.42 * pitch, middle + 0.42 * pitch);
        let ra = (span * span - a * a).sqrt();
        let rb = (span * span - b * b).sqrt();
        let material = [CANE, CUT, CANE, HONEY][i % 4];
        let outline = [(a, -ra), (b, -rb), (b, rb), (a, ra)].map(|(x, y)| Vec3::new(x, y, FLOOR_Z));
        let (top, _) = add_panel(
            mesh,
            &outline,
            Vec3::NEG_Z * 0.0044,
            material,
            Some(material),
            Some(HONEY),
        )?;
        if lod == 0 {
            let mut edges = Vec::new();
            for j in 0..top.len() {
                edges.push(
                    mesh.edges
                        .get([top[j], top[(j + 1) % top.len()]])
                        .ok_or("Missing slat edge")?,
                );
            }
            bevel_edges(mesh, &edges, 0.00055, 1)?;
        }
    }
    for y in [-0.035_f32, 0.035] {
        let x = (span * span - (y.abs() + 0.003).powi(2)).sqrt() + 0.0015;
        let outline = [
            (-x, y - 0.003),
            (x, y - 0.003),
            (x, y + 0.003),
            (-x, y + 0.003),
        ]
        .map(|(x, y)| Vec3::new(x, y, FLOOR_Z - 0.0042));
        add_panel(mesh, &outline, Vec3::NEG_Z * 0.004, HONEY, None, None)?;
    }
    // Split boards run along Y and the two pins supporting them run along X.
    for face in mesh.faces.iter() {
        let across_pins = face.calc_center_median(mesh).z < FLOOR_Z - 0.0043;
        for &id in &face.loops {
            let [x, y, z] = mesh.verts[mesh.loops[id].vert].co.to_array();
            mesh.loops[id][uv].uv = if across_pins {
                Vec2::new(x, y + z)
            } else {
                Vec2::new(y, x + z)
            };
        }
    }
    Ok(())
}

fn add_lashes(mesh: &mut BMesh, lod: u8) -> Result<()> {
    let lifts: &[f32] = if lod == 0 {
        &[-0.0031, 0.0015, 0.0055]
    } else {
        &[0.]
    };
    for (seam, base) in SPLICES.into_iter().zip([0.0124, 0.0327]) {
        for &lift in lifts {
            let z = base + lift;
            let arc = [
                (-0.041, 0.0845, z - 0.0015),
                (-0.021, 0.0857, z - 0.0008),
                (0.022, 0.0858, z + 0.0010),
                (0.040, 0.0851, z + 0.0016),
            ];
            let points =
                arc.map(|(a, r, h)| Vec3::new(r * (seam + a).cos(), r * (seam + a).sin(), h));
            add_tube(
                mesh,
                &points,
                &[0.00048; 4],
                if lod == 0 { 6 } else { 4 },
                LASH,
                None,
                None,
                0.,
                true,
            )?;
        }
    }
    Ok(())
}

fn build_basket(lod: u8, materials: &[Material]) -> Result<(Object, Option<Vec<f32>>)> {
    let mut mesh = bmesh::new();
    let uv = mesh.loops.layers.uv.verify();
    add_base_slats(&mut mesh, lod, uv)?;
    basket_wall(&mut mesh, lod, uv)?;
    if lod < 3 {
        add_lashes(&mut mesh, lod)?;
    }
    let wear = if lod == 0 {
        let edges: Vec<_> = mesh
            .edges
            .iter()
            .filter(|edge| {
                edge.verts.iter().all(|&id| {
                    let co = mesh.verts[id].co;
                    co.truncate().length() > 0.081 && co.z < 0.006
                })
            })
            .map(|e| e.id)
            .collect();
        Some(edge_wear(
            &mut mesh,
            &edges,
            0.0016,
            WearArgs {
                min_angle: 14_f32.to_radians(),
                strength: 0.55,
                seed: 24,
                ..Default::default()
            },
        )?)
    } else {
        None
    };
    Ok((
        mesh_object("Bamboo Steamer", &mut mesh, materials, None, false)?,
        wear,
    ))
}

fn paper_height(p: Vec2) -> f32 {
    let [x, y] = p.to_array();
    let r = p.length() / LINER_RADIUS;
    let wave = 0.00023 * (1. + (129. * x + 55. * y).sin() * (175. * y - 27. * x).cos());
    let edge = r.powi(8) * (0.0010 + 0.0014 * (82. * x + 57. * y).sin().powi(2));
    LINER_Z + wave + edge
}

fn build_liner(lod: u8, materials: &[Material]) -> Result<Object> {
    // Classify grid points before casting to Blender storage precision. At
    // the 3 mm clearance boundary a float32 subtraction can add an extra site.
    use glam::DVec2;
    use std::f64::consts::TAU;
    let (sides, hole_sides, spacing) = match lod {
        0 => (104, 16, 0.0052),
        2 => (48, 8, 0.011),
        _ => (24, 6, 0.020),
    };
    let mut points = Vec::new();
    for i in 0..sides {
        let a = TAU * i as f64 / sides as f64;
        let r =
            f64::from(LINER_RADIUS) * (1. + 0.010 * (9. * a + 0.4).sin() + 0.007 * (15. * a).cos());
        points.push((r * DVec2::from_angle(a)).as_vec2());
    }
    let mut boundaries: Vec<Vec<usize>> = vec![(0..sides).collect()];
    let mut holes: Vec<DVec2> = (0..16)
        .step_by(if lod == 3 { 2 } else { 1 })
        .map(|i| 0.065 * DVec2::from_angle(TAU * i as f64 / 16. + 0.18))
        .collect();
    holes.extend(
        [
            [0., 0.],
            [-0.023, 0.],
            [0.024, 0.0006],
            [0.001, 0.027],
            [-0.001, -0.026],
        ]
        .map(DVec2::from_array),
    );
    for (i, &p) in holes.iter().enumerate() {
        let radius = 0.00225 + 0.00034 * (i as f64 * 2.2).sin();
        boundaries.push((points.len()..points.len() + hole_sides).collect());
        for j in 0..hole_sides {
            points.push(
                (p + radius * DVec2::from_angle(TAU * j as f64 / hole_sides as f64)).as_vec2(),
            );
        }
    }
    let extent = (f64::from(LINER_RADIUS) / spacing) as i32;
    for row in -extent..=extent {
        for col in -extent..=extent {
            let p = spacing * DVec2::new(col as f64 + 0.5 * row.rem_euclid(2) as f64, row as f64);
            if p.length() < f64::from(LINER_RADIUS) * 0.98
                && holes.iter().all(|&hole| p.distance(hole) > 0.003)
            {
                points.push(p.as_vec2());
            }
        }
    }
    // All boundaries are positive input faces. Select the outer sheet alone,
    // omitting any triangle that also belongs to a perforation.
    let (patch, _, triangles, _, _, origins) = delaunay_2d_cdt(&points, &[], &boundaries, 1, 1e-7)?;
    let mut mesh = bmesh::new();
    let vertices: Vec<_> = patch
        .iter()
        .map(|&p| mesh.verts.new(p.extend(paper_height(p))))
        .collect();
    let uv = mesh.loops.layers.uv.verify();
    for (corners, source) in triangles.iter().zip(origins) {
        if source != [0] {
            continue;
        }
        let mut face: Vec<_> = corners.iter().map(|&i| vertices[i]).collect();
        let [a, b, c] = [0, 1, 2].map(|i| patch[corners[i]]);
        if (b - a).perp_dot(c - a) < 0. {
            face.reverse();
        }
        let f = mesh.faces_mut().new(&face)?;
        mesh.faces[f].material_index = PAPER;
        mesh.faces[f].smooth = true;
        for &id in &mesh.faces[f].loops {
            let p = mesh.verts[mesh.loops[id].vert].co;
            mesh.loops[id][uv].uv = p.truncate();
        }
    }
    mesh_object("Steam Paper", &mut mesh, materials, None, false)
}

// Fraction of height, radius, pleat amplitude and inset along the inner lip.
#[rustfmt::skip]
const WRAPPER:[(f32,f32,f32,f32);15]=[
    (0.00, 0.69, 0.014, 0.), (0.04, 0.81, 0.033, 0.), (0.15, 0.92, 0.049, 0.),
    (0.29, 0.992, 0.080, 0.), (0.49, 0.96, 0.116, 0.), (0.66, 0.876, 0.156, 0.),
    (0.77, 0.891, 0.195, 0.), (0.845, 0.92, 0.225, 0.), (0.904, 0.973, 0.249, 0.),
    (0.948, 0.995, 0.251, 0.), (0.957, 0.987, 0.244, 0.041), (0.936, 0.980, 0.239, 0.071),
    (0.864, 0.933, 0.213, 0.068), (0.734, 0.891, 0.156, 0.062), (0.550, 0.867, 0.079, 0.065),
];

// Radial travel and downward roll at each station of the folded wrapper.
#[rustfmt::skip]
const LIP_CURL:[(f32,f32);15]=[
    (0.,0.), (0.,0.), (0.,0.), (0.,0.), (0.,0.), (0.,0.), (0.,0.),
    (0.035,0.), (0.080,-0.008), (0.220,0.117), (0.219,0.117), (0.190,0.113),
    (0.086,0.043), (0.017,0.), (0.,0.)
];

struct Pleat {
    angle: f32,
    rib: f32,
    flare: f32,
    skew: f32,
    curl: f32,
}

fn hand_pleats(rng: &mut Random, count: usize, steps: usize, phase: f32) -> Vec<Pleat> {
    let weights: Vec<_> = (0..count).map(|_| rng.uniform(0.53, 1.49)).collect();
    let total = weights.iter().sum::<f32>();
    let mut previous = 0.;
    let mut pleats = Vec::with_capacity(count * steps);
    for weight in weights {
        let width = weight / total;
        let depth = rng.uniform(0.37, 1.36);
        let lift = rng.uniform(0.024, 0.23);
        let skew = rng.uniform(-0.39, 0.39);
        let curl = rng.uniform(-0.63, 1.09);
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            let angle = phase + TAU * (previous + width * (t - 0.123 * (TAU * t).sin()));
            let arch = (PI * t).sin();
            pleats.push(Pleat {
                angle,
                rib: arch.powf(1.55) * (1. + skew * (TAU * t).sin()) * depth,
                flare: arch.powf(1.25) * lift,
                skew: skew * arch * width,
                curl: curl * arch.powf(1.7),
            });
        }
        previous += width;
    }
    pleats
}

struct Dumpling {
    center: Vec3,
    radius: f32,
    height: f32,
    phase: f32,
    lod: u8,
}

impl Dumpling {
    fn add_wrapper(&self, mesh: &mut BMesh, pleats: &[Pleat], uv: usize) -> Result<Vec<Vec3>> {
        let Self {
            center,
            radius,
            height,
            phase,
            lod,
        } = *self;
        let indices: &[usize] = match lod {
            0 => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
            2 => &[0, 2, 4, 5, 7, 9, 10, 11, 13, 14],
            _ => &[0, 2, 4, 6, 9, 10, 11, 14],
        };
        let mut rows = Vec::with_capacity(indices.len());
        for &index in indices {
            let (z, body, fold, inset) = WRAPPER[index];
            let (radial_curl, rolled_down) = LIP_CURL[index];
            let mut ring = Vec::with_capacity(pleats.len());
            for &Pleat {
                angle,
                rib,
                flare,
                skew,
                curl,
            } in pleats
            {
                let twist = 0.19 * z + 0.11 * (3. * angle + phase).sin() * z * z + skew * z * z;
                let turned = angle + twist;
                let irregular =
                    0.068 * (2. * angle + phase).cos() + 0.048 * (3. * angle - 0.83 * phase).cos();
                let wrinkle = 0.052 * rib * (17. * z + 6. * angle + phase).sin() * (PI * z).sin();
                let wide = radius
                    * (body - inset
                        + fold * rib
                        + irregular
                        + radial_curl * curl
                        + wrinkle
                        + 0.027 * (3. * angle + 9. * z + phase).sin());
                let rim = z - rolled_down * curl
                    + z * z
                        * (0.083 * (angle + phase).sin()
                            + z * (flare
                                + 0.049 * (3. * angle).sin()
                                + 0.025 * (5. * angle).cos()));
                let lean = 0.14 * radius * z * z;
                let offset = lean * Vec2::from_angle(phase) + wide * Vec2::from_angle(turned);
                ring.push(mesh.verts.new(center + offset.extend(height * rim)));
            }
            rows.push(ring);
        }
        let (_, walls, _) = close_loft(mesh, &rows, DOUGH, None, None, true)?;
        let v = |i: usize| {
            let z = WRAPPER[i].0;
            height * if i <= 9 { z } else { 1.93 - z }
        };
        let step = radius * TAU / pleats.len() as f32;
        for (j, faces) in walls.iter().enumerate() {
            for (i, &face) in faces.iter().enumerate() {
                if indices[j] >= 9 {
                    mesh.faces[face].material_index = LIP;
                }
                strip_uv(
                    mesh,
                    face,
                    uv,
                    [step * i as f32, step * (i + 1) as f32],
                    [v(indices[j]), v(indices[j + 1])],
                );
            }
        }

        // Sample the actual folded inner wall to seat the filling under the lip.
        let inner: Vec<_> = indices
            .iter()
            .zip(&rows)
            .rev()
            .filter_map(|(&i, row)| (i >= 11).then_some(row))
            .collect();
        let mut mouth = Vec::with_capacity(pleats.len());
        for (j, pleat) in pleats.iter().enumerate() {
            let a = pleat.angle;
            let target = (center.z
                + height * (0.885 + 0.048 * (a + phase).sin() + 0.031 * (4. * a + 0.6).sin()))
            .min(mesh.verts[inner[inner.len() - 1][j]].co.z - 0.00055);
            let point = inner
                .windows(2)
                .find_map(|pair| {
                    let lower = mesh.verts[pair[0][j]].co;
                    let upper = mesh.verts[pair[1][j]].co;
                    (lower.z <= target && target <= upper.z)
                        .then(|| lower.lerp(upper, (target - lower.z) / (upper.z - lower.z)))
                })
                .ok_or("Filling edge falls outside the wrapper's inner wall")?;
            let inset = (point - center).truncate().normalize().extend(0.) * 0.00017;
            mouth.push(point - inset);
        }
        Ok(mouth)
    }

    /// Form a compressed, uneven mince surface with rounded chunks at three scales.
    fn filling_height(&self, p: Vec2) -> f32 {
        let [x, y] = p.to_array();
        let phase = self.phase;
        let radial = p.length().min(1.);
        let large = (9. * x + 3. * y + phase).sin() * (10. * y + 4. * x - 0.7 * phase).cos();
        let medium = (21. * x - 14. * y + phase).cos() * (17. * y + 9. * x - 0.8 * phase).sin();
        let fine = (43. * x + 27. * y + phase).sin() * (39. * y - 14. * x).cos();
        let rough = 0.038 * large + 0.024 * medium + 0.014 * fine;
        0.895 + 0.079 * (1. - radial * radial) + rough * (1. - 0.5 * radial)
    }

    fn add_filling(&self, mesh: &mut BMesh, mouth: &[Vec3], uv: usize) -> Result<BVHTree> {
        let steps = match self.lod {
            0 => 19,
            2 => 6,
            _ => 3,
        };
        let mut rings = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let distance = if i <= 1 {
                1.
            } else {
                (steps + 1 - i) as f32 / steps as f32
            };
            let mut row = Vec::with_capacity(mouth.len());
            for &edge in mouth {
                let t = if i == 0 { 0.72 } else { distance };
                let p = t * (edge - self.center).truncate();
                let surface = self.center.z + self.height * self.filling_height(p / self.radius);
                let z = if i == 0 {
                    self.center.z + self.height * 0.58
                } else {
                    surface + (edge.z - surface) * distance.powi(5)
                };
                row.push(mesh.verts.new((self.center.truncate() + p).extend(z)));
            }
            rings.push(row);
        }
        let (_, walls, cap) = close_loft(mesh, &rings, PORK, None, None, true)?;
        mesh.faces_mut().remove(cap)?;
        let peak = mesh
            .verts
            .new(self.center + Vec3::Z * (self.height * self.filling_height(Vec2::ZERO)));
        let mut top = Vec::new();
        for (i, &a) in rings[steps].iter().enumerate() {
            let b = rings[steps][(i + 1) % mouth.len()];
            let face = mesh.faces_mut().new(&[a, b, peak])?;
            mesh.faces[face].material_index = PORK;
            mesh.faces[face].smooth = true;
            top.push(face);
        }
        for (j, faces) in walls.iter().enumerate().skip(1) {
            top.extend_from_slice(faces);
            if self.lod == 0 {
                for (i, &face) in faces.iter().enumerate() {
                    let a = TAU * i as f32 / mouth.len() as f32;
                    let field = (5. * a + j as f32 * 0.46).sin() * (4. * a - j as f32 * 0.61).cos();
                    if field > 0.75 {
                        mesh.faces[face].material_index = SHRIMP;
                    } else if field < -0.81 {
                        mesh.faces[face].material_index = MINCE;
                    }
                }
            }
        }
        // Only the top surface is used to place the chopped meat and roe.
        let mut ids = vec![0; mesh.verts.len()];
        let mut points = Vec::new();
        for &v in rings[1..].iter().flatten().chain([&peak]) {
            ids[v] = points.len();
            points.push(mesh.verts[v].co);
        }
        let mut polygons: Vec<Vec<usize>> = Vec::new();
        for face in top {
            let f = &mesh.faces[face];
            for &corner in &f.loops {
                let p = mesh.verts[mesh.loops[corner].vert].co;
                mesh.loops[corner][uv].uv = (p - self.center).truncate();
            }
            polygons.push(f.verts.iter().map(|&v| ids[v]).collect());
        }
        BVHTree::FromPolygons(&points, &polygons, false, 0.)
    }

    fn add_mince_and_roe(
        &self,
        mesh: &mut BMesh,
        rng: &mut Random,
        filling: &BVHTree,
    ) -> Result<()> {
        let Self {
            center,
            radius,
            height,
            phase,
            lod,
        } = *self;
        let seat = |p: Vec2| {
            filling
                .ray_cast(center + p.extend(height * 1.5), Vec3::NEG_Z, height * 2.)
                .map(|hit| hit.0)
        };
        let (islands, lower, upper, scale) = match lod {
            0 => (27, 42, 22, 1.),
            2 => (5, 16, 7, 1.27),
            _ => (0, 6, 2, 1.58),
        };
        let mut shape_rng = Random::new((phase * 1234.).round_ties_even() as u64);
        for _ in 0..islands {
            let angle = rng.uniform(0., TAU);
            let radial = rng.uniform(0.22, 0.80);
            let radii = Vec3::new(
                rng.uniform(0.0011, 0.0030),
                rng.uniform(0.0009, 0.0023),
                rng.uniform(0.0008, 0.0017),
            );
            let material = rng.choice(&[PORK, SHRIMP, SHRIMP, MINCE]);
            let Some(point) = seat(radius * radial * Vec2::from_angle(angle)) else {
                continue;
            };
            let anchor = point - Vec3::Z * 0.00042;
            let bits = add_ellipsoid(
                mesh,
                anchor,
                radii,
                material,
                Vec3::new(0.21, -0.28, 1.),
                Vec3::Y,
                if lod == 0 { 2 } else { 1 },
                true,
            )?;
            for id in bits {
                let co = &mut mesh.verts[id].co;
                *co = anchor + (*co - anchor) * shape_rng.uniform(0.82, 1.13);
            }
        }
        let mut roe = Random::new((phase * 10000.).round_ties_even() as u64);
        let offset = Vec2::new(roe.uniform(-0.0025, 0.0025), roe.uniform(-0.0029, 0.0029));
        for (count, spread, lift) in [(lower, 0.0045, 0.), (upper, 0.0029, 0.00095)] {
            for i in 0..count {
                let angle = i as f32 * PI * (3. - 5_f32.sqrt()) + phase + roe.uniform(-0.25, 0.25);
                let distance =
                    spread * ((i as f32 + 0.52) / count as f32).sqrt() * roe.uniform(0.90, 1.09);
                let point = seat(offset + distance * Vec2::from_angle(angle))
                    .ok_or("Roe falls outside the filling")?;
                let bead = roe.uniform(0.00060, 0.00101) * scale;
                let material = roe.choice(&[ROE, ROE, ROE, AMBER, CORAL]);
                let radii = bead * Vec3::new(1., roe.uniform(0.82, 1.12), 0.86);
                let anchor = point + Vec3::Z * (lift + bead * 0.47);
                let subdivisions = if lod == 0 && i % 3 == 0 { 2 } else { 1 };
                add_ellipsoid(
                    mesh,
                    anchor,
                    radii,
                    material,
                    Vec3::Z,
                    Vec3::Y,
                    subdivisions,
                    true,
                )?;
            }
        }
        Ok(())
    }
}

// XY centre, radius, height, hand-pleat count and random seed.
#[rustfmt::skip]
const SIU_MAI:[(f32,f32,f32,f32,usize,u64);4]=[
    (-0.031,-0.0265,0.0219,0.0326,8,721),
    (0.027,-0.0300,0.0228,0.0368,7,131),
    (-0.025,0.0330,0.0214,0.0392,8,538),
    (0.031,0.0250,0.0223,0.0351,9,391),
];

pub fn create(options: impl Into<crate::BuildOptions>) -> Result<Asset> {
    let crate::BuildOptions { lod, bake_ao } = options.into();
    let steps = match lod {
        0 => 18,
        2 => 5,
        3 => 2,
        _ => return Err(format!("Unsupported siu mai LOD {lod}")),
    };
    let materials = palette()?;
    let (basket, wear) = build_basket(lod, &materials)?;
    let paper = build_liner(lod, &materials)?;
    let mut objects = vec![basket, paper];
    for (i, (x, y, radius, height, count, seed)) in SIU_MAI.into_iter().enumerate() {
        let p = Vec2::new(x, y);
        let center = p.extend(paper_height(p) - 0.00019);
        let mut rng = Random::new(seed);
        let phase = rng.uniform(0., TAU);
        let pleats = hand_pleats(&mut rng, count, steps, phase);
        let item = Dumpling {
            center,
            radius,
            height,
            phase,
            lod,
        };
        let mut mesh = bmesh::new();
        let uv = mesh.loops.layers.uv.verify();
        let mouth = item.add_wrapper(&mut mesh, &pleats, uv)?;
        let filling = item.add_filling(&mut mesh, &mouth, uv)?;
        item.add_mince_and_roe(&mut mesh, &mut rng, &filling)?;
        objects.push(mesh_object(
            &format!("Siu Mai {:02}", i + 1),
            &mut mesh,
            &materials,
            Some(center),
            false,
        )?);
    }
    let wear: Vec<_> = wear.into_iter().map(|weights| (0, weights)).collect();
    bake_detail(
        &mut objects,
        0.011,
        DetailArgs {
            bake_ao,
            samples: if lod == 0 { 24 } else { 14 },
            strength: 0.54,
            bias: 0.00008,
        },
        &wear,
    )?;
    Ok(Asset { objects })
}

#[test]
fn blender_object_counts_and_pivots() -> Result<()> {
    // Measured before glTF vertex splits on Blender 5.3.1 (6dba84d904e6).
    for (lod, verts, tris) in [
        (
            0,
            [3070, 1097, 7603, 6973, 7603, 8191],
            [6056, 1794, 14834, 13574, 14834, 16014],
        ),
        (
            2,
            [752, 356, 1017, 932, 1017, 1102],
            [1436, 536, 1914, 1744, 1914, 2084],
        ),
        (
            3,
            [376, 143, 289, 265, 289, 313],
            [708, 208, 538, 490, 538, 586],
        ),
    ] {
        let asset = create(lod)?;
        assert_eq!(asset.objects.len(), 6);
        for (i, obj) in asset.objects.iter().enumerate() {
            assert_eq!(obj.data.vertices.len(), verts[i], "LOD {lod}, {}", obj.name);
            assert_eq!(
                obj.data.loop_triangles.len(),
                tris[i],
                "LOD {lod}, {}",
                obj.name
            );
            if i >= 2 {
                let (x, y, ..) = SIU_MAI[i - 2];
                let z = [0.0185372, 0.0188791, 0.018443, 0.0188359][i - 2];
                assert!(obj.location.distance(Vec3::new(x, y, z)) < 1e-6);
            }
        }
    }
    Ok(())
}
