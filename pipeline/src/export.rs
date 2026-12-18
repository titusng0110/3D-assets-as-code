//! Serialization is optional. Native assets do not depend on the GLB writer.
use crate::{Asset, baking::bake, surfaces};
use blender::{
    Result,
    bpy::types::{Material, Mesh},
};
use glam::{Mat4, Quat, Vec2, Vec3};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    io::Write,
    path::Path,
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

/// A fresh empty metric asset has no global scene state.
pub fn reset_scene() -> Asset {
    Asset {
        objects: Vec::new(),
    }
}

pub const TRIANGLE_BUDGETS: [usize; 5] = [100_000, 33_000, 10_000, 3_300, 1_000];

#[derive(Debug, PartialEq)]
pub struct GLBStats {
    pub triangles: usize,
    pub materials: usize,
    pub bytes: usize,
    pub bounds: Option<(Vec3, Vec3)>,
}

/// Geometry and appearance are separated while writing, never joined in a GLB.
pub struct Part {
    pub materials: BTreeMap<String, Value>,
    pub bindings: Vec<Vec<String>>,
    pub sha256: String,
}

fn material(m: &Material) -> Value {
    let mut spec = json!({
        "name":m.name,
        "pbrMetallicRoughness":{
            "baseColorFactor":m.diffuse_color.to_array(),
            "metallicFactor":m.metallic,
            "roughnessFactor":m.roughness
        },
        "doubleSided":!m.use_backface_culling
    });
    if m.diffuse_color.w < 1. {
        spec["alphaMode"] = json!("BLEND")
    }
    if let Some(s) = &m.surface {
        spec["surface"] = json!(s)
    }
    if let Some(w) = m.wear_color {
        spec["wearColor"] = json!(w.to_array())
    }
    let light = m.emission_color * m.emission_strength;
    let strength = light.max_element().max(1.);
    if strength > 1. {
        spec["extensions"] =
            json!({"KHR_materials_emissive_strength":{"emissiveStrength":strength}})
    }
    if light != Vec3::ZERO {
        spec["emissiveFactor"] = json!((light / strength).to_array())
    }
    spec
}

#[derive(Default)]
struct Glb {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}
impl Glb {
    fn accessor(
        &mut self,
        kind: &str,
        component: u32,
        count: usize,
        bytes: impl Iterator<Item = u8>,
    ) -> usize {
        let start = self.bytes.len();
        self.bytes.extend(bytes);
        let length = self.bytes.len() - start;
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        let view = self.views.len();
        self.views
            .push(json!({"buffer":0,"byteOffset":start,"byteLength":length,
            "target":if kind=="SCALAR"{34963}else{34962}}));
        let index = self.accessors.len();
        self.accessors
            .push(json!({"bufferView":view,"count":count,"type":kind,"componentType":component}));
        index
    }

    fn floats<const N: usize>(&mut self, data: impl ExactSizeIterator<Item = [f32; N]>) -> usize {
        let kind = match N {
            2 => "VEC2",
            3 => "VEC3",
            4 => "VEC4",
            _ => unreachable!(),
        };
        self.accessor(
            kind,
            5126,
            data.len(),
            data.flatten().flat_map(f32::to_le_bytes),
        )
    }

