use std::fmt;
use std::io;

pub type Seed = [u64; 4];

#[derive(Debug, PartialEq, Eq)]
pub enum SeedError {
    Length,
    NotHex,
    Zero,
}

impl fmt::Display for SeedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SeedError::Length => f.write_str("a seed is 64 hex characters"),
            SeedError::NotHex => f.write_str("a seed holds only hex characters"),
            SeedError::Zero => f.write_str("a seed of all zeros never rolls anything but zero"),
        }
    }
}

impl std::error::Error for SeedError {}

const JUMP: [u64; 4] = [
    0x180e_c6d3_3cfd_0aba,
    0xd5a6_1266_f0c9_392c,
    0xa958_2618_e03f_c9aa,
    0x39ab_dc45_29b1_661c,
];

#[derive(Debug)]
pub struct Dice {
    seed: Seed,
    state: Seed,
}

impl Dice {
    pub fn from_kernel() -> io::Result<Self> {
        let mut bytes = [0u8; 32];
        let mut filled = 0;
        while filled < bytes.len() {
            match rustix::rand::getrandom(
                &mut bytes[filled..],
                rustix::rand::GetRandomFlags::empty(),
            ) {
                Ok(got) => filled += got,
                Err(rustix::io::Errno::INTR) => continue,
                Err(errno) => return Err(errno.into()),
            }
        }
        let mut seed: Seed = [0; 4];
        let (chunks, _) = bytes.as_chunks::<8>();
        for (word, chunk) in seed.iter_mut().zip(chunks) {
            *word = u64::from_le_bytes(*chunk);
        }
        if seed == [0; 4] {
            seed[0] = 1;
        }
        Ok(Self { seed, state: seed })
    }

    pub fn from_seed(seed: Seed) -> Result<Self, SeedError> {
        if seed == [0; 4] {
            return Err(SeedError::Zero);
        }
        Ok(Self { seed, state: seed })
    }

