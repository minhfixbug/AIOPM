//! Random password generator (uses the operating system's secure RNG).

use rand::{rngs::OsRng, seq::SliceRandom};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GenOptions {
    pub length: usize,
    pub lowercase: bool,
    pub uppercase: bool,
    pub digits: bool,
    pub symbols: bool,
    /// Leaves out look-alike characters such as l, 1, I, O and 0.
    pub avoid_ambiguous: bool,
}

impl Default for GenOptions {
    fn default() -> Self {
        GenOptions { length: 20, lowercase: true, uppercase: true, digits: true, symbols: true, avoid_ambiguous: false }
    }
}

const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
const SYMBOLS: &str = "!@#$%^&*()-_=+[]{};:,.?/";
const AMBIGUOUS: &str = "lI1O0o";

pub fn generate(opts: &GenOptions) -> String {
    let mut sets: Vec<Vec<char>> = Vec::new();
    for (on, chars) in [(opts.lowercase, LOWER), (opts.uppercase, UPPER), (opts.digits, DIGITS), (opts.symbols, SYMBOLS)] {
        if on {
            let set: Vec<char> = chars.chars().filter(|c| !(opts.avoid_ambiguous && AMBIGUOUS.contains(*c))).collect();
            sets.push(set);
        }
    }
    if sets.is_empty() {
        sets.push(LOWER.chars().collect());
    }
    let length = opts.length.clamp(sets.len().max(4), 128);
    let all: Vec<char> = sets.iter().flatten().copied().collect();
    let mut rng = OsRng;
    // One character from every chosen group, the rest from all of them, then shuffle.
    let mut out: Vec<char> = sets.iter().map(|s| *s.choose(&mut rng).unwrap()).collect();
    while out.len() < length {
        out.push(*all.choose(&mut rng).unwrap());
    }
    out.shuffle(&mut rng);
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_every_group() {
        for _ in 0..200 {
            let p = generate(&GenOptions::default());
            assert_eq!(p.chars().count(), 20);
            assert!(p.chars().any(|c| c.is_ascii_lowercase()));
            assert!(p.chars().any(|c| c.is_ascii_uppercase()));
            assert!(p.chars().any(|c| c.is_ascii_digit()));
            assert!(p.chars().any(|c| SYMBOLS.contains(c)));
        }
        let p = generate(&GenOptions { length: 2, symbols: false, ..Default::default() });
        assert_eq!(p.len(), 4);
    }
}