    /// Collapse only identical corners. UV seams, hard edges and mirrored
    /// tangent frames must stay split even at a shared geometric vertex.
    fn primitive(&mut self, mesh: &Mesh, corners: &[usize]) -> Result<Value> {
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut uvs = vec![Vec::new(); mesh.uv_layers.len()];
        let mut tangents = Vec::new();
        let mut masks = Vec::new();
        let mut indices = Vec::with_capacity(corners.len());
        let mut remap = HashMap::new();
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = Vec3::splat(f32::NEG_INFINITY);
        for &id in corners {
            let corner = mesh.loops.get(id).ok_or("Invalid face corner")?;
            let vi = corner.vertex_index;
            let co = y_up(mesh.vertices.get(vi).ok_or("Invalid vertex index")?.co);
            let normal = y_up(*mesh.corner_normals.get(id).ok_or("Missing split normals")?)
                .normalize_or_zero();
            // V flips from Blender's UV convention to glTF. Flip the bitangent once as well.
            let tangent = y_up(corner.tangent).extend(-corner.bitangent_sign);
            if !co.is_finite() || !normal.is_finite() || normal == Vec3::ZERO {
                return Err(format!("Invalid position or normal on loop {id}"));
            }
            // Keep the common one-UV-layer case inline. Additional channels
            // are rare, but must still distinguish vertices at secondary seams.
            let mut uv0 = [0; 2];
            let mut extras = Vec::new();
            for (i, layer) in mesh.uv_layers.iter().enumerate() {
                let uv = *layer.get(id).ok_or("Missing per-corner UV")?;
                if !uv.is_finite() {
                    return Err("Nonfinite UV".into());
                }
                let bits = uv.to_array().map(f32::to_bits);
                if i == 0 {
                    uv0 = bits
                } else {
                    extras.push(bits)
                }
            }
            let entry = remap.entry((
                vi,
                normal.to_array().map(f32::to_bits),
                tangent.to_array().map(f32::to_bits),
                uv0,
                extras,
            ));
            if let std::collections::hash_map::Entry::Occupied(hit) = entry {
                indices.push(*hit.get());
                continue;
            }
            let i = positions.len() as u32;
            entry.or_insert(i);
            indices.push(i);
            low = low.min(co);
            high = high.max(co);
            positions.push(co.to_array());
            normals.push(normal.to_array());
            for (layer, out) in mesh.uv_layers.iter().zip(&mut uvs) {
                let Vec2 { x, y } = layer[id];
                out.push([x, 1. - y]);
            }
            if !uvs.is_empty() {
                if !tangent.is_finite()
                    || (tangent.truncate().length_squared() - 1.).abs() > 1e-4
                    || tangent.w.abs() != 1.
                {
                    return Err(format!("Invalid tangent on loop {id}"));
                }
                tangents.push(tangent.to_array());
            }
            if !mesh.detail.is_empty() {
                masks.push(*mesh.detail.get(vi).ok_or("Missing vertex mask")?)
            }
        }
        let count = positions.len();
        let position = self.floats(positions.into_iter());
        self.accessors[position]["min"] = json!(low.to_array());
        self.accessors[position]["max"] = json!(high.to_array());
        let mut attrs = json!({"POSITION":position,"NORMAL":self.floats(normals.into_iter())});
        for (i, uv) in uvs.into_iter().enumerate() {
            attrs[format!("TEXCOORD_{i}")] = json!(self.floats(uv.into_iter()));
        }
        if !tangents.is_empty() {
            attrs["TANGENT"] = json!(self.floats(tangents.into_iter()))
        }
        if !masks.is_empty() {
            let a = self.accessor("VEC4", 5121, count, masks.into_iter().flatten());
            self.accessors[a]["normalized"] = json!(true);
            attrs["_DETAIL"] = json!(a);
        }
        let idx = if count <= 65535 {
            self.accessor(
                "SCALAR",
                5123,
                indices.len(),
                indices.into_iter().flat_map(|i| (i as u16).to_le_bytes()),
            )
        } else {
            self.accessor(
                "SCALAR",
                5125,
                indices.len(),
                indices.into_iter().flat_map(u32::to_le_bytes),
            )
        };
        Ok(json!({"attributes":attrs,"indices":idx}))
    }
}

fn y_up(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.z, -v.y)
}

