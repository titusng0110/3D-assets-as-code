//! Rigid, single-speed commuter bicycle. +X is forward and -Y is the drive side.
use blender::mathutils::geometry::interpolate_bezier;
use pipeline::prelude::*;
use std::f32::consts::{PI, TAU};

const PAINT: usize = 0;
const IVORY: usize = 1;
const RUBBER: usize = 2;
const SIDEWALL: usize = 3;
const ALLOY: usize = 4;
const STEEL: usize = 5;
const BLACK: usize = 6;
const CHAIN: usize = 7;
const AMBER: usize = 8;
const RED: usize = 9;

const REAR: Vec3 = Vec3::new(-0.545, 0., 0.350);
const FRONT: Vec3 = Vec3::new(0.545, 0., 0.350);
const BB: Vec3 = Vec3::new(-0.135, 0., 0.289);
const SEAT: Vec3 = Vec3::new(-0.305, 0., 0.822);
const HEAD_BOTTOM: Vec3 = Vec3::new(0.352, 0., 0.702);
const HEAD_TOP: Vec3 = Vec3::new(0.305, 0., 0.855);
const CHAIN_Y: f32 = -0.079;
const RING_RADIUS: f32 = 0.087;
const COG_RADIUS: f32 = 0.036;
const CABLE_RADIUS: f32 = 0.0024;

#[derive(Clone, Copy)]
struct Resolution {
    wheel: usize,
    tube: usize,
    spoke: usize,
    spoke_sides: usize,
    cog: usize,
    lod: u8,
}

fn palette() -> Result<Vec<Material>> {
    let m = |name, color, metallic, roughness| {
        pbr_material(
            name,
            color,
            MaterialArgs {
                metallic,
                roughness,
                ..Default::default()
            },
        )
    };
    Ok(vec![
        m("Deep teal enamel", "16776F", 0.30, 0.32)?,
        m("Warm ivory enamel", "EBDCB7", 0.12, 0.39)?,
        m("Charcoal tire rubber", "26282B", 0., 0.88)?,
        m("Gum sidewall", "B68B56", 0., 0.82)?,
        m("Satin aluminum", "BCC6CA", 0.78, 0.34)?,
        m("Stainless steel", "929DA1", 0.86, 0.29)?,
        m("Black grips and components", "34383B", 0.03, 0.73)?,
        m("Oiled chain steel", "596269", 0.77, 0.45)?,
        m("Amber reflector", "F7A32C", 0.1, 0.32)?,
        m("Ruby reflector", "BF2428", 0.1, 0.35)?,
    ])
}

fn tube(m: &mut BMesh, a: Vec3, b: Vec3, r: f32, end: f32, mat: usize, n: usize) -> Result<()> {
    add_cylinder(m, a, b, r, mat, Some(end), n, None, None, 0., true)?;
    Ok(())
}

fn sweep(m: &mut BMesh, path: &[Vec3], radii: &[f32], mat: usize, n: usize) -> Result<()> {
    add_tube(m, path, radii, n, mat, None, None, 0., true)?;
    Ok(())
}

// Axis +Y; increasing angle winds counterclockwise when viewed from +Y.
fn radial(center: Vec3, angle: f32, radius: f32, lateral: f32) -> Vec3 {
    center + Vec3::new(-radius * angle.cos(), lateral, radius * angle.sin())
}

fn rotor_center(wheel: Vec3) -> Vec3 {
    wheel + Vec3::Y * if wheel == REAR { 0.050 } else { 0.043 }
}

fn caliper_center(wheel: Vec3) -> Vec3 {
    let angle = if wheel == REAR { PI * 0.69 } else { PI * 0.30 };
    radial(rotor_center(wheel), angle, 0.078, 0.003)
}

fn front_caliper_entry() -> Vec3 {
    // The upper, outboard corner of the caliper's actual tilted box.
    caliper_center(FRONT) + Mat3::from_rotation_y(-0.4) * Vec3::new(0.013, 0.008, 0.017)
}

fn brake_lever_clamp(side: f32) -> Vec3 {
    Vec3::new(0.367, side * 0.155, 0.979)
}

// The rear brake's housing leaves the inboard, forward underside of its
// lever body through a short barrel adjuster, rather than projecting straight
// out of the front of the clamp.
fn rear_cable_exit() -> (Vec3, Vec3, Vec3) {
    let base = brake_lever_clamp(-1.) + Vec3::new(0.013, 0.012, -0.010);
    let axis = Vec3::new(0.35, 0.85, -0.39).normalize();
    (base, base + axis * 0.012, axis)
}

fn fork_blade_path(side: f32) -> [Vec3; 3] {
    let head_dir = (HEAD_TOP - HEAD_BOTTOM).normalize();
    let crown = HEAD_BOTTOM - head_dir * 0.025;
    [
        crown + Vec3::Y * side * 0.045,
        Vec3::new(0.434, side * 0.050, 0.515),
        FRONT + Vec3::Y * side * 0.055,
    ]
}

#[derive(Clone, Copy)]
struct CableGuide {
    center: Vec3,
    axis: Vec3,
    radius: f32,
    housing: Vec3,
}

