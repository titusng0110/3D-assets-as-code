//! Physical dimensions and recipes for the available finishes.
use crate::{
    baking::{Field, Finish, periodic_noise},
    random::Random,
};
use std::f64::consts::TAU;

pub fn contains(name: &str) -> bool {
    finish(name).is_some()
}

pub fn finish(name: &str) -> Option<Finish> {
    let (field, tile_metres, relief_metres, normal_strength, size): (
        fn(usize) -> Field,
        f64,
        f64,
        f64,
        usize,
    ) = match name {
        "oak" => (|n| wood(n, false), 0.78, 0.003, 0.80, 512),
        "iron" => (iron, 0.36, 0.00055, 0.7, 256),
        "bark" => (|n| wood(n, true), 0.65, 0.009, 0.75, 512),
        "reed" => (reed, 0.54, 0.008, 0.80, 512),
        "stone" => (stone, 0.48, 0.007, 0.75, 256),
        "linen" => (|n| weave(n, false), 0.22, 0.0011, 0.8, 256),
        "trim" => (|n| weave(n, true), 0.065, 0.0008, 0.8, 256),
        "leather" => (|n| skin(n, false), 0.24, 0.0012, 0.65, 256),
        "wool" => (wool, 0.72, 0.005, 0.78, 512),
        "hide" => (|n| skin(n, true), 0.43, 0.005, 0.70, 256),
        "scales" => (scales, 1.06, 0.005, 0.55, 512),
        "membrane" => (membrane, 1.5, 0.002, 0.5, 256),
        "bamboo" => (bamboo, 0.17, 0.00022, 0.76, 512),
        "dumpling_wrapper" => (dumpling_wrapper, 0.036, 0.00023, 0.68, 256),
        "minced_filling" => (minced_filling, 0.030, 0.00068, 0.88, 256),
        "parchment" => (parchment, 0.070, 0.00012, 0.84, 256),
        _ => return None,
    };
    Some(Finish {
        field,
        tile_metres,
        relief_metres,
        normal_strength,
        size,
    })
}

struct Tile {
    state: u128,
    size: usize,
    samples: Vec<[f64; 2]>,
}

impl Tile {
    fn new(size: usize) -> Self {
        // Initial PCG64 stream and state from NumPy default_rng(917).
        let mut tile = Self {
            state: 80857592986770205099609315581919409232,
            size,
            samples: Vec::new(),
        };
        let cloud = tile.noise(5, 5);
        tile.samples = (0..size * size)
            .map(|i| {
                let (u, v) = tile.uv(i);
                [cloud(u, v), tile.draw()]
            })
            .collect();
        tile
    }
    fn draw(&mut self) -> f64 {
        self.state = self
            .state
            .wrapping_mul(47026247687942121848144207491837523525)
            .wrapping_add(133077052279021823191985410893936288445);
        let word = ((self.state >> 64) as u64 ^ self.state as u64)
            .rotate_right((self.state >> 122) as u32);
        (word >> 11) as f64 / (1u64 << 53) as f64
    }
    fn noise(&mut self, columns: usize, rows: usize) -> impl Fn(f64, f64) -> f64 + use<> {
        periodic_noise(&mut || self.draw(), columns, rows)
    }
    fn uv(&self, i: usize) -> (f64, f64) {
        (
            (i % self.size) as f64 / self.size as f64,
            (i / self.size) as f64 / self.size as f64,
        )
    }
    fn field(&self, sample: impl Fn(f64, f64, f64, f64, usize) -> [f64; 3]) -> Field {
        self.samples
            .iter()
            .enumerate()
            .map(|(i, &[cloud, grit])| {
                let (u, v) = self.uv(i);
                sample(u, v, cloud, grit, i)
            })
            .collect()
    }
}