pub fn separate(asset: &Asset) -> Result<(Vec<u8>, Part)> {
    let mut doc = Glb::default();
    let mut materials = BTreeMap::new();
    let mut bindings = Vec::new();
    let mut nodes = Vec::new();
    let mut meshes = Vec::new();
    for obj in &asset.objects {
        let mesh = &obj.data;
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for tri in &mesh.loop_triangles {
            let slot = mesh
                .polygons
                .get(tri.polygon_index)
                .ok_or("Invalid polygon index")?
                .material_index;
            groups.entry(slot).or_default().extend(tri.loops);
        }
        if groups.is_empty() {
            return Err(format!("{} has no triangles", obj.name));
        }
        let mut primitives = Vec::new();
        let mut slots = Vec::new();
        for (slot, corners) in groups {
            let mat = mesh.materials.get(slot).ok_or("Missing material slot")?;
            if mesh.uv_layers.is_empty() && mat.surface.is_some() {
                return Err("Texture needs UVs".into());
            }
            let spec = material(mat);
            if materials.get(&mat.name).is_some_and(|m| m != &spec) {
                return Err(format!("Conflicting definitions of {}", mat.name));
            }
            materials.insert(mat.name.clone(), spec);
            slots.push(mat.name.clone());
            primitives.push(
                doc.primitive(mesh, &corners)
                    .map_err(|e| format!("{}: {e}", obj.name))?,
            );
        }
        let q = obj.rotation_quaternion;
        let s = obj.scale;
        nodes.push(
            json!({"name":obj.name,"mesh":meshes.len(),"translation":y_up(obj.location).to_array(),
            "rotation":[q.x,q.z,-q.y,q.w],"scale":[s.x,s.z,s.y]}),
        );
        meshes.push(json!({"name":obj.name,"primitives":primitives}));
        bindings.push(slots);
    }
    if nodes.is_empty() {
        return Err("Empty asset".into());
    }
    let roots: Vec<_> = (0..nodes.len()).collect();
    let json = json!({
        "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":roots}],
        "nodes":nodes,"meshes":meshes,"accessors":doc.accessors,
        "bufferViews":doc.views,"buffers":[{"byteLength":doc.bytes.len()}]
    });
    let mut header = serde_json::to_vec(&json).map_err(|e| e.to_string())?;
    header.resize(header.len().next_multiple_of(4), b' ');
    let size =
        u32::try_from(header.len() + doc.bytes.len() + 28).map_err(|_| "GLB exceeds 4 GB")?;
    let mut data = Vec::with_capacity(size as usize);
    data.extend(b"glTF");
    data.extend(2u32.to_le_bytes());
    data.extend(size.to_le_bytes());
    data.extend((header.len() as u32).to_le_bytes());
    data.extend(b"JSON");
    data.extend(header);
    data.extend((doc.bytes.len() as u32).to_le_bytes());
    data.extend(b"BIN\0");
    data.extend(doc.bytes);
    let sha256 = format!("{:x}", Sha256::digest(&data));
    Ok((
        data,
        Part {
            materials,
            bindings,
            sha256,
        },
    ))
}

pub fn write_glb(path: &Path, asset: &Asset) -> Result<Part> {
    let (data, part) = separate(asset)?;
    fs::write(path, data).map_err(|e| e.to_string())?;
    Ok(part)
}

pub fn write_package(path: &Path, parts: &BTreeMap<String, Part>) -> Result<()> {
    let mut models = BTreeMap::new();
    let mut materials = BTreeMap::new();
    let mut used = BTreeSet::new();
    for (filename, part) in parts {
        models.insert(
            filename,
            json!({"sha256":part.sha256,"bindings":part.bindings}),
        );
        for (name, spec) in &part.materials {
            if materials
                .insert(name, spec)
                .is_some_and(|other| other != spec)
            {
                return Err(format!("Material {name} differs between levels"));
            }
            if let Some(key) = spec["surface"].as_str() {
                used.insert(key);
            }
        }
    }
    if materials.is_empty() {
        return Err("Missing asset materials".into());
    }
    let mut surfaces = BTreeMap::new();
    let mut zip = ZipWriter::new(fs::File::create(path).map_err(|e| e.to_string())?);
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(zip::DateTime::default());
    for key in used {
        let data = bake(
            key,
            surfaces::finish(key).ok_or_else(|| format!("Unknown finish {key}"))?,
        )?;
        for (kind, bytes) in data.images {
            zip.start_file(format!("{key}/{kind}.png"), options)
                .map_err(|e| e.to_string())?;
            zip.write_all(&bytes).map_err(|e| e.to_string())?;
        }
        surfaces.insert(key, data.info);
    }
    let manifest = json!({"version":1,"models":models,"materials":materials,"surfaces":surfaces});
    zip.start_file("manifest.json", options)
        .map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut zip, &manifest).map_err(|e| e.to_string())?;
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn u32_at(data: &[u8], offset: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        data.get(offset..)
            .and_then(|bytes| bytes.get(..4))
            .ok_or("Truncated GLB")?
            .try_into()
            .unwrap(),
    ))
}

pub fn read_glb_json(data: &[u8]) -> Result<Value> {
    if data.len() < 20
        || &data[..4] != b"glTF"
        || u32_at(data, 4)? != 2
        || u32_at(data, 8)? as usize != data.len()
        || &data[16..20] != b"JSON"
    {
        return Err("Invalid GLB 2 header".into());
    }
    let len = u32_at(data, 12)? as usize;
    if !len.is_multiple_of(4) || len > data.len() - 20 {
        return Err("Invalid JSON chunk length".into());
    }
    serde_json::from_slice(&data[20..20 + len]).map_err(|e| e.to_string())
}

