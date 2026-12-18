//! MT19937 with the integer seeding, 53-bit uniform draws and rejection
//! sampling used by Python's random.Random for the original asset recipes.

const N: usize = 624;

pub struct Random {
    state: [u32; N],
    cursor: usize,
}

impl Random {
    pub fn new(seed: u64) -> Self {
        // Integer seeds are consumed as an array of little-endian words.
        let key = [seed as u32, (seed >> 32) as u32];
        let len = if key[1] == 0 { 1 } else { 2 };
        let mut state = [0u32; N];
        state[0] = 19650218;
        for i in 1..N {
            let prev = state[i - 1];
            state[i] = (prev ^ (prev >> 30))
                .wrapping_mul(1812433253)
                .wrapping_add(i as u32);
        }
        let mut i = 1;
        for k in 0..(2 * N - 1) {
            let prev = state[i - 1];
            let mixed = prev ^ (prev >> 30);
            if k < N {
                let j = k % len;
                state[i] = (state[i] ^ mixed.wrapping_mul(1664525))
                    .wrapping_add(key[j])
                    .wrapping_add(j as u32);
            } else {
                state[i] = (state[i] ^ mixed.wrapping_mul(1566083941)).wrapping_sub(i as u32);
            }
            i += 1;
            if i == N {
                state[0] = state[N - 1];
                i = 1;
            }
        }
        state[0] = 1 << 31;
        Self { state, cursor: N }
    }

    fn word(&mut self) -> u32 {
        if self.cursor == N {
            for i in 0..N {
                let combined =
                    (self.state[i] & 0x80000000) | (self.state[(i + 1) % N] & 0x7fffffff);
                self.state[i] = self.state[(i + 397) % N]
                    ^ (combined >> 1)
                    ^ if combined & 1 == 1 { 0x9908b0df } else { 0 };
            }
            self.cursor = 0;
        }
        let mut value = self.state[self.cursor];
        self.cursor += 1;
        value ^= value >> 11;
        value ^= (value << 7) & 0x9d2c5680;
        value ^= (value << 15) & 0xefc60000;
        value ^ (value >> 18)
    }

    pub fn random(&mut self) -> f64 {
        let high = (self.word() >> 5) as u64;
        let low = (self.word() >> 6) as u64;
        ((high << 26) | low) as f64 / (1u64 << 53) as f64
    }

    pub fn uniform(&mut self, low: f32, high: f32) -> f32 {
        (low as f64 + (high as f64 - low as f64) * self.random()) as f32
    }

    /// Sample a nonempty slice, preserving the draw order of random.choice.
    pub fn choice<T: Copy>(&mut self, values: &[T]) -> T {
        assert!(!values.is_empty(), "choice requires at least one value");
        values[self.below(values.len() as u64) as usize]
    }

    pub fn randint(&mut self, a: i32, b: i32) -> i32 {
        assert!(a <= b, "empty random integer range");
        (a as i64 + self.below((b as i64 - a as i64 + 1) as u64) as i64) as i32
    }

    fn below(&mut self, limit: u64) -> u64 {
        let bits = u64::BITS - limit.leading_zeros();
        loop {
            let index = if bits <= 32 {
                (self.word() >> (32 - bits)) as u64
            } else {
                self.word() as u64 | (((self.word() >> (64 - bits)) as u64) << 32)
            };
            if index < limit {
                return index;
            }
        }
    }
}
#[test]
fn seeded_choices_match_python() {
    let mut rng = Random::new(0);
    assert_eq!(rng.random(), 0.8444218515250481);
    assert_eq!(
        (0..12)
            .map(|_| rng.choice(&[1, 2, 3, 4]))
            .collect::<Vec<_>>(),
        [4, 1, 3, 4, 4, 3, 4, 3, 2, 2, 3, 2]
    );
    for _ in 0..1000 {
        rng.random();
    }
    assert_eq!(rng.random(), 0.5039231973300066);
    let mut rng = Random::new(42);
    assert_eq!(rng.random(), 0.6394267984578837);
    assert_eq!(
        (0..12)
            .map(|_| rng.choice(&[1, 2, 3, 4]))
            .collect::<Vec<_>>(),
        [1, 3, 2, 2, 2, 1, 1, 4, 1, 1, 1, 2]
    );
    for _ in 0..1000 {
        rng.random();
    }
    assert_eq!(rng.random(), 0.2121058154233132);
    let mut rng = Random::new(9223372036854821615);
    assert_eq!(rng.random(), 0.29640060365387344);
    assert_eq!(
        (0..12)
            .map(|_| rng.choice(&[1, 2, 3, 4]))
            .collect::<Vec<_>>(),
        [3, 4, 2, 4, 4, 3, 1, 2, 4, 4, 3, 2]
    );
    for _ in 0..1000 {
        rng.random();
    }
    assert_eq!(rng.random(), 0.7562877901897188);
}