fn front_brake_guides() -> [CableGuide; 2] {
    let [a, b, c] = fork_blade_path(1.);
    let axis = (b - a).normalize();
    let forward = (Vec3::X - axis * axis.x).normalize();
    let outboard = (Vec3::Y - axis * axis.y).normalize();
    let outward = (forward * 0.65 + outboard * 0.75).normalize();
    let position = 0.48;
    let center = a.lerp(b, position);
    let radius = 0.015 + (0.012 - 0.015) * position;
    [
        CableGuide {
            center,
            axis,
            radius,
            housing: center + outward * (radius + CABLE_RADIUS + 0.006),
        },
        CableGuide {
            center: b,
            axis: (axis + (c - b).normalize()).normalize(),
            radius: 0.012,
            housing: b + outward * (0.012 + CABLE_RADIUS + 0.0025),
        },
    ]
}

fn add_cable_guide(m: &mut BMesh, guide: CableGuide, sides: usize) -> Result<()> {
    // The collar sits on the blade; the small projecting eye retains the housing.
    tube(
        m,
        guide.center - guide.axis * 0.004,
        guide.center + guide.axis * 0.004,
        guide.radius + 0.0015,
        guide.radius + 0.0015,
        BLACK,
        sides,
    )?;
    let outward = (guide.housing - guide.center).normalize();
    tube(
        m,
        guide.center + outward * (guide.radius - 0.001),
        guide.housing,
        0.0035,
        0.0035,
        BLACK,
        sides,
    )
}

// Closed radial section in (lateral offset, radius, material of following strip).
// The outside runs from negative to positive Y; the inside runs back again.
fn wheel_section(
    m: &mut BMesh,
    center: Vec3,
    profile: &[(f32, f32, usize)],
    r: Resolution,
    tread: bool,
) -> Result<()> {
    let mut rings = Vec::new();
    for &(y, radius, _) in profile {
        let ring = (0..r.wheel)
            .map(|i| {
                let angle = TAU * i as f32 / r.wheel as f32;
                // Shallow transverse sipes on the tread, not the sidewalls. The
                // cardinal vertices retain the exact tire diameter at every LOD.
                let groove = if tread
                    && r.lod == 0
                    && radius >= 0.345
                    && i % 4 == 2
                    && i % (r.wheel / 4) != 0
                {
                    if y.abs() < 0.002 { 0.0008 } else { 0.0015 }
                } else {
                    0.
                };
                m.verts.new(radial(center, angle, radius - groove, y))
            })
            .collect::<Ring>();
        rings.push(ring);
    }
    for i in 0..rings.len() {
        for f in bridge_rings(m, &rings[i], &rings[(i + 1) % rings.len()])? {
            m.faces[f].material_index = profile[i].2;
            m.faces[f].smooth = true;
        }
    }
    Ok(())
}

fn wheel(m: &mut BMesh, center: Vec3, rear: bool, r: Resolution) -> Result<()> {
    let tire = [
        (-0.010, 0.300, RUBBER),
        (-0.019, 0.310, SIDEWALL),
        (-0.022, 0.321, SIDEWALL),
        (-0.019, 0.334, RUBBER),
        (-0.011, 0.346, RUBBER),
        (0., 0.350, RUBBER),
        (0.011, 0.346, RUBBER),
        (0.019, 0.334, SIDEWALL),
        (0.022, 0.321, SIDEWALL),
        (0.019, 0.310, RUBBER),
        (0.010, 0.300, RUBBER),
    ];
    let coarse = [
        tire[0], tire[1], tire[3], tire[5], tire[7], tire[9], tire[10],
    ];
    wheel_section(
        m,
        center,
        if r.lod == 3 { &coarse[..] } else { &tire[..] },
        r,
        true,
    )?;
    let rim = [
        (-0.010, 0.296, ALLOY),
        (-0.014, 0.302, ALLOY),
        (-0.014, 0.316, ALLOY),
        (0.014, 0.316, ALLOY),
        (0.014, 0.302, ALLOY),
        (0.010, 0.296, ALLOY),
    ];
    let coarse_rim = [rim[0], rim[2], rim[3], rim[5]];
    wheel_section(
        m,
        center,
        if r.lod == 3 {
            &coarse_rim[..]
        } else {
            &rim[..]
        },
        r,
        false,
    )?;
    let half = if rear { 0.062 } else { 0.053 };
    let hub = |y| center + Vec3::Y * y;
    tube(m, hub(-half), hub(half), 0.009, 0.009, STEEL, r.tube)?;
    tube(
        m,
        hub(-half + 0.008),
        hub(half - 0.008),
        0.014,
        0.014,
        ALLOY,
        r.tube,
    )?;
    for side in [-1., 1.] {
        let flange = side * (half - 0.018);
        if r.lod != 3 {
            tube(
                m,
                hub(flange - 0.004),
                hub(flange + 0.004),
                0.026,
                0.026,
                ALLOY,
                r.tube,
            )?;
            tube(
                m,
                hub(side * half),
                hub(side * (half + 0.005)),
                0.011,
                0.010,
                STEEL,
                r.tube,
            )?;
        }
    }
    for i in 0..r.spoke {
        let a = TAU * i as f32 / r.spoke as f32;
        let side = if i % 2 == 0 { -1. } else { 1. };
        let cross = if i % 4 < 2 { 0.60 } else { -0.60 };
        let from = radial(
            center,
            a + cross,
            if r.lod == 3 { 0.012 } else { 0.022 },
            side * (half - 0.018),
        );
        // Use the same faceted rim radius at the nipple as the ring geometry.
        let (x, z) = polygon_direction(a, r.wheel)?;
        let to = center + Vec3::new(-0.300 * x, side * 0.0035, 0.300 * z);
        let radius = if r.lod == 3 { 0.0019 } else { 0.0012 };
        tube(m, from, to, radius, radius, STEEL, r.spoke_sides)?;
        if r.lod == 0 {
            tube(m, to.lerp(from, 0.035), to, 0.0024, 0.0024, ALLOY, 6)?;
        }
    }
    if r.lod != 3 {
        // Valve pointing toward the hub from the inner rim.
        tube(
            m,
            center + Vec3::Z * 0.278,
            center + Vec3::Z * 0.300,
            0.003,
            0.003,
            BLACK,
            r.spoke_sides,
        )?;
    }
    Ok(())
}

