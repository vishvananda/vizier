//! Sparse integer evaluation and training weights, independent of a game's encoder.
use std::sync::Arc;
use vizier_core::Hash256;

/// Fixed-point denominator for one logit.
pub const WEIGHT_SCALE: i64 = 4_096;
const WEIGHT_SCALE_F64: f64 = 4_096.0;

/// Opaque context pins supplied by the feature encoder's owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeatureArtifactPins {
    pub schema: u32,
    pub cardpack: Hash256,
    pub format: Hash256,
    pub pool: Hash256,
}

/// What can be wrong with a weight table or its text form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinearModelError<const TOKEN_SLOTS: usize> {
    /// The table is not exactly `TOKEN_SLOTS` long.
    TableLength { expected: usize, found: usize },
    /// The first line is missing or is not this format's header.
    Header,
    /// The header's slot count is missing or unparsable.
    SlotCount,
    /// The weights were fitted for a table this build does not have.
    Schema { slots: usize },
    /// A body line is missing a field or cannot be parsed.
    Entry { line: usize },
    /// A body line names a slot outside the table.
    SlotOutOfRange { slot: usize },
    /// The model was fitted for a different feature, pack, format or pool.
    Pins { field: &'static str },
}

impl<const TOKEN_SLOTS: usize> std::fmt::Display for LinearModelError<TOKEN_SLOTS> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TableLength { expected, found } => {
                write!(formatter, "expected {expected} weights, got {found}")
            }
            Self::Header => formatter.write_str("unrecognized weight file header"),
            Self::SlotCount => formatter.write_str("unparsable slot count in the header"),
            Self::Schema { slots } => write!(
                formatter,
                "weights are for {slots} slots, this build has {TOKEN_SLOTS}"
            ),
            Self::Entry { line } => write!(formatter, "unparsable weight on line {line}"),
            Self::SlotOutOfRange { slot } => {
                write!(formatter, "slot {slot} is outside the table")
            }
            Self::Pins { field } => write!(formatter, "incompatible model {field} pin"),
        }
    }
}

impl<const TOKEN_SLOTS: usize> std::error::Error for LinearModelError<TOKEN_SLOTS> {}

/// The fitted weights, one per token slot.
#[derive(Debug, Clone)]
pub struct LinearModel<const TOKEN_SLOTS: usize> {
    weights: Arc<Vec<i32>>,
}

impl<const TOKEN_SLOTS: usize> Default for LinearModel<TOKEN_SLOTS> {
    fn default() -> Self {
        Self::zeros()
    }
}

impl<const TOKEN_SLOTS: usize> LinearModel<TOKEN_SLOTS> {
    /// An untrained model. Every position scores zero, so a search using it
    /// is decided entirely by terminals.
    #[must_use]
    pub fn zeros() -> Self {
        Self {
            weights: Arc::new(vec![0; TOKEN_SLOTS]),
        }
    }

    /// Builds a model from dense weights.
    ///
    /// # Errors
    /// Reports a vector that is not exactly `TOKEN_SLOTS` long.
    pub fn from_weights(weights: Vec<i32>) -> Result<Self, LinearModelError<TOKEN_SLOTS>> {
        if weights.len() != TOKEN_SLOTS {
            return Err(LinearModelError::TableLength {
                expected: TOKEN_SLOTS,
                found: weights.len(),
            });
        }
        Ok(Self {
            weights: Arc::new(weights),
        })
    }

    /// The raw logit sum over `slots`, in units of `1 / WEIGHT_SCALE`.
    /// Repeated slots count repeatedly, so two identical tokens
    /// contribute twice.
    #[must_use]
    pub fn raw(&self, slots: &[u32]) -> i64 {
        slots
            .iter()
            .map(|slot| i64::from(self.weights[*slot as usize]))
            .sum()
    }

    #[must_use]
    pub fn weight(&self, slot: u32) -> i32 {
        self.weights[slot as usize]
    }

    /// The number of slots that carry a nonzero weight.
    #[must_use]
    pub fn occupied(&self) -> usize {
        self.weights.iter().filter(|weight| **weight != 0).count()
    }

