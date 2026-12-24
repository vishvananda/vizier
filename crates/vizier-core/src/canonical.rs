#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
use sha2::{Digest, Sha256};

// Use the native block compressor on Linux x86-64, including AVX2 machines
// without SHA extensions. Keep the canonical byte stream in one place below.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
struct Sha256(ring::digest::Context);

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
impl Sha256 {
    fn new() -> Self {
        Self(ring::digest::Context::new(&ring::digest::SHA256))
    }

    fn update(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    fn finalize(self) -> ring::digest::Digest {
        self.0.finish()
    }
}

/// A SHA-256 digest used by the first canonical hash profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Hash256(pub [u8; 32]);

impl Hash256 {
    pub const ZERO: Self = Self([0; 32]);
}

impl CanonicalEncode for Hash256 {
    fn encode_canonical(&self, hasher: &mut CanonicalHasher) {
        hasher.hash(*self);
    }
}

/// Domain-separated canonical SHA-256 input builder.
pub struct CanonicalHasher {
    inner: Sha256,
    buffer: [u8; 256],
    buffered: usize,
}

/// Writes a domain value to the versioned canonical hash traversal.
pub trait CanonicalEncode {
    fn encode_canonical(&self, hasher: &mut CanonicalHasher);
}

impl CanonicalHasher {
    #[must_use]
    pub fn new(domain: &[u8]) -> Self {
        let mut result = Self {
            inner: Sha256::new(),
            buffer: [0; 256],
            buffered: 0,
        };
        result.bytes(domain);
        result
    }

    #[inline]
    pub fn tag(&mut self, value: u8) {
        self.write(&[value]);
    }

    /// Encodes an extension tag after the byte-sized tag space is exhausted.
    ///
    /// The leading zero is reserved because canonical semantic tags are
    /// nonzero. Existing `tag` encodings remain byte-for-byte unchanged.
    #[inline]
    pub fn extended_tag(&mut self, value: u16) {
        debug_assert!(value > u16::from(u8::MAX));
        self.tag(0);
        self.write(&value.to_le_bytes());
    }

    #[inline]
    pub fn bool(&mut self, value: bool) {
        self.tag(u8::from(value));
    }

    #[inline]
    pub fn u32(&mut self, value: u32) {
        self.write(&value.to_le_bytes());
    }

    #[inline]
    pub fn u64(&mut self, value: u64) {
        self.write(&value.to_le_bytes());
    }

    #[inline]
    pub fn u128(&mut self, value: u128) {
        self.write(&value.to_le_bytes());
    }

    #[inline]
    pub fn i64(&mut self, value: i64) {
        self.write(&value.to_le_bytes());
    }

    /// Adds a length-prefixed byte string.
    ///
    /// # Panics
    ///
    /// Panics only on a platform whose address space can hold a slice longer
    /// than `u64::MAX`; supported Rust targets cannot construct such a slice.
    #[inline]
    pub fn bytes(&mut self, value: &[u8]) {
        self.u64(value.len().try_into().expect("slice length must fit u64"));
        self.write(value);
    }

    #[inline]
    pub fn hash(&mut self, value: Hash256) {
        self.write(&value.0);
    }

    pub fn value(&mut self, value: &impl CanonicalEncode) {
        value.encode_canonical(self);
    }

    // Canonical fields are usually only one to eight bytes. Send them to SHA
    // in blocks, preserving the exact byte stream without a digest update per
    // scalar. Large byte strings bypass this staging buffer.
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        if bytes.len() > self.buffer.len() - self.buffered {
            self.flush();
            if bytes.len() >= self.buffer.len() {
                self.inner.update(bytes);
                return;
            }
        }
        self.buffer[self.buffered..self.buffered + bytes.len()].copy_from_slice(bytes);
        self.buffered += bytes.len();
    }

    fn flush(&mut self) {
        if self.buffered != 0 {
            self.inner.update(&self.buffer[..self.buffered]);
            self.buffered = 0;
        }
    }

    #[must_use]
    pub fn finish(mut self) -> Hash256 {
        self.flush();
        let mut bytes = [0; 32];
        bytes.copy_from_slice(self.inner.finalize().as_ref());
        Hash256(bytes)
    }
}

#[cfg(test)]
mod tests {
    use crate::{ActorId, CanonicalEncode, CheckedI64, EntityId, EventSeq, MatchId};

    use super::CanonicalHasher;

    #[test]
    fn canonical_fields_change_the_hash() {
        let mut first = CanonicalHasher::new(b"vizier-test");
        first.u64(1);
        first.i64(-2);

        let mut second = CanonicalHasher::new(b"vizier-test");
        second.u64(1);
        second.i64(-3);

        assert_ne!(first.finish(), second.finish());
    }

    #[test]
    fn core_encoding_has_a_frozen_known_answer() {
        enum Key {}

        let mut hash = CanonicalHasher::new(b"vizier-core-known-answer-v1");
        ActorId(0x0102_0304_0506_0708).encode_canonical(&mut hash);
        EventSeq(9).encode_canonical(&mut hash);
        MatchId(*b"0123456789abcdef").encode_canonical(&mut hash);
        EntityId::<Key>::from_parts(10, 11).encode_canonical(&mut hash);
        CheckedI64::new(-12).encode_canonical(&mut hash);
        assert_eq!(
            hash.finish().0,
            [
                0xa5, 0x42, 0x87, 0x11, 0x30, 0xc8, 0xa8, 0x30, 0x4c, 0x9b, 0xe1, 0xd5, 0x34, 0xc8,
                0x0c, 0xed, 0x6d, 0x51, 0xfc, 0x42, 0xd7, 0x3d, 0x6a, 0x19, 0x6a, 0x70, 0xed, 0x59,
                0x68, 0x7b, 0x27, 0x10,
            ]
        );
    }
}

#[cfg(test)]
mod streaming_tests {
    use super::{CanonicalHasher, Hash256};
    use sha2::{Digest, Sha256};

    #[test]
    fn buffered_canonical_encoding_matches_unbuffered_sha_at_boundaries() {
        for length in [0, 1, 63, 64, 65, 255, 256, 257, 511, 512, 513, 4096] {
            let mut actual = CanonicalHasher::new(b"buffer-test");
            let mut expected = Sha256::new();
            expected.update(11_u64.to_le_bytes());
            expected.update(b"buffer-test");
            for value in 0..300_u32 {
                actual.tag(7);
                actual.u32(value);
                actual.i64(-i64::from(value));
                expected.update([7]);
                expected.update(value.to_le_bytes());
                expected.update((-i64::from(value)).to_le_bytes());
                if value % 31 == 0 {
                    let bytes = vec![value.to_le_bytes()[0]; length];
                    actual.bytes(&bytes);
                    expected.update((length as u64).to_le_bytes());
                    expected.update(bytes);
                }
            }
            actual.extended_tag(300);
            expected.update([0]);
            expected.update(300_u16.to_le_bytes());
            actual.u128(u128::MAX);
            expected.update(u128::MAX.to_le_bytes());
            actual.hash(Hash256([12; 32]));
            expected.update([12; 32]);
            actual.bool(true);
            expected.update([1]);
            assert_eq!(
                actual.finish(),
                Hash256(expected.finalize().into()),
                "length {length}"
            );
        }
    }
}