fn frame(m: &mut BMesh, r: Resolution) -> Result<()> {
    let n = r.tube;
    tube(m, BB, SEAT, 0.020, 0.017, PAINT, n)?;
    tube(m, SEAT, HEAD_TOP - Vec3::Z * 0.016, 0.018, 0.019, PAINT, n)?;
    // A real material band in the down tube, not a decal floating above it.
    let start = BB;
    let end = HEAD_BOTTOM + Vec3::Z * 0.013;
    let stations = [start, start.lerp(end, 0.73), start.lerp(end, 0.80), end];
    let rings = add_tube(
        m,
        &stations,
        &[0.025, 0.022, 0.022, 0.023],
        n,
        PAINT,
        None,
        None,
        0.,
        true,
    )?;
    for i in 0..n {
        let j = (i + 1) % n;
        let face = m
            .faces
            .get(&[rings[1][i], rings[1][j], rings[2][j], rings[2][i]])
            .ok_or("Missing down tube face")?;
        m.faces[face].material_index = IVORY;
    }
    tube(m, HEAD_BOTTOM, HEAD_TOP, 0.024, 0.024, PAINT, n)?;
    tube(
        m,
        BB - Vec3::Y * 0.038,
        BB + Vec3::Y * 0.038,
        0.025,
        0.025,
        PAINT,
        n,
    )?;
    for side in [-1., 1.] {
        let dropout = REAR + Vec3::Y * side * 0.064;
        let chain_start = BB + Vec3::Y * side * 0.028;
        let seat_start = SEAT - Vec3::Z * 0.041 + Vec3::Y * side * 0.009;
        sweep(
            m,
            &[chain_start, Vec3::new(-0.315, side * 0.054, 0.302), dropout],
            &[0.013, 0.010, 0.008],
            PAINT,
            n,
        )?;
        sweep(
            m,
            &[seat_start, Vec3::new(-0.410, side * 0.045, 0.593), dropout],
            &[0.010, 0.008, 0.008],
            PAINT,
            n,
        )?;
        tube(
            m,
            dropout - Vec3::Y * 0.004,
            dropout + Vec3::Y * 0.004,
            0.014,
            0.014,
            PAINT,
            n,
        )?;
    }
    let head_dir = (HEAD_TOP - HEAD_BOTTOM).normalize();
    let crown = HEAD_BOTTOM - head_dir * 0.025;
    tube(m, HEAD_BOTTOM, crown, 0.019, 0.022, BLACK, n)?;
    tube(
        m,
        HEAD_BOTTOM - head_dir * 0.014,
        HEAD_BOTTOM,
        0.025,
        0.025,
        ALLOY,
        n,
    )?;
    tube(
        m,
        HEAD_TOP,
        HEAD_TOP + head_dir * 0.016,
        0.025,
        0.023,
        ALLOY,
        n,
    )?;
    // The crown and blades straddle the front tire with clearance.
    tube(
        m,
        crown - Vec3::Y * 0.051,
        crown + Vec3::Y * 0.051,
        0.019,
        0.019,
        PAINT,
        n,
    )?;
    for side in [-1., 1.] {
        let [a, b, c] = fork_blade_path(side);
        sweep(m, &[a, b, c], &[0.015, 0.012, 0.009], PAINT, n)?;
        tube(
            m,
            c - Vec3::Y * 0.004,
            c + Vec3::Y * 0.004,
            0.014,
            0.014,
            PAINT,
            n,
        )?;
    }
    if r.lod != 3 {
        // Rear bridge and the seatpost clamp.
        let bridge = Vec3::new(-0.355, 0., 0.691);
        tube(
            m,
            bridge - Vec3::Y * 0.026,
            bridge + Vec3::Y * 0.026,
            0.0085,
            0.0085,
            PAINT,
            n,
        )?;
        let seat_dir = (SEAT - BB).normalize();
        tube(
            m,
            SEAT - seat_dir * 0.018,
            SEAT + seat_dir * 0.003,
            0.020,
            0.020,
            BLACK,
            n,
        )?;
    }
    Ok(())
}

