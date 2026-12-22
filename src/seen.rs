//! Fingerprints of texts: what was refused once is known again, also a little changed.

use crate::error::Error;
use crate::fold::{Twins, fold, letter, wide};

/// How many letters a text needs to be compared.
const LEAST: usize = 16;

/// The fingerprint of a text. Two texts that are nearly the same have nearly the same one.
///
/// It says nothing about case, spaces, signs and whatever else can be written differently. How it is made never changes once published.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextPrint(pub u64);

impl TextPrint {
    /// Up to so many of the 64 bits apart two texts are nearly the same.
    pub const NEAR: u32 = 10;

    /// Of a text of 1 MiB at most. None if it has fewer than 16 letters: too little to tell it from others.
    pub fn of(text: &str) -> Result<Option<Self>, Error> {
        let glyphs = fold(text, Twins::Judge)?;
        let letters: Vec<char> = glyphs.iter().map(|g| g.c).filter(|c| letter(*c)).collect();
        if letters.len() < LEAST {
            return Ok(None);
        }
        // Of 64 orders of all parts, one bit of the first part in each.
        let mut first = [u64::MAX; 64];
        for (i, c) in letters.iter().enumerate() {
            // Two Chinese characters say as much as four letters.
            let size = if wide(*c) { 2 } else { 4 };
            let Some(part) = letters.get(i..i + size) else {
                continue;
            };
            let hash = part.iter().fold(7, |hash, c| mix(hash ^ u64::from(*c)));
            for (first, order) in first.iter_mut().zip(ORDERS) {
                *first = (*first).min(mix(hash ^ order));
            }
        }
        let bits = first.iter().enumerate();
        Ok(Some(Self(
            bits.fold(0, |out, (i, first)| out | (first & 1) << i),
        )))
    }

    /// How many bits are different, 0 to 64.
    pub fn apart(&self, other: &Self) -> u32 {
        (self.0 ^ other.0).count_ones()
    }
}

/// Every bit of the number has a say in every bit of the result (the end of SplitMix64).
const fn mix(n: u64) -> u64 {
    let n = (n ^ (n >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let n = (n ^ (n >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    n ^ (n >> 31)
}

#[allow(clippy::indexing_slicing, reason = "it runs while compiling")]
const ORDERS: [u64; 64] = {
    let mut out = [0; 64];
    let mut i = 0;
    while i < 64 {
        out[i] = mix(i as u64 + 99);
        i += 1;
    }
    out
};
