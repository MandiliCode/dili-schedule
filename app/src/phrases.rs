//! Picks which phrasing a friendly message uses, so the same message never says the same
//! thing twice in a row and the order looks random.
//!
//! Every message kind has its own counter. Each time the message comes up again, its counter
//! moves forward by a random step that 2, 3, 4 and 5 don't divide, so `counter % n` lands on
//! a different phrasing than last time for any list of 2 to 6 phrasings.

use std::collections::HashMap;

/// Steps that no list size from 2 to 6 divides (numbers below 60 that share no factor with it).
const STEPS: [u32; 16] = [1, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 49, 53, 59];

/// Counters stay below this, so `% n` works for every n that divides it (2–6 all do).
const CYCLE: u32 = 60;

pub struct Phrases {
    last: HashMap<String, u32>,
    seed: u64,
}

impl Phrases {
    pub fn new(seed: u64) -> Phrases {
        // xorshift must not start at zero.
        Phrases { last: HashMap::new(), seed: seed | 1 }
    }

    /// Seeded from the clock.
    pub fn from_clock() -> Phrases {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Phrases::new(nanos)
    }

    fn roll(&mut self) -> u32 {
        // xorshift64: plenty random for picking a phrase.
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;
        (x >> 32) as u32
    }

    /// The phrasing to use for message `key` this time (use it as `value % n` with n ≤ 6).
    pub fn next(&mut self, key: &str) -> i32 {
        let step = STEPS[(self.roll() as usize) % STEPS.len()];
        let start = self.roll() % CYCLE;
        let value = match self.last.get(key) {
            Some(&v) => (v + step) % CYCLE,
            None => start,
        };
        self.last.insert(key.to_owned(), value);
        value as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_the_same_twice_in_a_row() {
        for seed in 1..50 {
            let mut p = Phrases::new(seed);
            let mut prev = p.next("toast");
            for _ in 0..200 {
                let v = p.next("toast");
                for n in 2..=6 {
                    assert_ne!(v % n, prev % n, "n = {n}, seed = {seed}");
                }
                prev = v;
            }
        }
    }

    #[test]
    fn kinds_have_their_own_counters() {
        let mut p = Phrases::new(7);
        let a = p.next("a");
        // Other messages in between don't matter.
        for _ in 0..5 {
            p.next("b");
        }
        let a2 = p.next("a");
        for n in 2..=6 {
            assert_ne!(a % n, a2 % n);
        }
    }

    #[test]
    fn every_phrasing_comes_up() {
        let mut p = Phrases::new(3);
        let mut seen = [false; 5];
        for _ in 0..100 {
            seen[(p.next("x") % 5) as usize] = true;
        }
        assert!(seen.iter().all(|s| *s));
    }
}
