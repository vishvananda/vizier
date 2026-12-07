//! The hand-tuned evaluator's constants, named and separated from its
//! arithmetic so they can be fitted rather than chosen.
//!
//! [`MaterialEvaluator`](super::MaterialEvaluator) used to state a theory in
//! literals: a life point is 40, a creature is 60 plus 45 power plus 30
//! toughness. The theory is unchanged here; what changes is that each number
//! is now one entry of a vector, and a leaf value is the dot product of that
//! vector with the counts [`MaterialFeatures`](super::MaterialFeatures) reads
//! off a position. [`MaterialWeights::DEFAULT`] holds exactly the numbers the
//! evaluator asserted, so the refactor is behavior preserving, and a fit
//! replaces them without touching any of the code that reads a board.
//!
//! Weights are fixed point in units of `1 / MATERIAL_SCALE`, so a fit can
//! land between two integers without the evaluation ever leaving integer
//! arithmetic. The default weights are all exact multiples of the scale, so
//! the division truncates nothing and the evaluator returns the same value it
//! returned before. That matters beyond tidiness: native and WASM searches
//! are required to produce identical bytes, which floating-point evaluation
//! across two targets would not.

/// Fixed-point denominator for a weight: `4096` is one point of value.
pub const MATERIAL_SCALE: i64 = 4_096;

/// One thing the hand-written theory prices. Adding a variant is a change to
/// the theory and invalidates a fitted weight file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MaterialTerm {
    /// A point of life.
    Life,
    /// The square of how far below ten a player's life has fallen. The last
    /// ten points cost more the fewer remain.
    LifeShortfall,
    /// A card in hand, counting a declared mulligan at its eventual size.
    HandCard,
    /// Mana floating at a leaf: a source spent for nothing.
    FloatingMana,
    /// A land, up to the sixth.
    LandsToSix,
    /// A land past the sixth.
    LandsBeyondSix,
    /// A land left untapped, which is an option kept.
    UntappedLand,
    /// A creature the rules reported, priced by its characteristics.
    CreatureBase,
    /// A point of that creature's power.
    CreaturePower,
    /// A point of its toughness.
    CreatureToughness,
    /// The share of the opposing creatures that cannot block it, times its
    /// power. The share is a ratio the rules answer per creature and the
    /// evaluator has always rounded it to a whole number of points, so the
    /// rounding stays inside the feature and this weight scales the term
    /// rather than naming the points. Its default is therefore one.
    CreatureEvasion,
    /// A creature with first strike.
    FirstStrikeBase,
    /// A point of a first striker's power.
    FirstStrikePower,
    /// A point of trample past the first.
    Trample,
    /// An indestructible creature.
    Indestructible,
    /// A creature with banding.
    Banding,
    /// A creature with defender.
    DefenderBase,
    /// A point of a defender's power.
    DefenderPower,
    /// A creature that is tapped but will untap.
    CreatureTapped,
    /// A creature stranded tapped: a body for a sacrifice or a rescue, and
    /// nothing its size would otherwise be worth.
    CreatureStranded,
    /// Any other permanent the rules reported.
    OtherPermanentBase,
    /// A point of that permanent's mana value.
    OtherPermanentMana,
    /// A creature spell on the stack, discounted for not having resolved.
    StackCreature,
    /// Any other spell on the stack.
    StackOther,
    /// A creature on a bare view, with no rules report to price it by.
    ViewCreatureBase,
    /// A point of that creature's visible power.
    ViewCreaturePower,
    /// A point of its visible toughness.
    ViewCreatureToughness,
    /// Any other permanent on a bare view.
    ViewOther,
}

impl MaterialTerm {
    /// How many terms the theory has.
    pub const COUNT: usize = 28;