fn index(value: &Value) -> Result<usize> {
    value
        .as_u64()
        .and_then(|v| usize::try_from(v).ok())
        .ok_or("Expected a nonnegative integer".into())
}

fn transform(node: &Value) -> Result<Mat4> {
    fn array<const N: usize>(value: &Value, default: [f32; N]) -> Result<[f32; N]> {
        if value.is_null() {
            return Ok(default);
        }
        let v = values(value)?;
        if v.len() != N {
            return Err("Invalid node transform dimensions".into());
        }
        let mut result = [0.; N];
        for (out, input) in result.iter_mut().zip(v) {
            *out = input.as_f64().ok_or("Invalid transform")? as f32;
            if !out.is_finite() {
                return Err("Nonfinite transform".into());
            }
        }
        Ok(result)
    }
    if let Some(matrix) = node.get("matrix") {
        Ok(Mat4::from_cols_array(&array(matrix, [0.; 16])?))
    } else {
        let s = Vec3::from_array(array(&node["scale"], [1.; 3])?);
        let q = Quat::from_array(array(&node["rotation"], [0., 0., 0., 1.])?);
        let t = Vec3::from_array(array(&node["translation"], [0.; 3])?);
        if !q.is_normalized() {
            return Err("Invalid node rotation".into());
        }
        Ok(Mat4::from_scale_rotation_translation(s, q, t))
    }
}

fn values(value: &Value) -> Result<&[Value]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "Expected a GLB array".into())
}

fn roots(doc: &Value) -> Result<&[Value]> {
    let scene = doc.get("scene").map(index).transpose()?.unwrap_or(0);
    values(&doc["scenes"][scene]["nodes"])
}

type Layout = Vec<(String, [i64; 16])>;
pub fn layout_signature(path: &Path) -> Result<Layout> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    let doc = read_glb_json(&data)?;
    let mut output = Vec::new();
    for root in roots(&doc)? {
        let node = &doc["nodes"][index(root)?];
        let matrix = transform(node)?
            .to_cols_array()
            .map(|v| (v as f64 * 1e6).round() as i64);
        output.push((node["name"].as_str().unwrap_or("").to_owned(), matrix));
    }
    output.sort();
    Ok(output)
}

pub fn glb_stats(path: &Path) -> Result<GLBStats> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    let doc = read_glb_json(&data)?;
    let end = 20 + u32_at(&data, 12)? as usize;
    let bin = &data[end..];
    if bin.len() < 8 || &bin[4..8] != b"BIN\0" || u32_at(bin, 0)? as usize != bin.len() - 8 {
        return Err("Invalid BIN chunk".into());
    }
    let bin = &bin[8..];
    let mut pending = Vec::new();
    for root in roots(&doc)? {
        pending.push((index(root)?, Mat4::IDENTITY))
    }
    let mut seen = BTreeSet::new();
    let mut triangles = 0usize;
    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = Vec3::splat(f32::NEG_INFINITY);
    while let Some((i, parent)) = pending.pop() {
        if !seen.insert(i) {
            return Err("GLB scene graph must be a forest".into());
        }
        let node = doc["nodes"].get(i).ok_or("Bad node index")?;
        let world = parent * transform(node)?;
        if let Some(children) = node.get("children") {
            for child in values(children)? {
                pending.push((index(child)?, world))
            }
        }
        let Some(mesh) = node.get("mesh") else {
            continue;
        };
        for prim in values(&doc["meshes"][index(mesh)?]["primitives"])? {
            let pos = &doc["accessors"][index(&prim["attributes"]["POSITION"])?];
            let elements = if let Some(a) = prim.get("indices") {
                &doc["accessors"][index(a)?]
            } else {
                pos
            };
            let count = index(&elements["count"])?;
            let increment = match prim.get("mode").map(index).transpose()?.unwrap_or(4) {
                4 => count / 3,
                5 | 6 => count.saturating_sub(2),
                0..=3 => 0,
                _ => return Err("Unsupported primitive mode".into()),
            };
            triangles = triangles
                .checked_add(increment)
                .ok_or("Triangle count overflow")?;
            if pos["componentType"] != 5126 || pos["type"] != "VEC3" || pos.get("sparse").is_some()
            {
                return Err("Expected dense float VEC3 positions".into());
            }
            let view = &doc["bufferViews"][index(&pos["bufferView"])?];
            if view["buffer"] != 0 {
                return Err("External buffer not supported".into());
            }
            let stride = view.get("byteStride").map(index).transpose()?.unwrap_or(12);
            let base = view.get("byteOffset").map(index).transpose()?.unwrap_or(0);
            let offset = pos.get("byteOffset").map(index).transpose()?.unwrap_or(0);
            let length = index(&view["byteLength"])?;
            let count = index(&pos["count"])?;
            if stride < 12
                || count == 0
                || base > bin.len()
                || length > bin.len() - base
                || offset > length
                || length - offset < 12
                || count - 1 > (length - offset - 12) / stride
            {
                return Err("Invalid position accessor range".into());
            }
            for j in 0..count {
                let at = base + offset + j * stride;
                let f = |o| u32_at(bin, at + o).map(f32::from_bits);
                let point = world.transform_point3(Vec3::new(f(0)?, f(4)?, f(8)?));
                if !point.is_finite() {
                    return Err("Nonfinite world position".into());
                }
                low = low.min(point);
                high = high.max(point)
            }
        }
    }
    let materials = doc
        .get("materials")
        .map(values)
        .transpose()?
        .map_or(0, <[Value]>::len);
    Ok(GLBStats {
        triangles,
        materials,
        bytes: data.len(),
        bounds: low.is_finite().then_some((low, high)),
    })
}

