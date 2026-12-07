//! Bounded little-endian byte codec. Lengths are checked against their limits
//! before any item is read, and decoded lists never trust a declared count
//! for allocation.
use std::marker::PhantomData;

use vizier_core::Hash256;

use crate::CodecError;

/// Largest complete artifact either codec half accepts.
pub const MAX_ARTIFACT_BYTES: usize = 16 * 1024 * 1024;
/// Largest single section or game payload.
pub const MAX_SECTION_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const MAX_COLLECTION_ITEMS: usize = 1_000_000;
const MAX_STRING_BYTES: usize = 1_048_576;

/// Appends artifact bytes. `E` is the caller's error type.
pub struct Encoder<E = CodecError> {
    bytes: Vec<u8>,
    error: PhantomData<fn() -> E>,
}

impl<E> Default for Encoder<E> {
    fn default() -> Self {
        Self {
            bytes: Vec::new(),
            error: PhantomData,
        }
    }
}

impl<E: From<CodecError>> Encoder<E> {
    /// Reserves space for `additional` more bytes.
    ///
    /// # Errors
    /// [`CodecError::Capacity`] when the allocation is refused.
    pub fn reserve(&mut self, additional: usize) -> Result<(), E> {
        self.bytes
            .try_reserve(additional)
            .map_err(|_| CodecError::Capacity.into())
    }

    #[must_use]
    pub fn finish(self) -> Vec<u8> {
        self.bytes
    }

    pub fn raw(&mut self, value: &[u8]) {
        self.bytes.extend_from_slice(value);
    }

    pub fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    pub fn bool(&mut self, value: bool) {
        self.u8(u8::from(value));
    }

    pub fn u16(&mut self, value: u16) {
        self.raw(&value.to_le_bytes());
    }

    pub fn u32(&mut self, value: u32) {
        self.raw(&value.to_le_bytes());
    }

    pub fn u64(&mut self, value: u64) {
        self.raw(&value.to_le_bytes());
    }

    pub fn i64(&mut self, value: i64) {
        self.raw(&value.to_le_bytes());
    }

    pub fn hash(&mut self, value: Hash256) {
        self.raw(&value.0);
    }

    /// Writes a length-prefixed UTF-8 string.
    ///
    /// # Errors
    /// [`CodecError::Capacity`] when the length does not fit in `u32`.
    pub fn string(&mut self, value: &str) -> Result<(), E> {
        self.bytes(value.as_bytes())
    }

    /// Writes a length-prefixed byte string.
    ///
    /// # Errors
    /// [`CodecError::Capacity`] when the length does not fit in `u32`.
    pub fn bytes(&mut self, value: &[u8]) -> Result<(), E> {
        let length = u32::try_from(value.len()).map_err(|_| CodecError::Capacity)?;
        self.u32(length);
        self.raw(value);
        Ok(())
    }

    /// Writes a collection length.
    ///
    /// # Errors
    /// [`CodecError::Capacity`] when the length does not fit in `u32`.
    pub fn len(&mut self, length: usize) -> Result<(), E> {
        self.u32(u32::try_from(length).map_err(|_| CodecError::Capacity)?);
        Ok(())
    }

    /// Writes a presence flag and, when present, the value.
    ///
    /// # Errors
    /// Whatever `encode` returns.
    pub fn option<T>(
        &mut self,
        value: Option<&T>,
        encode: impl FnOnce(&mut Self, &T) -> Result<(), E>,
    ) -> Result<(), E> {
        self.bool(value.is_some());
        if let Some(value) = value {
            encode(self, value)?;
        }
        Ok(())
    }
}

/// Writes a collection length and then each value.
///
/// # Errors
/// [`CodecError::Capacity`] for an oversized collection, or whatever `encode`
/// returns.
pub fn encode_vec<'a, T: 'a, I, E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    values: I,
    mut encode: impl FnMut(&mut Encoder<E>, &T) -> Result<(), E>,
) -> Result<(), E>
where
    I: IntoIterator<Item = &'a T>,
    I::IntoIter: ExactSizeIterator,
{
    let values = values.into_iter();
    encoder.len(values.len())?;
    for value in values {
        encode(encoder, value)?;
    }
    Ok(())
}

/// Reads artifact bytes. `E` is the caller's error type.
pub struct Decoder<'a, E = CodecError> {
    bytes: &'a [u8],
    position: usize,
    error: PhantomData<fn() -> E>,
}

impl<E> Clone for Decoder<'_, E> {
    fn clone(&self) -> Self {
        Self {
            bytes: self.bytes,
            position: self.position,
            error: PhantomData,
        }
    }
}

impl<'a, E: From<CodecError>> Decoder<'a, E> {
    /// Starts reading a complete artifact or section.
    ///
    /// # Errors
    /// [`CodecError::ArtifactTooLarge`] beyond [`MAX_ARTIFACT_BYTES`].
    pub fn new(bytes: &'a [u8]) -> Result<Self, E> {
        if bytes.len() > MAX_ARTIFACT_BYTES {
            return Err(CodecError::ArtifactTooLarge.into());
        }
        Ok(Self {
            bytes,
            position: 0,
            error: PhantomData,
        })
    }