// Tapered strands and forked checks. Wrap both axes, including the stroke width.
fn strokes(size: usize, fur: bool) -> Vec<f64> {
    let mut rng = Random::new(if fur { 524 } else { 766 });
    let mut canvas = vec![if fur { 120_f64 } else { 0. }; size * size];
    let s = size as f64;
    let mut stroke = |points: &[(f64, f64)], width: i32, tone: i32| {
        for (j, segment) in points.windows(2).enumerate() {
            let wide = width + i32::from(width > 1 && j + 1 < points.len() / 2);
            let (x0, y0) = segment[0];
            let (x1, y1) = segment[1];
            let (x0, y0) = (x0.round_ties_even(), y0.round_ties_even());
            let (dx, dy) = (x1.round_ties_even() - x0, y1.round_ties_even() - y0);
            let n = dx.abs().max(dy.abs()).max(1.);
            let length = dx.hypot(dy).max(1.);
            for k in 0..=n as usize {
                let t = k as f64 / n;
                for d in -(wide - 1) / 2..=wide / 2 {
                    let x = (x0 + t * dx + d as f64 * dy / length).round() as isize;
                    let y = (y0 + t * dy - d as f64 * dx / length).round() as isize;
                    canvas[y.rem_euclid(size as isize) as usize * size
                        + x.rem_euclid(size as isize) as usize] = tone as f64;
                }
            }
        }
    };
    for _ in 0..if fur { 5500 } else { 25 } {
        let mut x = rng.random() * s;
        let y = rng.random() * s;
        let length = s * (0.035 + 0.275 * rng.random());
        let drift = (2. * rng.random() - 1.) * if fur { 0.13 } else { 0.05 };
        let mut path = [(0., 0.); 17];
        for (j, p) in path.iter_mut().enumerate() {
            let t = j as f64 / 16.;
            let z = y + length * t;
            let warp = if fur {
                5. * (TAU * (2. * z / s + 0.34 * (TAU * 4. * x / s).sin())).sin()
                    + 1.4 * (TAU * (6. * z / s + 9. * x / s)).sin()
            } else {
                x += 2. * rng.random() - 1.;
                0.
            };
            *p = (x + warp + t * t * drift * length, z);
        }
        if fur {
            stroke(
                &path,
                if rng.random() < 0.8 { 1 } else { 2 },
                rng.randint(12, 244),
            );
        } else {
            stroke(&path, rng.choice(&[1, 1, 2]), rng.randint(145, 255));
            for (i, p) in path[6..].iter_mut().enumerate() {
                p.0 += i as f64 * 0.93
            }
            stroke(&path[6..], 1, 135);
        }
    }
    // Three short separable blur passes, variance 0.58^2 per axis.
    let mut dst = vec![0.; canvas.len()];
    for stride in [1, size] {
        for _ in 0..3 {
            for (i, &c) in canvas.iter().enumerate() {
                let a = if i / stride % size == 0 {
                    c
                } else {
                    canvas[i - stride]
                };
                let b = if i / stride % size == size - 1 {
                    c
                } else {
                    canvas[i + stride]
                };
                dst[i] = (c + (a + b - 2. * c) * (0.58 * 0.58 / 6.)).round();
            }
            std::mem::swap(&mut dst, &mut canvas);
        }
    }
    canvas.iter_mut().for_each(|p| *p /= 255.);
    canvas
}

fn wood(n: usize, bark: bool) -> Field {
    let mut tile = Tile::new(n);
    let ring = tile.noise(6, 3);
    let wobble = tile.noise(19, 6);
    let detail = tile.noise(18, 7);
    let grain = tile.noise(170, 7);
    let rough = tile.noise(23, 6);
    let cracks = strokes(n, false);
    tile.field(|u, v, _, grit, i| {
        let mut axis = u + 0.043 * (ring(u, v) - 0.5) + 0.008 * wobble(u, v);
        let mut knot = 0.;
        for (x, y) in [(0.22, 0.64), (0.78, 0.21)] {
            let dx = u - x;
            let r = dx.hypot((v - y) * 0.55);
            axis -= 0.78 * dx * (-190. * r * r).exp();
            knot += (-950. * r * r).exp() * (0.65 + 0.35 * (460. * r).cos());
        }
        let mut lines = (0.5 + 0.5 * (TAU * (24. * axis + 0.16 * detail(u, v))).sin()).powi(5);
        let g = grain(axis, v);
        let c = cracks[i];
        if bark {
            lines = lines.max((1. - rough(axis, v)).powi(3))
        }
        let h = 0.63 + 0.17 * g + 0.07 * grit - 0.27 * lines - 0.58 * c - 0.31 * knot;
        [
            h,
            0.76 + 0.21 * g + 0.07 * grit - 0.16 * lines - 0.56 * c - 0.37 * knot,
            0.25 * h,
        ]
    })
}