fn validate_level(lod: u8, base: &GLBStats, stats: &GLBStats) -> Result<()> {
    let max = TRIANGLE_BUDGETS[lod as usize];
    if !(1..=max).contains(&stats.triangles) {
        return Err(format!(
            "LOD{lod}: {} triangles, expected 1..={max}",
            stats.triangles
        ));
    }
    let (lo, hi) = base.bounds.ok_or("Missing LOD0 bounds")?;
    let (low, high) = stats.bounds.ok_or("Missing bounds")?;
    for i in 0..3 {
        let tolerance = ((hi[i] - lo[i]) * 0.03).max(0.005);
        if (low[i] - lo[i]).abs() > tolerance || (high[i] - hi[i]).abs() > tolerance {
            return Err(format!(
                "LOD{lod}: bounds drift on {} axis, beyond {tolerance} m",
                ["X", "Y", "Z"][i]
            ));
        }
    }
    Ok(())
}

/// Save the whole previous family, including obsolete levels. The backup lives
/// outside staging so even a failure to roll back cannot erase the originals.
fn publish_family(
    dir: &Path,
    staging: &Path,
    stem: &str,
    levels: &[u8],
    package: &str,
) -> Result<()> {
    let backup = dir.join(format!(".{stem}.previous"));
    fs::create_dir(&backup).map_err(|e| format!("Cannot create {}: {e}", backup.display()))?;
    let mut saved = Vec::new();
    let mut published = Vec::new();
    let glb = |lod| format!("{stem}_lod{lod}.glb");

    let mut publish = || -> std::io::Result<()> {
        for name in (0..=4).map(glb).chain(std::iter::once(package.to_owned())) {
            let path = dir.join(&name);
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            if !metadata.is_file() {
                return Err(std::io::Error::other(format!(
                    "Expected a file at {}",
                    path.display()
                )));
            }
            fs::rename(path, backup.join(&name))?;
            saved.push(name);
        }
        for name in levels
            .iter()
            .copied()
            .map(glb)
            .chain(std::iter::once(package.to_owned()))
        {
            fs::rename(staging.join(&name), dir.join(&name))?;
            published.push(name);
        }
        Ok(())
    };

    if let Err(error) = publish() {
        let mut failures = Vec::new();
        for name in published.iter().rev() {
            if let Err(e) = fs::remove_file(dir.join(name)) {
                failures.push(format!("remove {name}: {e}"));
            }
        }
        for name in saved.iter().rev() {
            if let Err(e) = fs::rename(backup.join(name), dir.join(name)) {
                failures.push(format!("restore {name}: {e}"));
            }
        }
        if !failures.is_empty() {
            return Err(format!(
                "Publishing {stem} failed: {error}. Rollback incomplete ({}). Check {}",
                failures.join(", "),
                backup.display()
            ));
        }
        fs::remove_dir(&backup).map_err(|e| format!("{error}. Backup cleanup failed: {e}"))?;
        return Err(format!("Publishing {stem} failed: {error}"));
    }
    fs::remove_dir_all(&backup).map_err(|e| {
        format!(
            "Published {stem}, but could not remove {}: {e}",
            backup.display()
        )
    })
}