// Sample the authored cable bends with enough stations to resolve the small
// radius of the housing. Adjacent spans share a tangent and an exact knot.
fn brake_paths(lod: u8) -> Result<[Vec<Vec3>; 2]> {
    let back = caliper_center(REAR) + Vec3::Z * 0.012;
    let front = front_caliper_entry();
    let (_, rear_exit, exit_axis) = rear_cable_exit();
    let loop_bend = Vec3::new(0.39383, -0.045, 0.80309);
    let loop_handle = Vec3::new(-0.06178, 0.01928, -0.04763);
    let top_tube = Vec3::new(0.20, -0.017, 0.824);
    let seat_tube = Vec3::new(-0.27, -0.021, 0.819);
    let stay = Vec3::new(-0.345, 0.028, 0.747);
    let stay_handle = Vec3::new(0.022, -0.005, 0.038);
    // Reference fit of the rear housing as a fixed-length elastic curve with
    // gravity, ferrule/guide tangents and head-tube clearance. The estimated
    // 40 g/m housing follows a ~0.412 m span bending at no less than ~77 mm
    // radius in the free loop. Keep the supported rear routing unchanged.
    let rear_spans = [
        [
            rear_exit,
            rear_exit + exit_axis * 0.06920,
            loop_bend - loop_handle,
            loop_bend,
        ],
        [
            loop_bend,
            loop_bend + loop_handle,
            top_tube + Vec3::X * 0.05954,
            top_tube,
        ],
        [
            top_tube,
            top_tube - Vec3::X * 0.16,
            seat_tube + Vec3::X * 0.07,
            seat_tube,
        ],
        [
            seat_tube,
            seat_tube - Vec3::X * 0.039,
            stay + stay_handle,
            stay,
        ],
        [
            stay,
            stay - stay_handle * 1.45,
            back + Vec3::new(0.067, -0.006, 0.145),
            back,
        ],
    ];
    let [upper, lower] = front_brake_guides();
    let lever = Vec3::new(0.374, 0.152, 0.976);
    // Cubic fits to the gravity-loaded free span, with 3 mm of slack on a
    // 0.382 m chord. At an assumed 40 g/m the ideal flexible-cable reference
    // tensions are 0.183 N at the lever and 0.038 N at the first guide.
    // The pairs are fractions of the horizontal and vertical displacements;
    // this keeps the attachments exact. Real housing has bending stiffness,
    // so smoothly route the supported portion along the blade after the guide.
    let place = |[horizontal, vertical]: [f32; 2]| {
        let d = upper.housing - lever;
        lever + Vec3::new(d.x * horizontal, d.y * horizontal, d.z * vertical)
    };
    let free = [
        [
            [0., 0.],
            [0.082091, 0.172100],
            [0.177959, 0.343925],
            [0.316603, 0.513640],
        ],
        [
            [0.316603, 0.513640],
            [0.399789, 0.615470],
            [0.497250, 0.716804],
            [0.636723, 0.814533],
        ],
        [
            [0.636723, 0.814533],
            [0.729704, 0.879686],
            [0.840493, 0.943891],
            [1., 1.],
        ],
    ]
    .map(|span| span.map(place));
    let tangent = (upper.housing - free[2][2]).normalize();
    let front_spans = [
        free[0],
        free[1],
        free[2],
        [
            upper.housing,
            upper.housing + tangent * 0.012,
            lower.housing - lower.axis * 0.025,
            lower.housing,
        ],
        [
            lower.housing,
            lower.housing + lower.axis * 0.025,
            front + Vec3::new(-0.019, 0.006, 0.027),
            front,
        ],
    ];
    let sample = |spans: &[[Vec3; 4]], segments: &[usize]| -> Result<Vec<Vec3>> {
        let mut path = Vec::new();
        for (&[a, b, c, d], &count) in spans.iter().zip(segments) {
            let steps = if lod == 0 { count } else { count / 2 };
            let arc = interpolate_bezier(a, b, c, d, steps + 1)?;
            path.extend_from_slice(&arc[..steps]);
        }
        path.push(spans.last().unwrap()[3]);
        Ok(path)
    };
    // Concentrate the subdivisions on the exposed bends, not along the
    // nearly straight top tube or fork blade.
    Ok([
        sample(&rear_spans, &[32, 20, 4, 18, 12])?,
        sample(&front_spans, &[8, 6, 8, 12, 10])?,
    ])
}

fn cockpit(m: &mut BMesh, r: Resolution) -> Result<()> {
    let n = r.tube;
    let head_dir = (HEAD_TOP - HEAD_BOTTOM).normalize();
    let stem = HEAD_TOP + head_dir * 0.071;
    let bar = Vec3::new(0.384, 0., 0.950);
    tube(m, HEAD_TOP, stem, 0.014, 0.014, ALLOY, n)?;
    tube(m, stem, bar, 0.019, 0.016, BLACK, n)?;
    // A swept riser bar with back-swept grip ends, full width 0.60 m.
    let end = |side: f32| Vec3::new(0.331, side * 0.288, 0.984);
    let grip_start = |side: f32| Vec3::new(0.352, side * 0.177, 0.982);
    let path = [
        end(-1.),
        grip_start(-1.),
        Vec3::new(0.381, -0.094, 0.963),
        bar,
        Vec3::new(0.381, 0.094, 0.963),
        grip_start(1.),
        end(1.),
    ];
    sweep(
        m,
        &path,
        &[0.011, 0.011, 0.013, 0.016, 0.013, 0.011, 0.011],
        ALLOY,
        n,
    )?;
    for side in [-1., 1.] {
        let a = grip_start(side);
        let b = end(side);
        tube(m, a, b, 0.016, 0.016, BLACK, n)?;
        tube(
            m,
            b,
            b + (b - a).normalize() * 0.006,
            0.0165,
            0.0165,
            BLACK,
            n,
        )?;
        if r.lod == 0 {
            for offset in [0.035, 0.10, 0.90, 0.965] {
                let p = a.lerp(b, offset);
                tube(
                    m,
                    p,
                    p + (b - a).normalize() * 0.0025,
                    0.017,
                    0.017,
                    BLACK,
                    n,
                )?;
            }
        }
        let clamp = brake_lever_clamp(side);
        let lever_tip = Vec3::new(0.409, side * 0.247, 0.969);
        tube(
            m,
            clamp - Vec3::Y * 0.013,
            clamp + Vec3::Y * 0.013,
            0.018,
            0.018,
            BLACK,
            n,
        )?;
        sweep(
            m,
            &[
                clamp + Vec3::X * 0.012,
                Vec3::new(0.415, side * 0.188, 0.973),
                lever_tip,
            ],
            &[0.006, 0.005, 0.004],
            ALLOY,
            n,
        )?;
    }
    if r.lod != 3 {
        let (base, exit, axis) = rear_cable_exit();
        tube(m, base - axis * 0.002, exit, 0.0045, 0.0034, ALLOY, n)?;
        for path in brake_paths(r.lod)? {
            sweep(
                m,
                &path,
                &vec![CABLE_RADIUS; path.len()],
                BLACK,
                r.spoke_sides,
            )?;
        }
        for guide in front_brake_guides() {
            add_cable_guide(m, guide, r.tube)?;
        }
    }
    Ok(())
}

