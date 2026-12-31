//! A fast 64-bit hasher for maps keyed by ids and for signatures that only
//! order the entities of one state. Each word is folded in by a multiply and
//! a shift; it stands up to nothing adversarial and is never a key of its
//! own.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// A map hashed by [`FastHasher`].
pub type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;

/// A set hashed by [`FastHasher`].
pub(crate) type FastSet<T> = HashSet<T, BuildHasherDefault<FastHasher>>;

#[derive(Clone)]
pub struct FastHasher(u64);

impl FastHasher {
    pub const fn new(seed: u64) -> Self {
        Self(seed ^ 0x9e37_79b9_7f4a_7c15)
    }

    fn word(&mut self, value: u64) {
        let mixed = (self.0 ^ value).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = mixed ^ (mixed >> 32);
    }
}

impl Default for FastHasher {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Hasher for FastHasher {
    fn finish(&self) -> u64 {
        let mut value = self.0;
        value ^= value >> 29;
        value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value ^ (value >> 32)
    }
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.word(u64::from_le_bytes(word));
        }
        self.word(bytes.len() as u64);
    }
    fn write_u8(&mut self, value: u8) {
        self.word(u64::from(value));
    }
    fn write_u16(&mut self, value: u16) {
        self.word(u64::from(value));
    }
    fn write_u32(&mut self, value: u32) {
        self.word(u64::from(value));
    }
    fn write_u64(&mut self, value: u64) {
        self.word(value);
    }
    fn write_i64(&mut self, value: i64) {
        #[allow(clippy::cast_sign_loss, reason = "the bits are hashed, not the value")]
        self.word(value as u64);
    }
    fn write_usize(&mut self, value: usize) {
        self.word(value as u64);
    }
}