/// Stage and validate an entire family before publishing individual files.
pub fn export_lods(
    dir: &Path,
    stem: &str,
    levels: &[u8],
    create: impl Fn(u8) -> Result<Asset>,
) -> Result<Vec<GLBStats>> {
    if levels.first() != Some(&0)
        || levels.windows(2).any(|v| v[0] >= v[1])
        || levels.iter().any(|&v| v > 4)
    {
        return Err(
            "Expected strictly increasing LODs starting with 0 and ending at or below 4".into(),
        );
    }
    if stem.is_empty()
        || !stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("Invalid asset name".into());
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let staging = dir.join(format!(".{stem}.{}.tmp", std::process::id()));
    fs::create_dir(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    let build = || -> Result<Vec<GLBStats>> {
        let mut parts = BTreeMap::new();
        let mut stats = Vec::new();
        let mut layout = Vec::new();
        for &lod in levels {
            let asset = create(lod)?;
            let name = format!("{stem}_lod{lod}.glb");
            let path = staging.join(&name);
            let part = write_glb(&path, &asset)?;
            let row = glb_stats(&path)?;
            let roots = layout_signature(&path)?;
            if lod == 0 {
                layout = roots
            } else if layout != roots {
                return Err(format!("{name}: root names or transforms differ from LOD0"));
            }
            validate_level(lod, stats.first().unwrap_or(&row), &row)?;
            stats.push(row);
            parts.insert(name, part);
        }
        let package = format!("{stem}.materials.zip");
        write_package(&staging.join(&package), &parts)?;
        publish_family(dir, &staging, stem, levels, &package)?;
        Ok(stats)
    };
    let result = build();
    let cleanup = fs::remove_dir_all(&staging);
    if result.is_ok() {
        cleanup.map_err(|e| e.to_string())?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::{bmesh, mesh_object, pbr_material};

    fn triangle(_: u8) -> Result<Asset> {
        let mut bm = bmesh::new();
        let ids = [Vec3::ZERO, Vec3::X, Vec3::Y].map(|p| bm.verts.new(p));
        bm.faces_mut().new(&ids)?;
        let material = pbr_material("Test", "123456", Default::default())?;
        let object = mesh_object("Test", &mut bm, &[material], None, false)?;
        Ok(Asset {
            objects: vec![object],
        })
    }

    #[test]
    fn geometry_contains_no_appearance_and_digests_match() -> Result<()> {
        let mut asset = triangle(0)?;
        asset.objects[0].data.detail = vec![[200, 4, 0, 255]; 3];
        let (bytes, part) = separate(&asset)?;
        let glb = read_glb_json(&bytes)?;
        assert_eq!(part.sha256, format!("{:x}", Sha256::digest(&bytes)));
        assert_eq!(part.bindings, vec![vec!["Test"]]);
        for key in ["materials", "images", "textures"] {
            assert!(glb.get(key).is_none())
        }
        let primitive = &glb["meshes"][0]["primitives"][0];
        assert!(primitive.get("material").is_none());
        let detail = &glb["accessors"][index(&primitive["attributes"]["_DETAIL"])?];
        assert_eq!(detail["normalized"], true);
        assert_eq!(detail["type"], "VEC4");
        assert_eq!(detail["componentType"], 5121);
        assert_eq!(bytes, separate(&asset)?.0);
        assert!(read_glb_json(&bytes[..bytes.len() - 1]).is_err());
        Ok(())
    }

    #[test]
    fn secondary_uv_seam_splits_only_the_affected_corner() -> Result<()> {
        let mut bm = bmesh::new();
        for p in [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y] {
            bm.verts.new(p);
        }
        bm.faces_mut().new(&[0, 1, 2])?;
        bm.faces_mut().new(&[0, 2, 3])?;
        // Explicitly share the first UV chart. Default per-polygon maps
        // would already split the diagonal before introducing the seam.
        let layer = bm.loops.layers.uv.verify();
        for corner in bm.loops.iter_mut() {
            corner[layer].uv = bm.verts[corner.vert].co.truncate();
        }
        let mat = pbr_material("Test", "224466", Default::default())?;
        let mut obj = mesh_object("Patch", &mut bm, &[mat], None, false)?;
        let mut uv = obj.data.uv_layers[0].clone();
        uv[3].x += 0.25;
        obj.data.uv_layers.push(uv);
        let asset = Asset { objects: vec![obj] };
        let (bytes, _) = separate(&asset)?;
        let doc = read_glb_json(&bytes)?;
        let attrs = &doc["meshes"][0]["primitives"][0]["attributes"];
        for key in ["POSITION", "TEXCOORD_0", "TEXCOORD_1", "TANGENT"] {
            assert_eq!(doc["accessors"][index(&attrs[key])?]["count"], 5);
        }
        Ok(())
    }

    #[test]
    fn budgets_and_world_bounds_are_enforced() {
        let base = GLBStats {
            triangles: 1200,
            materials: 0,
            bytes: 0,
            bounds: Some((Vec3::ZERO, Vec3::ONE)),
        };
        assert!(validate_level(4, &base, &base).is_err());
        assert!(validate_level(3, &base, &base).is_ok());
        let shifted = GLBStats {
            bounds: Some((Vec3::ZERO, Vec3::ONE + Vec3::Z * 0.04)),
            ..base
        };
        assert!(validate_level(3, &base, &shifted).is_err());
    }

    #[test]
    fn publish_after_success_only() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("static-asset-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let rows = export_lods(&dir, "test", &[0, 4], triangle)?;
        assert_eq!(rows[0].triangles, 1);
        assert_eq!(rows[0].bounds, Some((Vec3::NEG_Z, Vec3::X)));
        let path = dir.join("test_lod4.glb");
        let bytes = fs::read(&path).unwrap();
        assert!(
            export_lods(&dir, "test", &[0, 4], |lod| {
                let mut asset = triangle(lod)?;
                asset.objects[0].location.x = lod as f32;
                Ok(asset)
            })
            .is_err()
        );
        let package = dir.join("test.materials.zip");
        let saved = fs::read(&package).unwrap();
        assert!(
            export_lods(&dir, "test", &[0, 4], |lod| {
                let mut asset = triangle(lod)?;
                asset.objects[0].data.materials[0].roughness = lod as f32 / 4.;
                Ok(asset)
            })
            .is_err()
        );
        assert_eq!(saved, fs::read(package).unwrap());
        assert_eq!(bytes, fs::read(&path).unwrap());
        assert!(export_lods(&dir, "test", &[0, 0], triangle).is_err());
        export_lods(&dir, "test", &[0], triangle)?;
        assert!(!path.exists());
        fs::remove_dir_all(dir).unwrap();
        Ok(())
    }

    #[test]
    fn blocked_zip_keeps_existing_geometry_and_stale_levels() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("blocked-zip-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        export_lods(&dir, "test", &[0, 4], triangle)?;
        let first = dir.join("test_lod0.glb");
        let stale = dir.join("test_lod4.glb");
        let package = dir.join("test.materials.zip");
        let before = fs::read(&first).unwrap();
        fs::remove_file(&package).unwrap();
        fs::create_dir(&package).unwrap();
        let result = export_lods(&dir, "test", &[0, 2], |level| {
            let mut asset = triangle(level)?;
            asset.objects[0].name = "changed".into();
            Ok(asset)
        });
        let unchanged = fs::read(&first).unwrap() == before;
        let intact = stale.is_file() && !dir.join("test_lod2.glb").exists() && package.is_dir();
        fs::remove_dir_all(dir).unwrap();
        assert!(result.is_err());
        assert!(unchanged && intact);
        Ok(())
    }

    #[test]
    fn failed_final_rename_restores_previous_family() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("rollback-zip-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let staging = dir.join("stage");
        fs::create_dir(&staging).unwrap();
        let package = "test.materials.zip";
        export_lods(&dir, "test", &[0, 4], triangle)?;
        let old = ["test_lod0.glb", "test_lod4.glb", package]
            .map(|name| (name, fs::read(dir.join(name)).unwrap()));
        fs::write(staging.join("test_lod0.glb"), b"replaced").unwrap();
        fs::write(staging.join("test_lod2.glb"), b"added").unwrap();
        // Both GLBs move successfully, then the missing ZIP forces a rename error.
        assert!(publish_family(&dir, &staging, "test", &[0, 2], package).is_err());
        assert!(!staging.join("test_lod2.glb").exists());
        assert!(!dir.join("test_lod2.glb").exists());
        for (name, bytes) in old {
            assert_eq!(fs::read(dir.join(name)).unwrap(), bytes);
        }
        assert!(!dir.join(".test.previous").exists());
        fs::remove_dir_all(dir).unwrap();
        Ok(())
    }
}