fn saddle(m: &mut BMesh, r: Resolution) -> Result<()> {
    let direction = (SEAT - BB).normalize();
    let post = SEAT + direction * 0.104;
    tube(m, SEAT, post, 0.0125, 0.0125, ALLOY, r.tube)?;
    let clamp = Vec3::new(-0.347, 0., 0.914);
    tube(m, post, clamp, 0.014, 0.014, BLACK, r.tube)?;
    // Rounded rear, narrow waist, softly tapered nose. The cross sections
    // follow X so the width in plan view is independent of padding depth.
    let profile = [
        (-0.506, 0.015, 0.947, 0.007),
        (-0.486, 0.070, 0.946, 0.015),
        (-0.446, 0.078, 0.943, 0.016),
        (-0.397, 0.061, 0.941, 0.015),
        (-0.335, 0.029, 0.938, 0.012),
        (-0.258, 0.023, 0.938, 0.011),
        (-0.243, 0.011, 0.938, 0.006),
    ];
    let indices: &[usize] = if r.lod == 3 {
        &[0, 2, 4, 6]
    } else {
        &[0, 1, 2, 3, 4, 5, 6]
    };
    let mut rings = Vec::new();
    for &i in indices {
        let (x, width, z, height) = profile[i];
        rings.push(
            (0..r.tube)
                .map(|j| {
                    let a = TAU * j as f32 / r.tube as f32;
                    m.verts
                        .new(Vec3::new(x, width * a.cos(), z + height * a.sin()))
                })
                .collect(),
        );
    }
    close_loft(m, &rings, BLACK, None, None, true)?;
    if r.lod != 3 {
        for side in [-1., 1.] {
            sweep(
                m,
                &[
                    Vec3::new(-0.469, side * 0.035, 0.934),
                    Vec3::new(-0.426, side * 0.021, 0.909),
                    clamp + Vec3::Y * side * 0.018,
                    Vec3::new(-0.277, side * 0.011, 0.928),
                ],
                &[0.003; 4],
                STEEL,
                r.spoke_sides,
            )?;
        }
    }
    // Rear reflector mounted under the wide tail of the saddle.
    add_box(
        m,
        Vec3::new(-0.492, 0., 0.918),
        Vec3::new(0.012, 0.046, 0.023),
        BLACK,
        Mat3::IDENTITY,
        false,
    )?;
    add_box(
        m,
        Vec3::new(-0.500, 0., 0.918),
        Vec3::new(0.006, 0.042, 0.017),
        RED,
        Mat3::IDENTITY,
        false,
    )?;
    Ok(())
}

// A toothed annulus. The central opening is real, with a separate spider.
fn sprocket(
    m: &mut BMesh,
    center: Vec3,
    radius: f32,
    inner: f32,
    teeth: usize,
    r: Resolution,
) -> Result<()> {
    let count = if r.lod == 0 { teeth * 4 } else { r.cog };
    let mut rings = Vec::new();
    for (y, outer) in [
        (-0.0025, false),
        (-0.0025, true),
        (0.0025, true),
        (0.0025, false),
    ] {
        rings.push(
            (0..count)
                .map(|i| {
                    let a = TAU * i as f32 / count as f32;
                    let rad = if !outer {
                        inner
                    } else if r.lod == 0 && matches!(i % 4, 0 | 3) {
                        radius - 0.0032
                    } else {
                        radius
                    };
                    m.verts.new(radial(center, a, rad, y))
                })
                .collect::<Ring>(),
        );
    }
    for i in 0..4 {
        for face in bridge_rings(m, &rings[i], &rings[(i + 1) % 4])? {
            m.faces[face].material_index = STEEL;
        }
    }
    Ok(())
}

