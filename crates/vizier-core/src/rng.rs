use std::fmt;

use rand::rngs::ChaCha20Rng;
use rand::{Rng, SeedableRng};

use crate::{CanonicalEncode, CanonicalHasher, Hash256, MatchId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RngAlgorithm {
    VizierChaCha20V1,
}

impl RngAlgorithm {
    #[must_use]
    pub const fn stable_tag(self) -> u32 {
        match self {
            Self::VizierChaCha20V1 => 1,
        }
    }
}

impl TryFrom<u32> for RngAlgorithm {
    type Error = RngError;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::VizierChaCha20V1),
            tag => Err(RngError::UnknownAlgorithm { tag }),
        }
    }
}

impl CanonicalEncode for RngAlgorithm {
    fn encode_canonical(&self, hasher: &mut CanonicalHasher) {
        hasher.u32(self.stable_tag());
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RngSnapshot {
    algorithm: RngAlgorithm,
    key: [u8; 32],
    commitment: Hash256,
    stream: u64,
    word_position: u128,
}

impl RngSnapshot {
    /// Restores private RNG state after authenticating it for `match_id`.
    ///
    /// # Errors
    ///
    /// Returns [`RngError::CommitmentMismatch`] if `commitment` was not made
    /// from the supplied match ID and private key.
    pub fn from_private_parts(
        match_id: MatchId,
        algorithm: RngAlgorithm,
        key: [u8; 32],
        commitment: Hash256,
        stream: u64,
        word_position: u128,
    ) -> Result<Self, RngError> {
        if commitment != key_commitment(match_id, algorithm, key) {
            return Err(RngError::CommitmentMismatch);
        }
        Ok(Self {
            algorithm,
            key,
            commitment,
            stream,
            word_position,
        })
    }

    #[must_use]
    pub const fn algorithm(self) -> RngAlgorithm {
        self.algorithm
    }

    /// Returns the secret generator key for private checkpoint serialization.
    #[must_use]
    pub const fn private_key(self) -> [u8; 32] {
        self.key
    }

    #[must_use]
    pub const fn commitment(self) -> Hash256 {
        self.commitment
    }

    #[must_use]
    pub const fn stream(self) -> u64 {
        self.stream
    }

    #[must_use]
    pub const fn word_position(self) -> u128 {
        self.word_position
    }

    /// Bind this exact stream position to a newly authored match identity.
    /// This preserves future draws; it does not derive an independent seed.
    /// Ordinary restore must still authenticate the original commitment.
    #[must_use]
    pub fn for_match_fork(self, match_id: MatchId) -> Self {
        Self {
            commitment: key_commitment(match_id, self.algorithm, self.key),
            ..self
        }
    }
}

impl fmt::Debug for RngSnapshot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RngSnapshot")
            .field("algorithm", &self.algorithm)
            .field("key", &"[REDACTED]")
            .field("commitment", &self.commitment)
            .field("stream", &self.stream)
            .field("word_position", &self.word_position)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RngDraw {
    pub algorithm: RngAlgorithm,
    pub domain: u64,
    pub result: u64,
    pub before_word: u128,
    pub after_word: u128,
}

pub struct DeterministicRng {
    algorithm: RngAlgorithm,
    key: [u8; 32],
    commitment: Hash256,
    inner: ChaCha20Rng,
}

impl Clone for DeterministicRng {
    fn clone(&self) -> Self {
        Self::from_snapshot(self.snapshot())
    }
}

impl DeterministicRng {
    #[must_use]
    pub fn new(match_id: MatchId, private_seed: [u8; 32], stream: u64) -> Self {
        let algorithm = RngAlgorithm::VizierChaCha20V1;
        let mut key_derivation = CanonicalHasher::new(b"vizier-rng-seed-v2");
        algorithm.encode_canonical(&mut key_derivation);
        key_derivation.bytes(&match_id.0);
        key_derivation.bytes(&private_seed);
        Self::from_key(algorithm, key_derivation.finish().0, match_id, stream)
    }

    /// Creates an independent deterministic stream for a non-match subsystem.
    ///
    /// The caller supplies a stable subsystem domain and bounded identity. This
    /// keeps product, draft, bot, and future random streams cryptographically
    /// separate without manufacturing a match identity.
    #[must_use]
    pub fn new_domain(domain: &[u8], identity: &[u8], private_seed: [u8; 32], stream: u64) -> Self {
        let algorithm = RngAlgorithm::VizierChaCha20V1;
        let mut key_derivation = CanonicalHasher::new(b"vizier-rng-domain-v1");
        algorithm.encode_canonical(&mut key_derivation);
        key_derivation.bytes(domain);
        key_derivation.bytes(identity);
        key_derivation.bytes(&private_seed);
        let key = key_derivation.finish().0;
        let mut context = CanonicalHasher::new(b"vizier-rng-domain-context-v1");
        context.bytes(domain);
        context.bytes(identity);
        let context_hash = context.finish().0;
        let mut match_bytes = [0; 16];
        match_bytes.copy_from_slice(&context_hash[..16]);
        Self::from_key(algorithm, key, MatchId(match_bytes), stream)
    }

    fn from_key(
        algorithm: RngAlgorithm,
        key: [u8; 32],
        commitment_context: MatchId,
        stream: u64,
    ) -> Self {
        let mut inner = ChaCha20Rng::from_seed(key);
        inner.set_stream(stream);

        Self {
            algorithm,
            key,
            commitment: key_commitment(commitment_context, algorithm, key),
            inner,
        }
    }

    #[must_use]
    pub fn from_snapshot(snapshot: RngSnapshot) -> Self {
        let mut inner = ChaCha20Rng::from_seed(snapshot.key);
        inner.set_stream(snapshot.stream);
        inner.set_word_pos(snapshot.word_position);
        Self {
            algorithm: snapshot.algorithm,
            key: snapshot.key,
            commitment: snapshot.commitment,
            inner,
        }
    }

    #[must_use]
    pub fn snapshot(&self) -> RngSnapshot {
        RngSnapshot {
            algorithm: self.algorithm,
            key: self.key,
            commitment: self.commitment,
            stream: self.inner.get_stream(),
            word_position: self.inner.get_word_pos(),
        }
    }

    /// Draws an unbiased index from `0..upper` with a pinned rejection method.
    ///
    /// # Errors
    ///
    /// Returns [`RngError::EmptyDomain`] when `upper` is zero.
    pub fn uniform_index(&mut self, upper: u64) -> Result<RngDraw, RngError> {
        if upper == 0 {
            return Err(RngError::EmptyDomain);
        }

        let before_word = self.inner.get_word_pos();
        let threshold = upper.wrapping_neg() % upper;
        let result = loop {
            let value = self.inner.next_u64();
            if value >= threshold {
                break value % upper;
            }
        };

        Ok(RngDraw {
            algorithm: self.algorithm,
            domain: upper,
            result,
            before_word,
            after_word: self.inner.get_word_pos(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RngError {
    CommitmentMismatch,
    EmptyDomain,
    UnknownAlgorithm { tag: u32 },
}

impl fmt::Display for RngError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CommitmentMismatch => formatter.write_str("random state commitment mismatch"),
            Self::EmptyDomain => formatter.write_str("random choice domain is empty"),
            Self::UnknownAlgorithm { tag } => write!(formatter, "unknown RNG algorithm tag {tag}"),
        }
    }
}

impl CanonicalEncode for RngSnapshot {
    fn encode_canonical(&self, hasher: &mut CanonicalHasher) {
        self.algorithm.encode_canonical(hasher);
        self.commitment.encode_canonical(hasher);
        hasher.u64(self.stream);
        hasher.u128(self.word_position);
    }
}

impl CanonicalEncode for RngDraw {
    fn encode_canonical(&self, hasher: &mut CanonicalHasher) {
        self.algorithm.encode_canonical(hasher);
        hasher.u64(self.domain);
        hasher.u64(self.result);
        hasher.u128(self.before_word);
        hasher.u128(self.after_word);
    }
}

impl std::error::Error for RngError {}

fn key_commitment(match_id: MatchId, algorithm: RngAlgorithm, key: [u8; 32]) -> Hash256 {
    let mut commitment = CanonicalHasher::new(b"vizier-rng-key-v2");
    algorithm.encode_canonical(&mut commitment);
    commitment.bytes(&match_id.0);
    commitment.bytes(&key);
    commitment.finish()
}

#[cfg(test)]
mod tests {
    use crate::MatchId;

    use super::{DeterministicRng, RngAlgorithm, RngError, RngSnapshot};

    #[test]
    fn a_match_fork_rebinds_commitment_without_changing_future_draws() {
        let mut source = DeterministicRng::new(MatchId([1; 16]), [7; 32], 3);
        source.uniform_index(19).unwrap();
        let original = source.snapshot();
        let id = MatchId([2; 16]);
        let fork = original.for_match_fork(id);
        assert_ne!(fork.commitment(), original.commitment());
        let restored = RngSnapshot::from_private_parts(
            id,
            fork.algorithm(),
            fork.private_key(),
            fork.commitment(),
            fork.stream(),
            fork.word_position(),
        )
        .unwrap();
        assert_eq!(
            DeterministicRng::from_snapshot(restored)
                .uniform_index(100)
                .unwrap(),
            source.uniform_index(100).unwrap()
        );
        assert!(
            RngSnapshot::from_private_parts(
                MatchId([1; 16]),
                fork.algorithm(),
                fork.private_key(),
                fork.commitment(),
                fork.stream(),
                fork.word_position()
            )
            .is_err()
        );
    }

    #[test]
    fn snapshot_restores_the_next_draw() {
        let mut first = DeterministicRng::new(MatchId(*b"0123456789abcdef"), [7; 32], 4);
        first.uniform_index(17).expect("first draw");
        let snapshot = first.snapshot();
        let expected = first.uniform_index(17).expect("second draw");

        let mut restored = DeterministicRng::from_snapshot(snapshot);
        assert_eq!(restored.uniform_index(17).expect("restored draw"), expected);
    }

    #[test]
    fn zero_domain_does_not_advance() {
        let mut rng = DeterministicRng::new(MatchId([0; 16]), [1; 32], 0);
        let before = rng.snapshot();
        assert!(rng.uniform_index(0).is_err());
        assert_eq!(rng.snapshot(), before);
    }

    #[test]
    fn private_seed_is_bound_to_match() {
        let first = DeterministicRng::new(MatchId([1; 16]), [7; 32], 0).snapshot();
        let second = DeterministicRng::new(MatchId([2; 16]), [7; 32], 0).snapshot();

        assert_ne!(first.private_key(), second.private_key());
        assert_ne!(first.commitment(), second.commitment());
    }

    #[test]
    fn subsystem_domains_are_reproducible_and_separate() {
        let seed = [17; 32];
        let mut first = DeterministicRng::new_domain(b"collection", b"product", seed, 0);
        let mut retry = DeterministicRng::new_domain(b"collection", b"product", seed, 0);
        let mut other = DeterministicRng::new_domain(b"draft", b"product", seed, 0);
        let first_draw = first.uniform_index(10_000).expect("domain should draw");
        let retry_draw = retry.uniform_index(10_000).expect("domain should replay");
        let other_draw = other
            .uniform_index(10_000)
            .expect("other domain should draw");
        assert_eq!(first_draw.result, retry_draw.result);
        assert_ne!(first_draw.result, other_draw.result);
    }

    #[test]
    fn private_parts_reject_wrong_match_or_key() {
        let match_id = MatchId([3; 16]);
        let snapshot = DeterministicRng::new(match_id, [8; 32], 2).snapshot();

        assert_eq!(
            RngSnapshot::from_private_parts(
                MatchId([4; 16]),
                RngAlgorithm::VizierChaCha20V1,
                snapshot.private_key(),
                snapshot.commitment(),
                snapshot.stream(),
                snapshot.word_position(),
            ),
            Err(RngError::CommitmentMismatch)
        );
        let mut altered_key = snapshot.private_key();
        altered_key[0] ^= 1;
        assert_eq!(
            RngSnapshot::from_private_parts(
                match_id,
                RngAlgorithm::VizierChaCha20V1,
                altered_key,
                snapshot.commitment(),
                snapshot.stream(),
                snapshot.word_position(),
            ),
            Err(RngError::CommitmentMismatch)
        );
    }

    #[test]
    fn debug_output_redacts_private_key() {
        let snapshot = DeterministicRng::new(MatchId([5; 16]), [9; 32], 0).snapshot();
        let debug = format!("{snapshot:?}");

        assert!(debug.contains("[REDACTED]"));
        assert!(!debug.contains(&format!("{:?}", snapshot.private_key())));
    }

    #[test]
    fn algorithm_one_has_frozen_draws() {
        let mut rng = DeterministicRng::new(MatchId([0x11; 16]), [0x22; 32], 7);
        let draws =
            [2, 3, 17, u64::MAX].map(|upper| rng.uniform_index(upper).expect("nonempty domain"));
        assert!(
            draws
                .iter()
                .all(|draw| draw.algorithm == RngAlgorithm::VizierChaCha20V1)
        );
        let actual = draws.map(|draw| (draw.result, draw.before_word, draw.after_word));
        assert_eq!(
            actual,
            [
                (0, 0, 2),
                (2, 2, 4),
                (10, 4, 6),
                (3_216_101_584_021_423_982, 6, 8),
            ]
        );
    }
}
