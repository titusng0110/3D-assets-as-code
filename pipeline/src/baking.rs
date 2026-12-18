//! Mesh-independent PBR map generation. All lengths are in metres.
use blender::Result;
use glam::DVec3;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Each sample is [height, sRGB tint, gloss], in image row order.
pub type Field = Vec<[f64; 3]>;

#[derive(Clone, Copy)]
pub struct Finish {
    pub field: fn(usize) -> Field,
    pub tile_metres: f64,
    pub relief_metres: f64,
    pub normal_strength: f64,
    pub size: usize,
}

/// Make a smooth, tileable value noise function. One draw per lattice point,
/// no random state is consumed by sampling, even at warped coordinates.
pub fn periodic_noise(
    draw: &mut dyn FnMut() -> f64,
    columns: usize,
    rows: usize,
) -> impl Fn(f64, f64) -> f64 + use<> {
    assert!(columns > 0 && rows > 0);
    let grid: Vec<_> = (0..columns * rows).map(|_| draw()).collect();
    move |u, v| {
        let (x, y) = (u * columns as f64, v * rows as f64);
        let (i, j) = (x.floor() as isize, y.floor() as isize);
        let (a, b) = (x - x.floor(), y - y.floor());
        let (a, b) = (a * a * (3. - 2. * a), b * b * (3. - 2. * b));
        let cell = |x: isize, y: isize| {
            grid[y.rem_euclid(rows as isize) as usize * columns
                + x.rem_euclid(columns as isize) as usize]
        };
        let row = |k| cell(i, k) * (1. - a) + cell(i + 1, k) * a;
        row(j) * (1. - b) + row(j + 1) * b
    }
}

#[derive(Debug, PartialEq)]
pub struct Baked {
    pub info: Value,
    pub images: BTreeMap<&'static str, Vec<u8>>,
}

fn png(pixels: &[u8], size: u32, color: png::ColorType) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    let mut encoder = png::Encoder::new(&mut output, size, size);
    encoder.set_color(color);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(pixels).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(output)
}

fn byte(t: f64) -> u8 {
    (t.clamp(0., 1.) * 255.).round_ties_even() as u8
}

/// Bake one reusable tile. The PNG streams stay in memory until packaged.
pub fn bake(name: &str, finish: Finish) -> Result<Baked> {
    let Finish {
        field,
        tile_metres,
        relief_metres,
        normal_strength,
        size,
    } = finish;
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("Invalid finish name".into());
    }
    if size == 0
        || size > u32::MAX as usize
        || size
            .checked_mul(size)
            .and_then(|n| n.checked_mul(4))
            .is_none()
        || !tile_metres.is_finite()
        || tile_metres <= 0.
        || !relief_metres.is_finite()
        || relief_metres < 0.
        || !normal_strength.is_finite()
        || normal_strength < 0.
    {
        return Err("Invalid finish dimensions or strength".into());
    }
    let mut data = field(size);
    if data.len() != size * size || data.iter().flatten().any(|v| !v.is_finite()) {
        return Err(format!("{name}: invalid field"));
    }
    for p in &mut data {
        p[0] = p[0].clamp(0., 1.)
    }
    let slope = size as f64 * relief_metres / (2. * tile_metres);
    let mut base = Vec::with_capacity(size * size * 3);
    let mut normals = Vec::with_capacity(size * size * 3);
    let mut ormh = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let [h, tint, gloss] = data[y * size + x];
            let at = |dx: isize, dy: isize| {
                let i = (x as isize + dx).rem_euclid(size as isize) as usize;
                let j = (y as isize + dy).rem_euclid(size as isize) as usize;
                data[j * size + i][0]
            };
            // glTF +Y points against image row order.
            let n = DVec3::new(
                (at(-1, 0) - at(1, 0)) * slope,
                (at(0, 1) - at(0, -1)) * slope,
                1.,
            )
            .normalize();
            let neighbours = (at(0, 3) + at(0, -3) + at(3, 0) + at(-3, 0)) * 0.25;
            let ao = 1. - 0.58 * (neighbours - h).max(0.);
            base.extend([byte(tint); 3]);
            normals.extend(n.to_array().map(|c| byte(0.5 + 0.5 * c)));
            ormh.extend([byte(ao), byte(1. - gloss), 255, byte(h)]);
        }
    }
    let repeat = 1. / tile_metres;
    let mut info = json!({
        "texCoord":0,"scale":[repeat,repeat],"offset":[0,0],
        "heightScaleMeters":relief_metres,"normalStrength":normal_strength,"maps":{}
    });
    let mut images = BTreeMap::new();
    for (key, space, channels, bytes, color) in [
        ("base_color", "sRGB", "RGB", base, png::ColorType::Rgb),
        ("normal", "linear", "XYZ", normals, png::ColorType::Rgb),
        ("ormh", "linear", "RGA", ormh, png::ColorType::Rgba),
    ] {
        info["maps"][key] =
            json!({"space":space,"channels":channels,"file":format!("{name}/{key}.png")});
        images.insert(key, png(&bytes, size as u32, color)?);
    }
    Ok(Baked { info, images })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_wraps_even_for_negative_coordinates() {
        let mut draw = 0.;
        let f = periodic_noise(
            &mut || {
                draw += 0.1;
                draw
            },
            5,
            2,
        );
        assert_eq!(f(-0.25, -0.125), f(1.75, 0.875));
        assert_eq!(f(0., 0.), 0.1);
    }

    #[test]
    fn custom_finish_flat_normal_and_packed_channels() {
        let finish = Finish {
            field: |n| vec![[0.5, 0.3, 0.25]; n * n],
            tile_metres: 0.25,
            relief_metres: 0.006,
            normal_strength: 1.,
            size: 4,
        };
        let data = bake("custom", finish).unwrap();
        assert_eq!(data.info["scale"], json!([4., 4.]));
        for (name, pixel) in [
            ("normal", &[128, 128, 255][..]),
            ("ormh", &[255, 191, 255, 128]),
        ] {
            let mut reader = png::Decoder::new(data.images[name].as_slice())
                .read_info()
                .unwrap();
            let mut bytes = vec![0; reader.output_buffer_size()];
            reader.next_frame(&mut bytes).unwrap();
            assert_eq!(bytes, pixel.repeat(16));
        }
        assert!(bake("../invalid", finish).is_err());
        assert!(
            bake(
                "broken",
                Finish {
                    field: |_| vec![],
                    ..finish
                }
            )
            .is_err()
        );
    }
}