fn chain(m: &mut BMesh, r: Resolution) -> Result<()> {
    let rear = REAR + Vec3::Y * CHAIN_Y;
    let front = BB + Vec3::Y * CHAIN_Y;
    // Common external tangents of the two pitch circles in the XZ plane.
    let d = Vec2::new(front.x - rear.x, front.z - rear.z);
    let e = d.normalize();
    let c = (COG_RADIUS - RING_RADIUS) / d.length();
    let q = (1. - c * c).sqrt();
    let up = e * c + Vec2::new(-e.y, e.x) * q;
    let down = e * c - Vec2::new(-e.y, e.x) * q;
    let top = up.y.atan2(up.x);
    let bottom = down.y.atan2(down.x).rem_euclid(TAU);
    let top = top.rem_euclid(TAU);
    let point = |center: Vec3, radius: f32, angle: f32| {
        center + Vec3::new(angle.cos() * radius, 0., angle.sin() * radius)
    };
    let step = match r.lod {
        0 => 0.0127,
        2 => 0.040,
        _ => 0.085,
    };
    let mut points = Vec::new();
    for (center, radius, start, end) in [
        (rear, COG_RADIUS, top, bottom),
        (front, RING_RADIUS, bottom, top + TAU),
    ] {
        let count = ((end - start) * radius / step).ceil().max(4.) as usize;
        for i in 0..=count {
            points.push(point(
                center,
                radius,
                start + (end - start) * i as f32 / count as f32,
            ));
        }
        let a = point(center, radius, end);
        let b = if center == rear {
            point(front, RING_RADIUS, bottom)
        } else {
            point(rear, COG_RADIUS, top)
        };
        let straight = (a.distance(b) / step).ceil() as usize;
        for i in 1..straight {
            points.push(a.lerp(b, i as f32 / straight as f32));
        }
    }
    if r.lod != 0 {
        // Sweep one continuous rectangular strip around the pitch path. This
        // removes individual overlapping links and retains an unbroken chain.
        let len = points.len();
        let rings: Vec<Ring> = (0..len)
            .map(|i| {
                let a = points[i];
                let tangent = ((a - points[(i + len - 1) % len]).normalize()
                    + (points[(i + 1) % len] - a).normalize())
                .normalize();
                let outward = Vec3::new(tangent.z, 0., -tangent.x);
                [
                    (-0.00325, -0.005),
                    (0.00325, -0.005),
                    (0.00325, 0.005),
                    (-0.00325, 0.005),
                ]
                .into_iter()
                .map(|(rad, y)| m.verts.new(a + outward * rad + Vec3::Y * y))
                .collect()
            })
            .collect();
        for i in 0..len {
            for f in bridge_rings(m, &rings[i], &rings[(i + 1) % len])? {
                m.faces[f].material_index = CHAIN;
            }
        }
        return Ok(());
    }
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        let overlap = (b - a).normalize() * 0.001;
        add_beam(
            m,
            a - overlap,
            b + overlap,
            0.0065,
            0.010,
            if i % 2 == 0 { STEEL } else { CHAIN },
            Vec3::Y,
            0.,
            false,
        )?;
        tube(
            m,
            a - Vec3::Y * 0.0055,
            a + Vec3::Y * 0.0055,
            0.003,
            0.003,
            STEEL,
            6,
        )?;
    }
    Ok(())
}

fn drivetrain(m: &mut BMesh, r: Resolution) -> Result<()> {
    let n = r.tube;
    let front = BB + Vec3::Y * CHAIN_Y;
    let rear = REAR + Vec3::Y * CHAIN_Y;
    sprocket(m, front, RING_RADIUS, 0.068, 44, r)?;
    sprocket(m, rear, COG_RADIUS, 0.014, 18, r)?;
    tube(
        m,
        REAR - Vec3::Y * 0.083,
        REAR - Vec3::Y * 0.044,
        0.019,
        0.019,
        STEEL,
        n,
    )?;
    tube(
        m,
        BB - Vec3::Y * 0.093,
        BB + Vec3::Y * 0.093,
        0.011,
        0.011,
        STEEL,
        n,
    )?;
    tube(
        m,
        front - Vec3::Y * 0.004,
        front + Vec3::Y * 0.004,
        0.025,
        0.025,
        ALLOY,
        n,
    )?;
    for i in 0..if r.lod == 3 { 3 } else { 5 } {
        let a = TAU * i as f32 / if r.lod == 3 { 3. } else { 5. };
        add_beam(
            m,
            radial(front, a, 0.016, 0.),
            radial(front, a, 0.073, 0.),
            0.014,
            0.005,
            ALLOY,
            Vec3::Y,
            0.,
            false,
        )?;
        if r.lod == 0 {
            let p = radial(front, a, 0.072, -0.003);
            tube(m, p, p - Vec3::Y * 0.003, 0.004, 0.004, BLACK, 6)?;
        }
    }
    chain(m, r)?;
    for side in [-1., 1.] {
        let root = BB + Vec3::Y * side * 0.092;
        let end = root + Vec3::new(-side * 0.143, side * 0.008, side * 0.080);
        sweep(
            m,
            &[root, root.lerp(end, 0.70), end],
            &[0.014, 0.011, 0.010],
            ALLOY,
            n,
        )?;
        tube(m, end, end + Vec3::Y * side * 0.090, 0.005, 0.005, STEEL, n)?;
        let p = end + Vec3::Y * side * 0.052;
        if r.lod == 3 {
            add_box(
                m,
                p,
                Vec3::new(0.087, 0.082, 0.017),
                BLACK,
                Mat3::IDENTITY,
                false,
            )?;
        } else {
            for x in [-0.037, 0.037] {
                add_box(
                    m,
                    p + Vec3::X * x,
                    Vec3::new(0.013, 0.082, 0.017),
                    BLACK,
                    Mat3::IDENTITY,
                    false,
                )?;
                add_box(
                    m,
                    p + Vec3::X * (x.signum() * 0.045),
                    Vec3::new(0.004, 0.055, 0.010),
                    AMBER,
                    Mat3::IDENTITY,
                    false,
                )?;
            }
            for y in [-0.035, 0.035] {
                add_box(
                    m,
                    p + Vec3::Y * y,
                    Vec3::new(0.065, 0.012, 0.017),
                    BLACK,
                    Mat3::IDENTITY,
                    false,
                )?;
            }
        }
    }
    Ok(())
}

