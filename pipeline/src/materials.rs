use crate::prelude::*;
pub struct MaterialArgs<'a> {
    pub metallic: f32,
    pub roughness: f32,
    pub opacity: f32,
    pub double_sided: bool,
    pub emission_color: Option<&'a str>,
    pub emission_strength: f32,
    pub surface: Option<&'a str>,
    pub wear_color: Option<&'a str>,
}
impl Default for MaterialArgs<'_> {
    fn default() -> Self {
        Self {
            metallic: 0.,
            roughness: 0.7,
            opacity: 1.,
            double_sided: false,
            emission_color: None,
            emission_strength: 0.,
            surface: None,
            wear_color: None,
        }
    }
}
fn rgb(hex: &str) -> Result<Vec3> {
    let text = hex.strip_prefix('#').unwrap_or(hex);
    if text.len() != 6 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("invalid sRGB hex colour {hex}"));
    }
    let c = u32::from_str_radix(text, 16).unwrap();
    Ok(Vec3::from_array([16, 8, 0].map(|s| {
        let a = ((c >> s) & 255u32) as f32 / 255.;
        if a <= 0.04045 {
            a / 12.92
        } else {
            ((a + 0.055) / 1.055).powf(2.4)
        }
    })))
}
pub fn pbr_material(name: &str, color: &str, args: MaterialArgs) -> Result<Material> {
    if [args.roughness, args.opacity, args.metallic]
        .iter()
        .any(|p| !(0.0..=1.).contains(p))
        || args.emission_strength < 0.
        || !args.emission_strength.is_finite()
    {
        return Err("invalid PBR factors".into());
    }
    if let Some(key) = args.surface
        && !crate::surfaces::contains(key)
    {
        return Err(format!("unknown surface {key}"));
    }
    Ok(Material {
        name: name.into(),
        diffuse_color: rgb(color)?.extend(args.opacity),
        metallic: args.metallic,
        roughness: args.roughness,
        emission_color: rgb(args.emission_color.unwrap_or(color))?,
        emission_strength: args.emission_strength,
        use_backface_culling: !args.double_sided,
        surface: args.surface.map(str::to_owned),
        wear_color: args.wear_color.map(rgb).transpose()?,
    })
}
pub fn mesh_object(
    name: &str,
    bm: &mut BMesh,
    materials: &[Material],
    pivot: Option<Vec3>,
    recalculate_normals: bool,
) -> Result<Object> {
    if bm
        .faces
        .iter()
        .any(|f| f.material_index >= materials.len().max(1))
    {
        return Err("invalid material slot".into());
    }
    if recalculate_normals {
        let faces = bm.faces.iter().map(|f| f.id).collect::<Vec<_>>();
        bmesh::ops::recalc_face_normals(bm, &faces)?;
    }
    bm.normal_update();
    let mut obj = Object {
        name: name.into(),
        ..Default::default()
    };
    bm.to_mesh(&mut obj.data)?;
    obj.data.materials = materials.to_vec();
    if let Some(p) = pivot {
        set_pivot(&mut obj, p)?
    }
    let mesh = &mut obj.data;
    // Mesh.uv_layers.new initializes each polygon to a unit tile. BMesh
    // layers are different: intentionally blank corners start at zero.
    if mesh.uv_layers.is_empty() {
        let mut uv = Vec::with_capacity(mesh.loops.len());
        for f in &mesh.polygons {
            if f.loop_total <= 4 {
                uv.extend_from_slice(&[Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y][..f.loop_total]);
            } else {
                let step = std::f32::consts::TAU / f.loop_total as f32;
                uv.extend((0..f.loop_total).map(|i| {
                    let (s, c) = (i as f32 * step).sin_cos();
                    (Vec2::new(s, c) + Vec2::ONE) * 0.5
                }));
            }
        }
        mesh.uv_layers.push(uv);
    }
    let uv = &mut mesh.uv_layers[0];
    for f in &mesh.polygons {
        let corners = f.loop_start..f.loop_start + f.loop_total;
        if uv[corners.clone()].iter().any(|v| *v != Vec2::ZERO) {
            continue;
        }
        let n = f.normal.abs();
        let axis = if n.x >= n.y.max(n.z) {
            0
        } else if n.y >= n.z {
            1
        } else {
            2
        };
        let (u, v) = [(1, 2), (0, 2), (0, 1)][axis];
        let sign = if (axis == 1) ^ (f.normal[axis] < 0.) {
            -1.
        } else {
            1.
        };
        for i in corners {
            let p = mesh.vertices[mesh.loops[i].vertex_index].co;
            uv[i] = Vec2::new(sign * p[u], p[v])
        }
    }
    mesh.calc_tangents()?;
    Ok(obj)
}