    /// Serializes the nonzero weights as text, so a fitted model diffs and
    /// reviews like source rather than like an opaque artifact.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = format!("vizier-linear-v1 {TOKEN_SLOTS} {}\n", self.occupied());
        self.append_weights(&mut out);
        out
    }

    /// Writes a fitted model with the context that gives its slots meaning.
    #[must_use]
    pub fn to_pinned_text(&self, pins: impl Into<FeatureArtifactPins>) -> String {
        let pins = pins.into();
        let mut out = format!(
            "vizier-linear-v2 {TOKEN_SLOTS} {} {} {} {} {}\n",
            self.occupied(),
            pins.schema,
            hex_hash(pins.cardpack),
            hex_hash(pins.format),
            hex_hash(pins.pool),
        );
        self.append_weights(&mut out);
        out
    }

    fn append_weights(&self, out: &mut String) {
        use std::fmt::Write as _;
        for (slot, weight) in self.weights.iter().enumerate() {
            if *weight != 0 {
                let _ = writeln!(out, "{slot} {weight}");
            }
        }
    }

    /// Reads a model only when its feature and match-content pins agree.
    /// Legacy unpinned weight files are refused at this boundary.
    ///
    /// # Errors
    /// Reports a malformed header, incompatible pins or invalid weights.
    pub fn from_pinned_text(
        text: &str,
        expected: impl Into<FeatureArtifactPins>,
    ) -> Result<Self, LinearModelError<TOKEN_SLOTS>> {
        let expected = expected.into();
        let (header, body) = text.split_once('\n').ok_or(LinearModelError::Header)?;
        let mut fields = header.split_whitespace();
        if fields.next() != Some("vizier-linear-v2") {
            return Err(LinearModelError::Header);
        }
        let slots = fields.next().ok_or(LinearModelError::Header)?;
        let occupied: usize = fields
            .next()
            .ok_or(LinearModelError::Header)?
            .parse()
            .map_err(|_| LinearModelError::Header)?;
        let found = FeatureArtifactPins {
            schema: fields
                .next()
                .ok_or(LinearModelError::Header)?
                .parse()
                .map_err(|_| LinearModelError::Header)?,
            cardpack: parse_hash(fields.next().ok_or(LinearModelError::Header)?)
                .ok_or(LinearModelError::Header)?,
            format: parse_hash(fields.next().ok_or(LinearModelError::Header)?)
                .ok_or(LinearModelError::Header)?,
            pool: parse_hash(fields.next().ok_or(LinearModelError::Header)?)
                .ok_or(LinearModelError::Header)?,
        };
        if fields.next().is_some() {
            return Err(LinearModelError::Header);
        }
        for (field, different) in [
            ("feature schema", found.schema != expected.schema),
            ("cardpack", found.cardpack != expected.cardpack),
            ("format", found.format != expected.format),
            ("pool", found.pool != expected.pool),
        ] {
            if different {
                return Err(LinearModelError::Pins { field });
            }
        }
        let model = Self::from_text(&format!("vizier-linear-v1 {slots} {occupied}\n{body}"))?;
        if model.occupied() != occupied {
            return Err(LinearModelError::Header);
        }
        Ok(model)
    }

    /// Parses [`Self::to_text`].
    ///
    /// # Errors
    /// Reports a bad header, a slot outside the table or an unparsable line.
    pub fn from_text(text: &str) -> Result<Self, LinearModelError<TOKEN_SLOTS>> {
        let mut lines = text.lines().enumerate();
        let (_, header) = lines.next().ok_or(LinearModelError::Header)?;
        let mut fields = header.split_whitespace();
        if fields.next() != Some("vizier-linear-v1") {
            return Err(LinearModelError::Header);
        }
        let slots: usize = fields
            .next()
            .ok_or(LinearModelError::SlotCount)?
            .parse()
            .map_err(|_| LinearModelError::SlotCount)?;
        if slots != TOKEN_SLOTS {
            return Err(LinearModelError::Schema { slots });
        }
        let mut weights = vec![0_i32; TOKEN_SLOTS];
        for (number, line) in lines {
            if line.trim().is_empty() {
                continue;
            }
            let entry = LinearModelError::Entry { line: number + 1 };
            let mut parts = line.split_whitespace();
            let slot: usize = parts
                .next()
                .ok_or(entry.clone())?
                .parse()
                .map_err(|_| entry.clone())?;
            let weight: i32 = parts
                .next()
                .ok_or(entry.clone())?
                .parse()
                .map_err(|_| entry.clone())?;
            *weights
                .get_mut(slot)
                .ok_or(LinearModelError::SlotOutOfRange { slot })? = weight;
        }
        Self::from_weights(weights)
    }
}

fn hex_hash(hash: Hash256) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(64);
    for byte in hash.0 {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn parse_hash(text: &str) -> Option<Hash256> {
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut bytes = [0; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(Hash256(bytes))
}

/// A mutable weight table used while fitting. Training keeps `f32` weights
/// and quantizes once at the end, so the shipped model stays integral while
/// the fit itself is ordinary gradient descent.
#[derive(Debug, Clone)]
pub struct WeightBuffer<const TOKEN_SLOTS: usize> {
    values: Vec<f32>,
}

impl<const TOKEN_SLOTS: usize> Default for WeightBuffer<TOKEN_SLOTS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const TOKEN_SLOTS: usize> WeightBuffer<TOKEN_SLOTS> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            values: vec![0.0; TOKEN_SLOTS],
        }
    }

    /// The model's logit for one sample.
    #[must_use]
    pub fn logit(&self, slots: &[u32]) -> f32 {
        slots
            .iter()
            .map(|slot| self.values[*slot as usize])
            .sum::<f32>()
    }

    /// Applies one gradient step of `delta` to every active slot, with a
    /// multiplicative decay standing in for the L2 penalty.
    pub fn update(&mut self, slots: &[u32], delta: f32, decay: f32) {
        self.update_with(slots, delta, |_| decay);
    }

    /// As [`Self::update`], with the decay chosen per slot.
    ///
    /// One penalty does not fit every slot. A characteristic generalizes
    /// across decks and a card identity does not, and a slot a corpus
    /// touched five times is memory where one it touched five thousand
    /// times is evidence. The caller supplies the schedule; this only
    /// applies it.
    pub fn update_with(&mut self, slots: &[u32], delta: f32, decay: impl Fn(u32) -> f32) {
        for slot in slots {
            let value = &mut self.values[*slot as usize];
            *value = value.mul_add(decay(*slot), delta);
        }
    }

    #[must_use]
    pub fn value(&self, slot: u32) -> f32 {
        self.values[slot as usize]
    }

    /// Quantizes to the integer model that plays.
    ///
    /// # Errors
    /// Propagates a table-length mismatch, which cannot arise here.
    pub fn quantize(&self) -> Result<LinearModel<TOKEN_SLOTS>, LinearModelError<TOKEN_SLOTS>> {
        let limit = f64::from(i32::MAX);
        let weights = self
            .values
            .iter()
            .map(|value| {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "the product is clamped into i32 before truncation"
                )]
                let scaled = (f64::from(*value) * WEIGHT_SCALE_F64).clamp(-limit, limit) as i32;
                scaled
            })
            .collect();
        LinearModel::from_weights(weights)
    }
}

#[cfg(test)]
#[path = "linear_tests.rs"]
mod tests;