fn brakes(m: &mut BMesh, r: Resolution) -> Result<()> {
    for center in [REAR, FRONT] {
        let rotor = rotor_center(center);
        let section = [
            (-0.0015, 0.057, STEEL),
            (-0.0015, 0.078, STEEL),
            (0.0015, 0.078, STEEL),
            (0.0015, 0.057, STEEL),
        ];
        // Rotor radial count can be lower than the wheel without changing it.
        wheel_section(m, rotor, &section, Resolution { wheel: r.cog, ..r }, false)?;
        for i in 0..if r.lod == 3 { 3 } else { 6 } {
            let a = TAU * i as f32 / if r.lod == 3 { 3. } else { 6. };
            add_beam(
                m,
                radial(rotor, a + 0.22, 0.013, 0.),
                radial(rotor, a, 0.061, 0.),
                0.009,
                0.003,
                STEEL,
                Vec3::Y,
                0.,
                false,
            )?;
        }
        add_box(
            m,
            caliper_center(center),
            Vec3::new(0.027, 0.022, 0.034),
            BLACK,
            Mat3::from_rotation_y(if center == REAR { 0.4 } else { -0.4 }),
            false,
        )?;
    }
    Ok(())
}

pub fn create(options: impl Into<crate::BuildOptions>) -> Result<Asset> {
    let crate::BuildOptions { lod, bake_ao } = options.into();
    let (wheel_segments, tube, spoke, spoke_sides, cog) = match lod {
        0 => (120, 16, 32, 8, 60),
        2 => (48, 8, 20, 5, 24),
        3 => (28, 6, 12, 3, 12),
        _ => return Err(format!("Unsupported bicycle LOD {lod}")),
    };
    let r = Resolution {
        wheel: wheel_segments,
        tube,
        spoke,
        spoke_sides,
        cog,
        lod,
    };
    let mut m = bmesh::new();
    let materials = palette()?;
    wheel(&mut m, REAR, true, r)?;
    wheel(&mut m, FRONT, false, r)?;
    frame(&mut m, r)?;
    cockpit(&mut m, r)?;
    saddle(&mut m, r)?;
    drivetrain(&mut m, r)?;
    brakes(&mut m, r)?;
    m.loops.layers.uv.verify();
    let mut objects = vec![mesh_object("Bicycle", &mut m, &materials, None, false)?];
    bake_detail(
        &mut objects,
        0.025,
        DetailArgs {
            bake_ao,
            samples: if lod == 0 { 24 } else { 12 },
            strength: 0.44,
            ..Default::default()
        },
        &[],
    )?;
    Ok(Asset { objects })
}