    pub fn from_hex(hex: &str) -> Result<Self, SeedError> {
        if hex.len() != 64 {
            return Err(SeedError::Length);
        }
        if !hex.is_ascii() {
            return Err(SeedError::NotHex);
        }
        let mut seed: Seed = [0; 4];
        for (i, word) in seed.iter_mut().enumerate() {
            let chunk = &hex[i * 16..(i + 1) * 16];
            if !chunk.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(SeedError::NotHex);
            }
            *word = u64::from_str_radix(chunk, 16).map_err(|_| SeedError::NotHex)?;
        }
        Self::from_seed(seed)
    }

    pub fn seed(&self) -> Seed {
        self.seed
    }

    pub fn hex(&self) -> String {
        format!(
            "{:016x}{:016x}{:016x}{:016x}",
            self.seed[0], self.seed[1], self.seed[2], self.seed[3]
        )
    }

    #[must_use]
    pub fn roll(&mut self) -> u64 {
        let s = &mut self.state;
        let result = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        result
    }

    #[must_use]
    pub fn between(&mut self, low: u64, high: u64) -> u64 {
        assert!(low <= high, "between needs low to be at most high");
        let range = (high - low).wrapping_add(1);
        if range == 0 {
            return self.roll();
        }
        let mut product = u128::from(self.roll()) * u128::from(range);
        let mut leftover = product as u64;
        if leftover < range {
            let threshold = range.wrapping_neg() % range;
            while leftover < threshold {
                product = u128::from(self.roll()) * u128::from(range);
                leftover = product as u64;
            }
        }
        low + (product >> 64) as u64
    }

    #[must_use]
    pub fn unit(&mut self) -> f64 {
        (self.roll() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    #[must_use]
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        if items.is_empty() {
            return None;
        }
        let index = self.between(0, items.len() as u64 - 1) as usize;
        items.get(index)
    }

    #[must_use]
    pub fn weighted(&mut self, weights: &[u32]) -> Option<usize> {
        let total: u64 = weights.iter().map(|&w| u64::from(w)).sum();
        if total == 0 {
            return None;
        }
        let mut roll = self.between(0, total - 1);
        for (i, &weight) in weights.iter().enumerate() {
            let weight = u64::from(weight);
            if roll < weight {
                return Some(i);
            }
            roll -= weight;
        }
        None
    }

    #[must_use]
    pub fn heavy_tail(&mut self, alpha: f64) -> u64 {
        assert!(alpha > 0.0, "heavy_tail needs alpha above zero");
        let tail = 1.0 - self.unit();
        let count = tail.powf(-1.0 / alpha).floor();
        if count >= 18_446_744_073_709_551_616.0 {
            return u64::MAX;
        }
        count as u64
    }

    #[must_use]
    pub fn split(&mut self) -> Dice {
        let start = self.state;
        self.jump();
        Dice {
            seed: start,
            state: start,
        }
    }

    fn jump(&mut self) {
        let mut jumped: Seed = [0; 4];
        for word in JUMP {
            for bit in 0..64 {
                if word & (1u64 << bit) != 0 {
                    for (j, s) in jumped.iter_mut().zip(self.state) {
                        *j ^= s;
                    }
                }
                let _ = self.roll();
            }
        }
        self.state = jumped;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_reference_xoshiro256starstar() {
        let mut dice = Dice::from_seed([1, 2, 3, 4]).unwrap();
        let expected = [11520, 0, 1509978240, 1215971899390074240];
        for want in expected {
            assert_eq!(dice.roll(), want);
        }
    }

    #[test]
    fn replays_from_its_hex() {
        let mut first = Dice::from_kernel().unwrap();
        let mut again = Dice::from_hex(&first.hex()).unwrap();
        for _ in 0..1000 {
            assert_eq!(first.roll(), again.roll());
        }
    }

    #[test]
    fn a_child_replays_from_its_own_seed_and_differs_from_the_parent() {
        let mut parent = Dice::from_seed([1, 2, 3, 4]).unwrap();
        let mut child = parent.split();
        let mut replay = Dice::from_hex(&child.hex()).unwrap();
        let mut differs = false;
        for _ in 0..1000 {
            let c = child.roll();
            assert_eq!(c, replay.roll());
            if parent.roll() != c {
                differs = true;
            }
        }
        assert!(differs);
        let second = parent.split();
        assert_ne!(second.hex(), child.hex());
    }

    #[test]
    fn between_is_fair() {
        let mut dice = Dice::from_kernel().unwrap();
        let mut counts = [0u32; 6];
        for _ in 0..600_000 {
            counts[(dice.between(3, 8) - 3) as usize] += 1;
        }
        for count in counts {
            assert!((97_000..103_000).contains(&count), "{counts:?}");
        }
        let _ = dice.between(0, u64::MAX);
    }

    #[test]
    #[should_panic(expected = "between needs low to be at most high")]
    fn between_refuses_low_above_high() {
        let mut dice = Dice::from_kernel().unwrap();
        let _ = dice.between(5, 3);
    }

    #[test]
    fn weights_load_the_dice_and_zero_never_rolls() {
        let mut dice = Dice::from_kernel().unwrap();
        let weights = [0, 10, 0, 10, 1];
        let mut counts = [0u32; 5];
        for _ in 0..210_000 {
            counts[dice.weighted(&weights).unwrap()] += 1;
        }
        assert_eq!(counts[0], 0);
        assert_eq!(counts[2], 0);
        assert!((97_000..103_000).contains(&counts[1]), "{counts:?}");
        assert!((97_000..103_000).contains(&counts[3]), "{counts:?}");
        assert!((9_000..11_000).contains(&counts[4]), "{counts:?}");
        assert_eq!(dice.weighted(&[0, 0]), None);
        assert_eq!(dice.weighted(&[]), None);
    }

    #[test]
    fn pick_takes_any_list() {
        let mut dice = Dice::from_kernel().unwrap();
        let items = [7, 8, 9];
        let mut counts = [0u32; 3];
        for _ in 0..30_000 {
            counts[(dice.pick(&items).unwrap() - 7) as usize] += 1;
        }
        for count in counts {
            assert!((9_500..10_500).contains(&count), "{counts:?}");
        }
        let names = vec![String::from("a")];
        assert_eq!(dice.pick(&names).map(String::as_str), Some("a"));
        let empty: [u8; 0] = [];
        assert_eq!(dice.pick(&empty), None);
    }

    #[test]
    fn heavy_tail_is_mostly_small_and_sometimes_huge() {
        let mut dice = Dice::from_kernel().unwrap();
        let (mut small, mut mid, mut big) = (0u32, 0u32, 0u32);
        for _ in 0..1_000_000 {
            match dice.heavy_tail(1.2) {
                0 => panic!("a wave always has at least one stomp"),
                1..=20 => small += 1,
                21..=1000 => mid += 1,
                _ => big += 1,
            }
        }
        assert!(
            small > 960_000 && mid > 20_000 && big > 0,
            "{small} {mid} {big}"
        );
    }

    #[test]
    fn bad_seeds_are_refused() {
        assert_eq!(Dice::from_seed([0; 4]).unwrap_err(), SeedError::Zero);
        assert_eq!(Dice::from_hex("zz").unwrap_err(), SeedError::Length);
        assert_eq!(
            Dice::from_hex(&"g".repeat(64)).unwrap_err(),
            SeedError::NotHex
        );
        assert_eq!(
            Dice::from_hex(&"é".repeat(32)).unwrap_err(),
            SeedError::NotHex
        );
        assert_eq!(
            Dice::from_hex(&"0".repeat(64)).unwrap_err(),
            SeedError::Zero
        );
    }
}