    /// Every term with the name a weight file uses and the number the
    /// hand-written theory asserted for it. One table rather than three
    /// matches, so a term cannot acquire a label without a number.
    const TABLE: [(Self, &'static str, i64); Self::COUNT] = [
        (Self::Life, "life", 40),
        (Self::LifeShortfall, "life-shortfall", -12),
        (Self::HandCard, "hand-card", 80),
        (Self::FloatingMana, "floating-mana", -2),
        (Self::LandsToSix, "lands-to-six", 90),
        (Self::LandsBeyondSix, "lands-beyond-six", 15),
        (Self::UntappedLand, "untapped-land", 2),
        (Self::CreatureBase, "creature-base", 60),
        (Self::CreaturePower, "creature-power", 45),
        (Self::CreatureToughness, "creature-toughness", 30),
        (Self::CreatureEvasion, "creature-evasion", 1),
        (Self::FirstStrikeBase, "first-strike-base", 30),
        (Self::FirstStrikePower, "first-strike-power", 15),
        (Self::Trample, "trample", 15),
        (Self::Indestructible, "indestructible", 210),
        (Self::Banding, "banding", 30),
        (Self::DefenderBase, "defender-base", -120),
        (Self::DefenderPower, "defender-power", -27),
        (Self::CreatureTapped, "creature-tapped", -10),
        (Self::CreatureStranded, "creature-stranded", 60),
        (Self::OtherPermanentBase, "other-permanent-base", 40),
        (Self::OtherPermanentMana, "other-permanent-mana", 30),
        (Self::StackCreature, "stack-creature", 160),
        (Self::StackOther, "stack-other", 80),
        (Self::ViewCreatureBase, "view-creature-base", 100),
        (Self::ViewCreaturePower, "view-creature-power", 45),
        (Self::ViewCreatureToughness, "view-creature-toughness", 30),
        (Self::ViewOther, "view-other", 150),
    ];

    /// Every term, in declaration order. A fit and a report walk this.
    pub const ALL: [Self; Self::COUNT] = {
        let mut out = [Self::Life; Self::COUNT];
        let mut index = 0;
        while index < Self::COUNT {
            out[index] = Self::TABLE[index].0;
            index += 1;
        }
        out
    };

    /// The term's place in a weight or feature vector.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Life => 0,
            Self::LifeShortfall => 1,
            Self::HandCard => 2,
            Self::FloatingMana => 3,
            Self::LandsToSix => 4,
            Self::LandsBeyondSix => 5,
            Self::UntappedLand => 6,
            Self::CreatureBase => 7,
            Self::CreaturePower => 8,
            Self::CreatureToughness => 9,
            Self::CreatureEvasion => 10,
            Self::FirstStrikeBase => 11,
            Self::FirstStrikePower => 12,
            Self::Trample => 13,
            Self::Indestructible => 14,
            Self::Banding => 15,
            Self::DefenderBase => 16,
            Self::DefenderPower => 17,
            Self::CreatureTapped => 18,
            Self::CreatureStranded => 19,
            Self::OtherPermanentBase => 20,
            Self::OtherPermanentMana => 21,
            Self::StackCreature => 22,
            Self::StackOther => 23,
            Self::ViewCreatureBase => 24,
            Self::ViewCreaturePower => 25,
            Self::ViewCreatureToughness => 26,
            Self::ViewOther => 27,
        }
    }

    /// The name a weight file and a report use.
    #[must_use]
    pub const fn label(self) -> &'static str {
        Self::TABLE[self.index()].1
    }

    /// The number the hand-written theory asserted, in whole points.
    #[must_use]
    pub const fn asserted(self) -> i64 {
        Self::TABLE[self.index()].2
    }

    /// Resolves a term from its [`Self::label`].
    #[must_use]
    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|term| term.label() == label)
    }
}

/// What can be wrong with a material weight file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaterialWeightsError {
    /// The first line is missing or is not this format's header.
    Header,
    /// A body line is missing a field or cannot be parsed.
    Entry { line: usize },
    /// A body line names a term this build does not have.
    UnknownTerm { line: usize, label: String },
}

impl std::fmt::Display for MaterialWeightsError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Header => formatter.write_str("unrecognized material weight file header"),
            Self::Entry { line } => write!(formatter, "unparsable weight on line {line}"),
            Self::UnknownTerm { line, label } => {
                write!(formatter, "unknown term {label} on line {line}")
            }
        }
    }
}