#[test]
fn brake_cables_have_gentle_bends_and_fixed_attachments() -> Result<()> {
    for (lod, maximum_turn_degrees) in [(0, 13_f32), (2, 25_f32)] {
        for (path, wheel, side) in brake_paths(lod)?
            .iter()
            .zip([REAR, FRONT])
            .map(|(path, wheel)| (path, wheel, if wheel == REAR { -1. } else { 1. }))
        {
            assert_eq!(
                path[0],
                if wheel == REAR {
                    rear_cable_exit().1
                } else {
                    Vec3::new(0.374, side * 0.152, 0.976)
                }
            );
            assert_eq!(
                *path.last().unwrap(),
                if wheel == REAR {
                    caliper_center(REAR) + Vec3::Z * 0.012
                } else {
                    front_caliper_entry()
                }
            );
            for span in path.windows(3) {
                let a = span[1] - span[0];
                let b = span[2] - span[1];
                assert!(a.length() > CABLE_RADIUS && b.length() > CABLE_RADIUS);
                let turn = a.angle_between(b).to_degrees();
                assert!(
                    turn < maximum_turn_degrees,
                    "LOD {lod}: {turn} degree cable bend"
                );
            }
            for &p in path {
                for wheel in [REAR, FRONT] {
                    let radial_distance = Vec2::new(p.x - wheel.x, p.z - wheel.z).length();
                    if (0.296 - CABLE_RADIUS..=0.350 + CABLE_RADIUS).contains(&radial_distance) {
                        assert!(
                            p.y.abs() > 0.022 + CABLE_RADIUS,
                            "Cable intersects tire or rim"
                        );
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn rear_brake_housing_leaves_its_ferrule_smoothly() -> Result<()> {
    let (base, exit, axis) = rear_cable_exit();
    let offset = base - brake_lever_clamp(-1.);
    assert!(Vec2::new(offset.x, offset.z).length() < 0.018 && offset.y.abs() < 0.013);
    for lod in [0, 2] {
        let [path, _] = brake_paths(lod)?;
        assert_eq!(path[0], exit);
        assert!((path[1] - exit).normalize().dot(axis) > 0.99);
        let guide = Vec3::new(0.20, -0.017, 0.824);
        let end = path
            .iter()
            .position(|p| p.distance(guide) < 1e-6)
            .ok_or("Missing rear frame guide")?;
        let free = &path[..=end];
        let length: f32 = free.windows(2).map(|w| w[0].distance(w[1])).sum();
        assert!((length - 0.412).abs() < 0.002);
        for &p in free {
            let head_axis = HEAD_TOP - HEAD_BOTTOM;
            let t = ((p - HEAD_BOTTOM).dot(head_axis) / head_axis.length_squared()).clamp(0., 1.);
            assert!(p.distance(HEAD_BOTTOM + head_axis * t) > 0.024 + CABLE_RADIUS);
        }
    }
    Ok(())
}

#[test]
fn front_brake_droops_under_gravity_and_follows_the_guides() -> Result<()> {
    let [upper, lower] = front_brake_guides();
    let blade = fork_blade_path(1.);
    for lod in [0, 2] {
        let [_, path] = brake_paths(lod)?;
        let end = path
            .iter()
            .position(|p| p.distance(upper.housing) < 1e-6)
            .ok_or("Missing upper brake guide contact")?;
        assert!(path.iter().any(|p| p.distance(lower.housing) < 1e-6));
        let start = path[0];
        let free = &path[..=end];
        let length: f32 = free.windows(2).map(|w| w[0].distance(w[1])).sum();
        assert!((length - start.distance(upper.housing) - 0.003).abs() < 0.00025);
        let horizontal = (upper.housing - start).truncate();
        for p in &free[1..end] {
            let t = (p.truncate() - start.truncate()).dot(horizontal) / horizontal.length_squared();
            assert!((0. ..1.).contains(&t));
            assert!(p.z < start.lerp(upper.housing, t).z);
        }
        // Sample the housing centreline against the tapered fork sections;
        // an eye or collar may touch the blade, but the cable must clear it.
        for span in path.windows(2) {
            for t in [0., 0.5, 1.] {
                let p = span[0].lerp(span[1], t);
                for (section, radii) in blade.windows(2).zip([[0.015, 0.012], [0.012, 0.009]]) {
                    let axis = section[1] - section[0];
                    let along = ((p - section[0]).dot(axis) / axis.length_squared()).clamp(0., 1.);
                    let radius = radii[0] + (radii[1] - radii[0]) * along;
                    assert!(
                        p.distance(section[0] + axis * along) > radius + CABLE_RADIUS,
                        "LOD {lod}: front brake housing penetrates the fork"
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn bicycle_levels_preserve_bounds_and_closed_parts() -> Result<()> {
    use std::collections::HashMap;
    for (lod, triangles) in [(0, 24844), (2, 8110), (3, 3240)] {
        let asset = create(lod)?;
        assert_eq!(asset.objects.len(), 1);
        let object = &asset.objects[0];
        assert_eq!(object.name, "Bicycle");
        assert_eq!(object.matrix_world(), Mat4::IDENTITY);
        let mesh = &object.data;
        assert!(!mesh.validate());
        assert_eq!(mesh.loop_triangles.len(), triangles);
        assert!(triangles <= pipeline::export::TRIANGLE_BUDGETS[lod as usize]);
        assert_eq!(mesh.corner_normals.len(), mesh.loops.len());
        assert_eq!(mesh.detail.len(), mesh.vertices.len());
        assert!(mesh.detail.iter().any(|d| d[0] < 255));
        assert!(
            mesh.polygons
                .iter()
                .all(|p| p.material_index < mesh.materials.len())
        );
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for v in &mesh.vertices {
            lo = lo.min(v.co);
            hi = hi.max(v.co);
        }
        assert!(lo.abs_diff_eq(Vec3::new(-0.895, -0.297, 0.), 0.0001));
        assert!(hi.abs_diff_eq(Vec3::new(0.895, 0.297, 1.001), 0.003));
        for center in [REAR, FRONT] {
            let contact = center - Vec3::Z * 0.350;
            assert!(mesh.vertices.iter().any(|v| v.co.distance(contact) < 1e-6));
        }
        // Each component is solid and consistently wound, including the
        // tire/rim annuli, toothed chainrings and coarse closed chain strip.
        let mut edges: HashMap<(usize, usize), (i32, usize)> = HashMap::new();
        for p in &mesh.polygons {
            let v = &p.vertices;
            for (&a, &b) in v.iter().zip(v.iter().cycle().skip(1)) {
                let (key, direction) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                let entry = edges.entry(key).or_default();
                entry.0 += direction;
                entry.1 += 1;
            }
        }
        assert!(
            edges.values().all(|&e| e == (0, 2)),
            "LOD {lod} has an open or mis-wound edge"
        );
    }
    for lod in [1, 4, 5] {
        assert!(create(lod).is_err());
    }
    Ok(())
}

#[test]
fn bicycle_without_ao_retains_geometry() -> Result<()> {
    let fast = create(crate::BuildOptions {
        lod: 3,
        bake_ao: false,
    })?;
    let full = create(3)?;
    let (a, b) = (&fast.objects[0].data, &full.objects[0].data);
    assert!(a.detail.is_empty());
    assert_eq!(a.materials, b.materials);
    assert!(
        a.vertices
            .iter()
            .map(|v| v.co)
            .eq(b.vertices.iter().map(|v| v.co))
    );
    assert!(
        a.loop_triangles
            .iter()
            .map(|t| t.vertices)
            .eq(b.loop_triangles.iter().map(|t| t.vertices))
    );
    Ok(())
}