fn wool(n: usize) -> Field {
    let mut tile = Tile::new(n);
    let hair = strokes(n, true);
    let clumps = tile.noise(30, 4);
    tile.field(|u, v, cloud, grit, i| {
        let c = clumps(u + 0.05 * cloud, v);
        let h = hair[i];
        [
            0.48 * c + 0.46 * h + 0.06 * grit,
            0.42 + 0.48 * h + 0.24 * c + 0.04 * grit,
            0.18 * h,
        ]
    })
}

fn reed(n: usize) -> Field {
    let mut tile = Tile::new(n);
    let warp = tile.noise(13, 3);
    let shade = tile.noise(52, 3);
    tile.field(|u, v, _, grit, _| {
        let reed = 52. * u + 0.35 * warp(u, v);
        let stalk = (1. - (2. * reed.fract() - 1.).powi(2)).sqrt();
        let tone = shade((reed.floor() + 0.5) / 52., v);
        [
            0.8 * stalk + 0.2 * tone,
            0.43 + 0.34 * stalk + 0.29 * tone + 0.05 * grit,
            0.22 * stalk,
        ]
    })
}

fn weave(n: usize, trim: bool) -> Field {
    let mut tile = Tile::new(n);
    let threads = if trim { 12 } else { 32 };
    let weave = tile.noise(7, 6);
    let shade = tile.noise(threads, 4);
    tile.field(|u, v, cloud, grit, _| {
        let x = threads as f64 * u + 0.16 * cloud;
        let y = threads as f64 * v + 0.16 * weave(u, v);
        let twill = ((x / 4.).rem_euclid(2.) - 1.).abs() * 4.;
        let over = 0.5 + 0.5 * (TAU * (twill + y) / 4.).cos();
        let yarn = 0.5 + 0.5 * (over * (TAU * x).cos() + (1. - over) * (TAU * y).cos());
        let mut h = 0.70 * yarn + 0.13 * grit + 0.17 * cloud;
        let mut tint = 0.48 + 0.39 * h + 0.18 * shade(u, v) + 0.08 * grit + 0.09 * over;
        if trim {
            let edge = u.min(1. - u);
            let thread = (-((edge - 0.095) / 0.023).powi(2)).exp()
                * (3. * (TAU * 7. * v).sin() + 1.).clamp(0., 1.);
            let inside = f64::from(u8::from(edge > 0.13));
            tint = tint * (0.7 + 0.3 * inside) + 0.47 * thread;
            h = 0.55 * h + 0.4 * thread + 0.04 * inside;
        }
        [h, tint, 0.19 * h]
    })
}

fn scales(n: usize) -> Field {
    let mut tile = Tile::new(n);
    let warp = tile.noise(5, 6);
    let variation: [f64; 80] = std::array::from_fn(|_| tile.draw());
    tile.field(|u, v, cloud, grit, _| {
        let x = 8. * u + 0.25 * (cloud - 0.5);
        let y = 10. * v + 0.27 * (warp(u, v) - 0.5);
        let mut h = 0.;
        let mut shade = 0.;
        for row in [y.floor() - 1., y.floor()] {
            let column = x + 0.5 * row;
            let dx = 2. * column.rem_euclid(1.) - 1.;
            let dy = y - row;
            let rim = 1.38 - 0.38 * dx * dx - dy;
            if dy >= 0. && rim >= 0. {
                let crown = (1. - dx * dx).sqrt() * (2.5 * dy).min(1.);
                h = (0.35 + 0.6 * crown) * (7. * rim).clamp(0., 1.);
                let face = variation
                    [row.rem_euclid(10.) as usize * 8 + column.floor().rem_euclid(8.) as usize];
                shade = 0.65 + 0.24 * face + 0.1 * crown;
            }
        }
        [0.97 * h + 0.03 * grit, shade * (0.79 + 0.21 * h), 0.09 * h]
    })
}

fn membrane(n: usize) -> Field {
    let mut tile = Tile::new(n);
    let veins = tile.noise(12, 7);
    tile.field(|u, v, cloud, grit, _| {
        let vein = (-90. * (veins(u, v) - 0.5).powi(2)).exp();
        [
            0.28 * vein + 0.65 * cloud + 0.07 * grit,
            0.83 + 0.16 * cloud - 0.075 * vein,
            0.09 * cloud,
        ]
    })
}