impl std::error::Error for MaterialWeightsError {}

/// One weight per [`MaterialTerm`], in units of `1 / MATERIAL_SCALE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialWeights([i64; MaterialTerm::COUNT]);

impl Default for MaterialWeights {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl MaterialWeights {
    /// The numbers the hand-written evaluator asserted. At these weights the
    /// evaluation is exactly what it was before the constants were named:
    /// each is a whole multiple of the scale, so nothing truncates.
    pub const DEFAULT: Self = {
        let mut values = [0_i64; MaterialTerm::COUNT];
        let mut index = 0;
        while index < MaterialTerm::COUNT {
            values[index] = MaterialTerm::ALL[index].asserted() * MATERIAL_SCALE;
            index += 1;
        }
        Self(values)
    };

    /// A weight vector from fixed-point values.
    #[must_use]
    pub const fn from_fixed(values: [i64; MaterialTerm::COUNT]) -> Self {
        Self(values)
    }

    #[must_use]
    pub const fn fixed(&self, term: MaterialTerm) -> i64 {
        self.0[term.index()]
    }

    #[must_use]
    pub const fn values(&self) -> &[i64; MaterialTerm::COUNT] {
        &self.0
    }

    pub const fn set_fixed(&mut self, term: MaterialTerm, value: i64) {
        self.0[term.index()] = value;
    }

    /// The weight in whole points, for a report.
    #[must_use]
    pub fn points(&self, term: MaterialTerm) -> f64 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a weight is far below the f64 integer limit and this is a report"
        )]
        let value = self.fixed(term) as f64;
        #[expect(
            clippy::cast_precision_loss,
            reason = "the scale is a small power of two"
        )]
        let scale = MATERIAL_SCALE as f64;
        value / scale
    }

    /// One term's contribution to a value. Each term rounds on its own, and
    /// at [`Self::DEFAULT`] no term rounds at all.
    #[must_use]
    pub const fn contribution(&self, term: MaterialTerm, feature: i64) -> i64 {
        self.fixed(term).saturating_mul(feature) / MATERIAL_SCALE
    }

    /// Serializes as text, so a fitted theory diffs and reviews like source.
    #[must_use]
    pub fn to_text(&self) -> String {
        use std::fmt::Write as _;
        let mut out = format!("vizier-material-v1 {}\n", MaterialTerm::COUNT);
        for term in MaterialTerm::ALL {
            let _ = writeln!(out, "{} {}", term.label(), self.fixed(term));
        }
        out
    }

    /// Parses [`Self::to_text`]. A term the file omits keeps its default, so
    /// a hand-written file may name only the weights it changes.
    ///
    /// # Errors
    /// Reports a bad header, an unknown term or an unparsable line.
    pub fn from_text(text: &str) -> Result<Self, MaterialWeightsError> {
        let mut lines = text.lines().enumerate();
        let (_, header) = lines.next().ok_or(MaterialWeightsError::Header)?;
        if header.split_whitespace().next() != Some("vizier-material-v1") {
            return Err(MaterialWeightsError::Header);
        }
        let mut weights = Self::DEFAULT;
        for (offset, body) in lines {
            if body.trim().is_empty() {
                continue;
            }
            let line = offset + 1;
            let mut fields = body.split_whitespace();
            let label = fields.next().ok_or(MaterialWeightsError::Entry { line })?;
            let term = MaterialTerm::from_label(label).ok_or_else(|| {
                MaterialWeightsError::UnknownTerm {
                    line,
                    label: label.to_owned(),
                }
            })?;
            let value: i64 = fields
                .next()
                .ok_or(MaterialWeightsError::Entry { line })?
                .parse()
                .map_err(|_| MaterialWeightsError::Entry { line })?;
            weights.set_fixed(term, value);
        }
        Ok(weights)
    }
}

#[cfg(test)]
#[path = "material_weights_tests.rs"]
mod material_weights_tests;