    /// Requires that every byte was read.
    ///
    /// # Errors
    /// [`CodecError::TrailingBytes`] when bytes remain.
    pub fn finish(self) -> Result<(), E> {
        if self.position == self.bytes.len() {
            Ok(())
        } else {
            Err(CodecError::TrailingBytes.into())
        }
    }

    #[must_use]
    pub fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.position)
    }

    /// Reads exactly `length` bytes.
    ///
    /// # Errors
    /// [`CodecError::Truncated`] when fewer remain.
    pub fn raw(&mut self, length: usize) -> Result<&'a [u8], E> {
        let end = self
            .position
            .checked_add(length)
            .ok_or(CodecError::Capacity)?;
        let value = self
            .bytes
            .get(self.position..end)
            .ok_or(CodecError::Truncated)?;
        self.position = end;
        Ok(value)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], E> {
        let mut value = [0; N];
        value.copy_from_slice(self.raw(N)?);
        Ok(value)
    }

    /// # Errors
    /// [`CodecError::Truncated`] at the end of input.
    pub fn u8(&mut self) -> Result<u8, E> {
        Ok(self.array::<1>()?[0])
    }

    /// # Errors
    /// [`CodecError::InvalidBoolean`] for any byte other than 0 or 1.
    pub fn bool(&mut self) -> Result<bool, E> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(CodecError::InvalidBoolean.into()),
        }
    }

    /// # Errors
    /// [`CodecError::Truncated`] at the end of input.
    pub fn u16(&mut self) -> Result<u16, E> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    /// # Errors
    /// [`CodecError::Truncated`] at the end of input.
    pub fn u32(&mut self) -> Result<u32, E> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    /// # Errors
    /// [`CodecError::Truncated`] at the end of input.
    pub fn u64(&mut self) -> Result<u64, E> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    /// # Errors
    /// [`CodecError::Truncated`] at the end of input.
    pub fn i64(&mut self) -> Result<i64, E> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    /// # Errors
    /// [`CodecError::Truncated`] at the end of input.
    pub fn hash(&mut self) -> Result<Hash256, E> {
        Ok(Hash256(self.array()?))
    }

    /// Reads a length-prefixed UTF-8 string of at most 1 MiB.
    ///
    /// # Errors
    /// [`CodecError::LimitExceeded`], [`CodecError::Truncated`] or
    /// [`CodecError::InvalidUtf8`].
    pub fn string(&mut self) -> Result<String, E> {
        let bytes = self.bytes(MAX_STRING_BYTES)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| CodecError::InvalidUtf8.into())
    }

    /// Reads a length-prefixed byte string of at most `maximum` bytes.
    ///
    /// # Errors
    /// [`CodecError::LimitExceeded`] or [`CodecError::Truncated`].
    pub fn bytes(&mut self, maximum: usize) -> Result<&'a [u8], E> {
        let length = self.length(maximum)?;
        self.raw(length)
    }

    /// Reads a collection length of at most `maximum` and the global item limit.
    ///
    /// # Errors
    /// [`CodecError::LimitExceeded`] or [`CodecError::Truncated`].
    pub fn length(&mut self, maximum: usize) -> Result<usize, E> {
        let length = usize::try_from(self.u32()?).map_err(|_| CodecError::Capacity)?;
        if length > maximum || length > MAX_COLLECTION_ITEMS {
            return Err(CodecError::LimitExceeded.into());
        }
        Ok(length)
    }

    /// Reads a counted list, decoding each item before reserving room for it.
    ///
    /// # Errors
    /// An invalid count, or the first error `decode` returns.
    pub fn vec<T>(
        &mut self,
        mut decode: impl FnMut(&mut Self) -> Result<T, E>,
    ) -> Result<Vec<T>, E> {
        let length = self.length(MAX_COLLECTION_ITEMS)?;
        let mut values = Vec::new();
        for _ in 0..length {
            // Decode before reserving: an untrusted count alone must not cause
            // a large allocation. Cap normal geometric growth at the encoded
            // length; Result::collect loses this bound and overallocates even
            // the many one-element lists in a production card catalog.
            let value = decode(self)?;
            if values.len() == values.capacity() {
                let capacity = values.capacity().saturating_mul(2).max(4).min(length);
                values
                    .try_reserve_exact(capacity - values.len())
                    .map_err(|_| CodecError::Capacity)?;
            }
            values.push(value);
        }
        Ok(values)
    }

    /// Reads a presence flag and, when set, the value.
    ///
    /// # Errors
    /// [`CodecError::InvalidBoolean`], or whatever `decode` returns.
    pub fn option<T>(
        &mut self,
        decode: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<Option<T>, E> {
        self.bool()?.then(|| decode(self)).transpose()
    }
}