fn iron(n: usize) -> Field {
    let mut tile = Tile::new(n);
    let scuff = tile.noise(6, 128);
    let pits = tile.noise(50, 50);
    tile.field(|u, v, _, _, _| {
        let s = scuff(u, v);
        let p = (pits(u, v) - 0.7).max(0.) * 2.;
        [
            0.5 + 0.24 * s - 0.45 * p,
            0.78 + 0.2 * s - 0.48 * p,
            0.39 * s,
        ]
    })
}

fn stone(n: usize) -> Field {
    let mut tile = Tile::new(n);
    let a = tile.noise(15, 18);
    let b = tile.noise(51, 49);
    tile.field(|u, v, cloud, grit, _| {
        let h = 0.33 * cloud + 0.31 * a(u, v) + 0.26 * b(u, v) + 0.1 * grit;
        [h, 0.54 + 0.5 * h + 0.12 * grit, 0.13 * h]
    })
}

fn skin(n: usize, hide: bool) -> Field {
    let mut tile = Tile::new(n);
    let folds = tile.noise(9, if hide { 32 } else { 11 });
    let pores = tile.noise(74, 71);
    tile.field(|u, v, cloud, grit, _| {
        let crease = (-120. * (folds(u, v) - 0.5).powi(2)).exp();
        let h = 0.47 + 0.29 * pores(u, v) + 0.17 * grit - 0.35 * crease;
        [h, 0.65 + 0.35 * h + 0.11 * cloud, 0.32 * h]
    })
}

fn bamboo(n: usize) -> Field {
    let mut tile = Tile::new(n);
    let fibres = tile.noise(5, 138);
    let warp = tile.noise(5, 9);
    let patina = tile.noise(8, 14);
    tile.field(|u, v, cloud, grit, _| {
        let f = fibres(u, v);
        let bands = 0.5 + 0.5 * (TAU * (19. * v + 0.26 * warp(u, v))).sin();
        let narrow = (0.68 - f).max(0.).powi(2);
        let p = (1.9 * (patina(u, v) - 0.61)).clamp(0., 1.).powf(1.4);
        let h = 0.44 + 0.29 * f + 0.13 * bands + 0.09 * grit - 0.23 * narrow;
        [
            h,
            0.81 + 0.12 * f + 0.08 * bands + 0.05 * cloud - 0.18 * narrow - 0.22 * p,
            0.14 * h,
        ]
    })
}

fn dumpling_wrapper(n: usize) -> Field {
    let mut tile = Tile::new(n);
    let ripples = tile.noise(12, 22);
    let dimples = tile.noise(37, 33);
    let damp = tile.noise(7, 15);
    tile.field(|u, v, cloud, grit, _| {
        let r = ripples(u, v);
        let d = dimples(u, v);
        let wet = ((0.55 * cloud + 0.45 * damp(u, v) - 0.32) / 0.39).clamp(0., 1.);
        let film = wet * wet * (3. - 2. * wet);
        [
            0.38 + 0.42 * r + 0.12 * film + 0.06 * d + 0.015 * grit,
            0.94 + 0.045 * r + 0.035 * d - 0.095 * film,
            0.055 + 0.19 * film,
        ]
    })
}

fn minced_filling(n: usize) -> Field {
    let mut tile = Tile::new(n);
    let grains = tile.noise(23, 25);
    let lumps = tile.noise(10, 12);
    tile.field(|u, v, cloud, grit, _| {
        let g = grains(u, v);
        let creases = (-86. * (g - 0.46).powi(2)).exp();
        let h = 0.24 + 0.34 * lumps(u, v) + 0.32 * g + 0.09 * grit - 0.16 * creases;
        [
            h,
            0.73 + 0.19 * cloud + 0.13 * g - 0.08 * creases,
            0.10 + 0.22 * g,
        ]
    })
}

fn parchment(n: usize) -> Field {
    let mut tile = Tile::new(n);
    let a = tile.noise(48, 119);
    let b = tile.noise(117, 51);
    tile.field(|u, v, cloud, grit, _| {
        let fibres = 0.5 * (a(u, v) + b(u, v));
        [
            0.32 + 0.34 * fibres + 0.10 * grit,
            0.92 + 0.06 * cloud + 0.055 * fibres,
            0.075 * cloud,
        ]
    })
}
