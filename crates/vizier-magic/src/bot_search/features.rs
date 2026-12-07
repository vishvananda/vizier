//! A sparse token encoding of a search observation.
//!
//! The encoder states a schema, not a theory. It says which facts about a
//! position get a parameter and which facts are crossed with which; it never
//! says what any of them is worth. Every number a value model uses is fitted.
//! Contrast [`super::MaterialEvaluator`], which asserts that a creature is
//! worth 60 plus 45 power plus 30 toughness.
//!
//! Tokens are perspective relative: side 0 is the viewer, side 1 is everyone
//! else. Two positions that differ only by which seat is which produce the
//! same tokens, so a model trained from one seat plays the other.
//!
//! A token is a structured [`TokenKey`] folded into a slot index. Keys are
//! kept alongside the index only by [`DescribedTokens`], which the training
//! and inspection tools use to read weights back as text.

use std::collections::BTreeMap;

use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;

use super::DeckDisclosure;
use crate::state::{PhaseKind, StepKind};
use crate::{
    CardPack, EvaluationKeyword, EvaluationPermanent, EvaluationPermanentKind, MagicView,
    PlayerView, PlayerViewError, SimulationEvaluationObservation, VisiblePermanentDefinition,
    VisibleStackObjectKind,
};

/// Bits in a token slot index. The pinned playtest pack defines a few hundred
/// cards, so a million slots leaves the crosses far from saturated.
pub const TOKEN_BITS: u32 = 20;
/// Slots a model reserves, one weight each.
pub const TOKEN_SLOTS: usize = 1 << TOKEN_BITS;

const SLOT_MASK: u64 = (TOKEN_SLOTS as u64) - 1;

/// Which fact a token is about. The variants are the schema: adding one is a
/// schema change and invalidates fitted weights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    /// One always-on token, so the model has an intercept.
    Bias,
    /// Phase, step and whether the turn is the viewer's.
    Phase,
    /// A player's life, bucketed.
    Life,
    /// The life difference, crossed with whose turn it is.
    LifeDiff,
    /// Cards in a player's hand, bucketed.
    HandSize,
    /// Cards in a player's library, bucketed.
    LibrarySize,
    /// One card the viewer holds, by definition.
    HandCard,
    /// One held card's mana value, crossed with whether it looks affordable.
    HandCost,
    /// One permanent, by identity, side, tapped state and whether it is a
    /// card, a token or face down.
    Permanent,
    /// One permanent's current size, side and tapped state.
    PermanentSize,
    /// One permanent's size anchored on the phase, as `HalfKP` anchors on the
    /// king square.
    PermanentAnchor,
    /// One keyword the rules report on a creature, crossed with its power.
    Keyword,
    /// A creature's power crossed with how many opposing creatures cannot
    /// block it.
    Evasion,
    /// A player's untapped and tapped land counts.
    Lands,
    /// Mana floating in a player's pool.
    Pool,
    /// One card in a player's graveyard, by definition.
    Graveyard,
    /// One object on the stack, by definition and controller side.
    Stack,
    /// One attacking creature's power and whether it is blocked.
    Attack,
    /// How many creatures each side controls.
    CreatureCount,
    /// Total power on each side crossed with the life difference.
    Race,
    /// The opponent's deck shape crossed with the race: how much a board
    /// lead is worth against a deck that can answer it.
    CompositionRace,
    /// The opponent's deck shape crossed with an attack: how much damage
    /// declared is worth against a deck that might punish declaring it.
    CompositionAttack,
    /// The opponent's deck shape crossed with cards held: how much holding a
    /// card back is worth against a deck that will or will not make it
    /// matter.
    CompositionHand,
}

impl Family {
    /// Every family, in declaration order. Ablation walks this.
    pub const ALL: [Self; 23] = [
        Self::Bias,
        Self::Phase,
        Self::Life,
        Self::LifeDiff,
        Self::HandSize,
        Self::LibrarySize,
        Self::HandCard,
        Self::HandCost,
        Self::Permanent,
        Self::PermanentSize,
        Self::PermanentAnchor,
        Self::Keyword,
        Self::Evasion,
        Self::Lands,
        Self::Pool,
        Self::Graveyard,
        Self::Stack,
        Self::Attack,
        Self::CreatureCount,
        Self::Race,
        Self::CompositionRace,
        Self::CompositionAttack,
        Self::CompositionHand,
    ];

    /// A stable index used in the token fold and in weight files.
    #[must_use]
    pub const fn index(self) -> u32 {
        match self {
            Self::Bias => 0,
            Self::Phase => 1,
            Self::Life => 2,
            Self::LifeDiff => 3,
            Self::HandSize => 4,
            Self::LibrarySize => 5,
            Self::HandCard => 6,
            Self::HandCost => 7,
            Self::Permanent => 8,
            Self::PermanentSize => 9,
            Self::PermanentAnchor => 10,
            Self::Keyword => 11,
            Self::Evasion => 12,
            Self::Lands => 13,
            Self::Pool => 14,
            Self::Graveyard => 15,
            Self::Stack => 16,
            Self::Attack => 17,
            Self::CreatureCount => 18,
            Self::Race => 19,
            Self::CompositionRace => 20,
            Self::CompositionAttack => 21,
            Self::CompositionHand => 22,
        }
    }

    /// The name used in reports and on the ablation command line.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Bias => "bias",
            Self::Phase => "phase",
            Self::Life => "life",
            Self::LifeDiff => "life-diff",
            Self::HandSize => "hand-size",
            Self::LibrarySize => "library-size",
            Self::HandCard => "hand-card",
            Self::HandCost => "hand-cost",
            Self::Permanent => "permanent",
            Self::PermanentSize => "permanent-size",
            Self::PermanentAnchor => "permanent-anchor",
            Self::Keyword => "keyword",
            Self::Evasion => "evasion",
            Self::Lands => "lands",
            Self::Pool => "pool",
            Self::Graveyard => "graveyard",
            Self::Stack => "stack",
            Self::Attack => "attack",
            Self::CreatureCount => "creature-count",
            Self::Race => "race",
            Self::CompositionRace => "composition-race",
            Self::CompositionAttack => "composition-attack",
            Self::CompositionHand => "composition-hand",
        }
    }

    /// How many values each of the four parts can take for this family.
    ///
    /// The key space is reconstructed from this rather than stored, so a
    /// weight file stays small. Enumerating more than a family can produce
    /// claims slots that belong to other families: an ablation that removes
    /// a family would then remove other families' weights with it, and an
    /// inspector would read a weight back as a fact that never occurs.
    /// `definitions` is the pack's card count, which bounds the identity
    /// parts.
    #[must_use]
    pub const fn part_bounds(self, definitions: u32) -> [u32; 4] {
        let sides = 2;
        let life = 13;
        let diff = 13;
        let count = 9;
        let size = 10;
        let composition = super::composition::COMPOSITION_BUCKETS;
        match self {
            Self::Bias => [1, 1, 1, 1],
            Self::Phase => [5, 12, 2, 1],
            Self::Life => [sides, life, 1, 1],
            Self::LifeDiff => [diff, 2, 1, 1],
            Self::HandSize | Self::LibrarySize | Self::Pool | Self::CreatureCount => {
                [sides, count, 1, 1]
            }
            Self::HandCard => [definitions, 1, 1, 1],
            Self::HandCost => [count, 2, 1, 1],
            Self::Permanent => [sides, definitions, 2, 3],
            Self::PermanentSize => [sides, size, size, 2],
            Self::PermanentAnchor => [sides, size, size, 14],
            Self::Keyword => [sides, 5, size, 1],
            Self::Evasion => [sides, size, count, count],
            Self::Lands => [sides, count, count, 1],
            Self::Graveyard | Self::Stack => [sides, definitions, 1, 1],
            Self::Attack => [sides, size, count, 1],
            Self::Race => [count, count, diff, 1],
            // Composition only ever appears crossed with something that
            // differs between the candidates at a decision. On its own it is
            // the same token for every sibling and can order nothing, which
            // is the failure three fits have already paid for.
            Self::CompositionRace => [composition, count, diff, 1],
            Self::CompositionAttack => [composition, size, 2, 1],
            Self::CompositionHand => [composition, count, 2, 1],
        }
    }

    /// Every key this family can produce.
    pub fn keys(self, definitions: u32) -> impl Iterator<Item = TokenKey> {
        let [first, second, third, fourth] = self.part_bounds(definitions);
        (0..first).flat_map(move |a| {
            (0..second).flat_map(move |b| {
                (0..third)
                    .flat_map(move |c| (0..fourth).map(move |d| TokenKey::new(self, [a, b, c, d])))
            })
        })
    }

    /// Resolves a family from its [`Self::label`].
    #[must_use]
    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|family| family.label() == label)
    }
}

/// A token before it is folded into a slot: its family and up to four small
/// integer parts whose meaning the family fixes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TokenKey {
    pub family: Family,
    pub parts: [u32; 4],
}

impl TokenKey {
    #[must_use]
    pub const fn new(family: Family, parts: [u32; 4]) -> Self {
        Self { family, parts }
    }

    /// The slot this key occupies. Distinct keys may collide; the fold is
    /// wide enough that collisions are rare and a collision costs accuracy,
    /// never correctness.
    #[must_use]
    pub const fn slot(self) -> u32 {
        let mut state = mix(self.family.index() as u64 + 0x9e37_79b9_7f4a_7c15);
        state = mix(state ^ self.parts[0] as u64);
        state = mix(state ^ ((self.parts[1] as u64) << 21));
        state = mix(state ^ ((self.parts[2] as u64) << 42));
        state = mix(state ^ self.parts[3] as u64);
        (state & SLOT_MASK) as u32
    }
}

/// A 64-bit mixer. Deterministic on every target, which the native and WASM
/// byte-parity gate requires.
const fn mix(value: u64) -> u64 {
    let mut state = value;
    state ^= state >> 33;
    state = state.wrapping_mul(0xff51_afd7_ed55_8ccd);
    state ^= state >> 33;
    state = state.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    state ^= state >> 33;
    state
}

/// Somewhere a token goes. The encoder is written once and runs both for the
/// hot path, which keeps slots alone, and for the tools, which keep keys.
pub trait TokenSink {
    fn push(&mut self, key: TokenKey);
}

/// The hot-path sink: slot indices, multiplicity kept, so two identical
/// untapped Forests contribute their weight twice.
#[derive(Debug, Default, Clone)]
pub struct Slots(pub Vec<u32>);

impl TokenSink for Slots {
    fn push(&mut self, key: TokenKey) {
        self.0.push(key.slot());
    }
}

/// The tooling sink: keys as well as slots, so a weight can be read back as
/// the fact it prices.
#[derive(Debug, Default, Clone)]
pub struct DescribedTokens(pub Vec<TokenKey>);

impl TokenSink for DescribedTokens {
    fn push(&mut self, key: TokenKey) {
        self.0.push(key);
    }
}

/// Life, bucketed finely where it decides games and coarsely where it does
/// not. The buckets are a schema choice; the value of each is fitted.
#[must_use]
pub const fn life_bucket(life: i64) -> u32 {
    match life {
        i64::MIN..=0 => 0,
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        5 => 5,
        6..=7 => 6,
        8..=10 => 7,
        11..=14 => 8,
        15..=19 => 9,
        20 => 10,
        21..=25 => 11,
        _ => 12,
    }
}

/// A signed difference, bucketed symmetrically around zero.
#[must_use]
pub const fn diff_bucket(difference: i64) -> u32 {
    match difference {
        i64::MIN..=-20 => 0,
        -19..=-13 => 1,
        -12..=-8 => 2,
        -7..=-5 => 3,
        -4..=-3 => 4,
        -2..=-1 => 5,
        0 => 6,
        1..=2 => 7,
        3..=4 => 8,
        5..=7 => 9,
        8..=12 => 10,
        13..=19 => 11,
        _ => 12,
    }
}

/// A count of objects, bucketed.
#[must_use]
pub const fn count_bucket(count: u32) -> u32 {
    match count {
        0..=5 => count,
        6..=7 => 6,
        8..=11 => 7,
        _ => 8,
    }
}

/// A creature's power or toughness, bucketed.
#[must_use]
pub const fn size_bucket(size: i64) -> u32 {
    match size {
        i64::MIN..=0 => 0,
        1..=6 => {
            // The match arm bounds keep this inside u32.
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the arm bounds size to 1..=6"
            )]
            let value = size as u32;
            value
        }
        7..=8 => 7,
        9..=12 => 8,
        _ => 9,
    }
}

/// The part of the turn a board fact is anchored on.
#[must_use]
const fn step_class(phase: PhaseKind, step: Option<StepKind>) -> u32 {
    match phase {
        PhaseKind::Beginning => 0,
        PhaseKind::PrecombatMain => 1,
        PhaseKind::Combat => match step {
            Some(StepKind::DeclareAttackers) => 2,
            Some(StepKind::DeclareBlockers) => 3,
            _ => 4,
        },
        PhaseKind::PostcombatMain => 5,
        PhaseKind::Ending => 6,
    }
}

const fn phase_index(phase: PhaseKind) -> u32 {
    match phase {
        PhaseKind::Beginning => 0,
        PhaseKind::PrecombatMain => 1,
        PhaseKind::Combat => 2,
        PhaseKind::PostcombatMain => 3,
        PhaseKind::Ending => 4,
    }
}

const fn step_index(step: Option<StepKind>) -> u32 {
    match step {
        None => 0,
        Some(StepKind::Untap) => 1,
        Some(StepKind::Upkeep) => 2,
        Some(StepKind::Draw) => 3,
        Some(StepKind::BeginningOfCombat) => 4,
        Some(StepKind::DeclareAttackers) => 5,
        Some(StepKind::DeclareBlockers) => 6,
        Some(StepKind::FirstStrikeCombatDamage) => 7,
        Some(StepKind::CombatDamage) => 8,
        Some(StepKind::EndOfCombat) => 9,
        Some(StepKind::End) => 10,
        Some(StepKind::Cleanup) => 11,
    }
}

const fn keyword_index(keyword: EvaluationKeyword) -> u32 {
    match keyword {
        EvaluationKeyword::FirstStrike => 0,
        EvaluationKeyword::Trample => 1,
        EvaluationKeyword::Indestructible => 2,
        EvaluationKeyword::Defender => 3,
        EvaluationKeyword::Banding => 4,
    }
}

/// A definition's index as a token part.
const fn definition_part(id: CardDefId) -> u32 {
    id.index()
}

/// Encodes one observation as tokens from `perspective`'s point of view.
///
/// `families` selects which families are emitted, which is how the ablation
/// removes one at a time. [`Selection::all`] emits every family.
pub struct Encoder<'a> {
    pack: &'a CardPack,
    families: Selection,
    /// The opponent's disclosed list, when there is one.
    ///
    /// Without one the shape is read from the cards of theirs the position
    /// has already shown, falling back to the legal pool's own shape. An
    /// unknown deck is never unknown: legality bounds it and every card seen
    /// sharpens it, and folding all of that into one "undisclosed" token is
    /// what the first version of this did.
    declared: Option<super::CompositionSummary>,
    /// What legality alone implies, computed once by whoever built this.
    ///
    /// Walking the pack to derive it is far too slow for a leaf, so it is
    /// carried in rather than recomputed; an encoder nobody supplied one to
    /// falls back on the first shape, which is a poorer prior and never a
    /// wrong one.
    pool: super::CompositionSummary,
}

/// Which token families an encoder emits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection(u32);

impl Selection {
    /// Every family.
    #[must_use]
    pub const fn all() -> Self {
        Self(u32::MAX)
    }

    /// Every family but one.
    #[must_use]
    pub const fn without(self, family: Family) -> Self {
        Self(self.0 & !(1 << family.index()))
    }

    #[must_use]
    pub const fn has(self, family: Family) -> bool {
        self.0 & (1 << family.index()) != 0
    }
}

impl Default for Selection {
    fn default() -> Self {
        Self::all()
    }
}

/// Facts about one seat gathered in a single pass, so the encoder walks the
/// battlefield once rather than once per family.
#[derive(Default)]
struct SideTotals {
    creatures: u32,
    power: i64,
    untapped_lands: u32,
    tapped_lands: u32,
}

impl<'a> Encoder<'a> {
    #[must_use]
    pub const fn new(pack: &'a CardPack) -> Self {
        Self {
            pack,
            families: Selection::all(),
            declared: None,
            pool: super::CompositionSummary::blind(),
        }
    }

    /// Root encoder with the pack-wide composition prior used by current
    /// self-play. A format-pinned recipient kernel must use
    /// [`Self::for_player_view_with_pool`] for an undisclosed opponent.
    ///
    /// # Errors
    /// Rejects a view without exactly one opposing seat or a mismatched deck
    /// disclosure. A format-pinned private list needs the pinned pool instead.
    pub fn for_player_view(pack: &'a CardPack, view: &PlayerView) -> Result<Self, PlayerViewError> {
        if view.deck_context().is_some_and(|context| {
            context.format_policy_hash().is_some() && !context.fully_disclosed()
        }) {
            return Err(PlayerViewError::DeckContext);
        }
        Self::for_player_view_with_pool(pack, view, super::CompositionSummary::of_pool(pack))
    }

    /// Root encoder with the match's pinned legal-pool shape. A disclosed
    /// opponent list overrides this coarse fallback. Rollout encoders reuse
    /// the prepared summary without scanning the pool at each node.
    ///
    /// # Errors
    /// Rejects a view without exactly one opposing seat or a mismatched deck
    /// disclosure.
    pub fn for_player_view_with_pool(
        pack: &'a CardPack,
        view: &PlayerView,
        pool: super::CompositionSummary,
    ) -> Result<Self, PlayerViewError> {
        let viewer = view.view().viewer;
        let mut opponents = view
            .view()
            .players
            .iter()
            .filter(|player| player.id != viewer);
        let opponent = opponents.next().ok_or(PlayerViewError::Scope)?.id;
        if opponents.next().is_some() {
            return Err(PlayerViewError::Scope);
        }
        let mut encoder = Self::new(pack).with_pool(pool);
        if let Some(context) = view.deck_context() {
            match context
                .disclosure(opponent)
                .ok_or(PlayerViewError::DeckContext)?
            {
                DeckDisclosure::Exact(cards) => {
                    encoder = encoder.against(super::CompositionSummary::of_deck(pack, cards));
                }
                DeckDisclosure::Undisclosed { .. } => {}
            }
        }
        Ok(encoder)
    }

    #[must_use]
    pub const fn with_families(pack: &'a CardPack, families: Selection) -> Self {
        Self {
            pack,
            families,
            declared: None,
            pool: super::CompositionSummary::blind(),
        }
    }

    /// The same encoder told what the opponent is playing.
    #[must_use]
    pub const fn against(mut self, declared: super::CompositionSummary) -> Self {
        self.declared = Some(declared);
        self
    }

    /// The prior an undisclosed opponent starts from: the legal pool's own
    /// shape, which is what legality by itself implies.
    #[must_use]
    pub const fn with_pool(mut self, pool: super::CompositionSummary) -> Self {
        self.pool = pool;
        self
    }

    /// What is known about the opponent's deck at this position.
    ///
    /// A disclosed list is used as it stands. Otherwise the shape is read
    /// from the cards of theirs the position has already shown: permanents
    /// they own, their graveyard, and their spells on the stack. It falls back
    /// on the pool when nothing has shown yet. Control changes and stack
    /// abilities do not change a deck's observed physical cards.
    fn composition(&self, view: &MagicView, perspective: PlayerId) -> super::CompositionSummary {
        if let Some(declared) = self.declared {
            return declared;
        }
        let mut counts = super::ShapeCounts::default();
        for permanent in &view.battlefield {
            if permanent.owner == perspective {
                continue;
            }
            if let VisiblePermanentDefinition::Card(definition) = permanent.definition {
                counts.add(self.pack, definition);
            }
        }
        for zone in &view.zones {
            for card in &zone.cards {
                if card.owner != perspective {
                    counts.add(self.pack, card.definition);
                }
            }
        }
        for object in &view.stack {
            if object.owner != perspective
                && object.object_kind == Some(VisibleStackObjectKind::Spell)
                && let Some(definition) = object.definition
            {
                counts.add(self.pack, definition);
            }
        }
        super::CompositionSummary::of_counts(&counts, self.pool)
    }

    /// Slots for one observation, ready for a linear accumulator.
    #[must_use]
    pub fn slots(
        &self,
        observation: &SimulationEvaluationObservation,
        perspective: PlayerId,
    ) -> Vec<u32> {
        let mut sink = Slots::default();
        self.encode(observation, perspective, &mut sink);
        sink.0
    }

    /// Canonically ordered root features from the same recipient view the
    /// client renders. Rollout leaves use [`Self::slots`] over the reduced
    /// rules projection without paying for root-only ordering.
    ///
    /// # Errors
    /// Rejects another recipient, cardpack, or an incomplete evaluation report.
    pub fn slots_from_player_view(
        &self,
        view: &PlayerView,
        perspective: PlayerId,
    ) -> Result<Vec<u32>, PlayerViewError> {
        if view.view().viewer != perspective
            || view.recipient().knowledge().cursor().record().scope.content
                != self.pack.canonical_hash()
        {
            return Err(PlayerViewError::Scope);
        }
        let mut slots = self.slots(&view.evaluation_observation()?, perspective);
        slots.sort_unstable();
        Ok(slots)
    }

    /// Keys for one observation, for the trainer's reverse map and the
    /// weight inspector.
    #[must_use]
    pub fn keys(
        &self,
        observation: &SimulationEvaluationObservation,
        perspective: PlayerId,
    ) -> Vec<TokenKey> {
        let mut sink = DescribedTokens::default();
        self.encode(observation, perspective, &mut sink);
        sink.0
    }

    /// Described root features in the same slot order as
    /// [`Self::slots_from_player_view`], with deterministic collision order.
    ///
    /// # Errors
    /// As [`Self::slots_from_player_view`].
    pub fn keys_from_player_view(
        &self,
        view: &PlayerView,
        perspective: PlayerId,
    ) -> Result<Vec<TokenKey>, PlayerViewError> {
        if view.view().viewer != perspective
            || view.recipient().knowledge().cursor().record().scope.content
                != self.pack.canonical_hash()
        {
            return Err(PlayerViewError::Scope);
        }
        let mut keys = self.keys(&view.evaluation_observation()?, perspective);
        keys.sort_unstable_by_key(|key| (key.slot(), *key));
        Ok(keys)
    }

    /// Emits every selected family into `sink`.
    pub fn encode<S: TokenSink>(
        &self,
        observation: &SimulationEvaluationObservation,
        perspective: PlayerId,
        sink: &mut S,
    ) {
        let view = &observation.view;
        let my_turn = u32::from(view.turn.active_player == Some(perspective));
        self.emit(sink, Family::Bias, [0, 0, 0, 0]);
        self.emit(
            sink,
            Family::Phase,
            [
                phase_index(view.turn.phase),
                step_index(view.turn.step),
                my_turn,
                0,
            ],
        );
        self.players(view, perspective, my_turn, sink);
        let totals = self.battlefield(observation, perspective, my_turn, sink);
        self.rules_permanents(observation, perspective, sink);
        self.zones(view, perspective, sink);
        self.combat(view, perspective, sink);
        self.aggregates(view, perspective, my_turn, &totals, sink);
    }

    fn emit<S: TokenSink>(&self, sink: &mut S, family: Family, parts: [u32; 4]) {
        if self.families.has(family) {
            sink.push(TokenKey::new(family, parts));
        }
    }

    /// Side 0 is the perspective, side 1 is anyone else.
    const fn side(perspective: PlayerId, player: PlayerId) -> u32 {
        if perspective.0 == player.0 { 0 } else { 1 }
    }

    fn players<S: TokenSink>(
        &self,
        view: &MagicView,
        perspective: PlayerId,
        my_turn: u32,
        sink: &mut S,
    ) {
        let mut own_life = 0_i64;
        let mut other_life = 0_i64;
        for player in &view.players {
            let side = Self::side(perspective, player.id);
            if side == 0 {
                own_life = player.life;
            } else {
                other_life += player.life;
            }
            self.emit(sink, Family::Life, [side, life_bucket(player.life), 0, 0]);
            self.emit(
                sink,
                Family::HandSize,
                [side, count_bucket(player.hand_size), 0, 0],
            );
            self.emit(
                sink,
                Family::LibrarySize,
                [side, count_bucket(player.library_size), 0, 0],
            );
            let floating = player.mana.white
                + player.mana.blue
                + player.mana.black
                + player.mana.red
                + player.mana.green
                + player.mana.colorless;
            self.emit(
                sink,
                Family::Pool,
                [side, count_bucket(clamp_count(floating)), 0, 0],
            );
            for card in &player.graveyard {
                self.emit(
                    sink,
                    Family::Graveyard,
                    [side, definition_part(*card), 0, 0],
                );
            }
        }
        self.emit(
            sink,
            Family::LifeDiff,
            [diff_bucket(own_life - other_life), my_turn, 0, 0],
        );
        self.hand(view, perspective, sink);
    }

    fn hand<S: TokenSink>(&self, view: &MagicView, perspective: PlayerId, sink: &mut S) {
        let untapped = view
            .battlefield
            .iter()
            .filter(|card| card.controller == perspective && !card.tapped)
            .filter(|card| match card.definition {
                VisiblePermanentDefinition::Card(id) => self.pack.is_land(id),
                VisiblePermanentDefinition::Token(_) | VisiblePermanentDefinition::FaceDown => {
                    false
                }
            })
            .count();
        let available = i64::try_from(untapped).unwrap_or(i64::MAX);
        for player in view
            .players
            .iter()
            .filter(|player| player.id == perspective)
        {
            for card in &player.hand {
                self.emit(
                    sink,
                    Family::HandCard,
                    [definition_part(card.definition), 0, 0, 0],
                );
                let cost = self.definition_mana_value(card.definition);
                self.emit(
                    sink,
                    Family::HandCost,
                    [
                        count_bucket(clamp_count(cost)),
                        u32::from(cost <= available),
                        0,
                        0,
                    ],
                );
            }
        }
    }

    fn definition_mana_value(&self, id: CardDefId) -> i64 {
        self.pack
            .get(id)
            .and_then(|card| self.pack.mana_value(card.default_face, &BTreeMap::new()))
            .map_or(0, |value| value.get().clamp(0, 30))
    }

    /// Battlefield facts read from the view, which carries card identity and
    /// current size. Returns the per-side totals the aggregates need.
    fn battlefield<S: TokenSink>(
        &self,
        observation: &SimulationEvaluationObservation,
        perspective: PlayerId,
        my_turn: u32,
        sink: &mut S,
    ) -> [SideTotals; 2] {
        let view = &observation.view;
        let anchor = step_class(view.turn.phase, view.turn.step) * 2 + my_turn;
        let mut totals = [SideTotals::default(), SideTotals::default()];
        for card in &view.battlefield {
            let side = Self::side(perspective, card.controller);
            let tapped = u32::from(card.tapped);
            let (kind, identity) = match card.definition {
                VisiblePermanentDefinition::Card(id) => (0, definition_part(id)),
                VisiblePermanentDefinition::Token(id) => (1, id.index()),
                VisiblePermanentDefinition::FaceDown => (2, 0),
            };
            self.emit(sink, Family::Permanent, [side, identity, tapped, kind]);
            if let VisiblePermanentDefinition::Card(id) = card.definition
                && self.pack.is_land(id)
            {
                let totals = &mut totals[usize::try_from(side).unwrap_or(0)];
                if card.tapped {
                    totals.tapped_lands += 1;
                } else {
                    totals.untapped_lands += 1;
                }
            }
            let (Some(power), Some(toughness)) = (card.power, card.toughness) else {
                continue;
            };
            let slot = &mut totals[usize::try_from(side).unwrap_or(0)];
            slot.creatures += 1;
            slot.power += power.clamp(0, 100);
            let (power, toughness) = (size_bucket(power), size_bucket(toughness));
            self.emit(
                sink,
                Family::PermanentSize,
                [side, power, toughness, tapped],
            );
            self.emit(
                sink,
                Family::PermanentAnchor,
                [side, power, toughness, anchor],
            );
        }
        totals
    }

    /// Facts only the rules can answer: the keywords a creature currently
    /// carries however it got them, and how many opposing creatures may
    /// legally block it.
    fn rules_permanents<S: TokenSink>(
        &self,
        observation: &SimulationEvaluationObservation,
        perspective: PlayerId,
        sink: &mut S,
    ) {
        for permanent in &observation.permanents {
            let EvaluationPermanentKind::Creature(creature) = &permanent.kind else {
                continue;
            };
            let side = Self::side(perspective, permanent.controller);
            let power = size_bucket(creature.power);
            for keyword in EvaluationKeyword::ALL {
                if creature.keywords.contains(keyword) {
                    self.emit(
                        sink,
                        Family::Keyword,
                        [side, keyword_index(keyword), power, 0],
                    );
                }
            }
            let unblockable = creature
                .opposing_creatures
                .saturating_sub(creature.blockers.min(creature.opposing_creatures));
            self.emit(
                sink,
                Family::Evasion,
                [
                    side,
                    power,
                    count_bucket(unblockable),
                    count_bucket(creature.opposing_creatures),
                ],
            );
        }
    }

    fn zones<S: TokenSink>(&self, view: &MagicView, perspective: PlayerId, sink: &mut S) {
        for object in &view.stack {
            let side = Self::side(perspective, object.controller);
            if let Some(id) = object.definition {
                self.emit(sink, Family::Stack, [side, definition_part(id), 0, 0]);
            }
        }
    }

    fn combat<S: TokenSink>(&self, view: &MagicView, perspective: PlayerId, sink: &mut S) {
        let Some(combat) = &view.combat else {
            return;
        };
        let composition = self.composition(view, perspective).bucket();
        let sizes: BTreeMap<u64, (u32, PlayerId)> = view
            .battlefield
            .iter()
            .map(|card| {
                (
                    card.handle,
                    (size_bucket(card.power.unwrap_or(0)), card.controller),
                )
            })
            .collect();
        for attacker in &combat.attackers {
            let Some((power, controller)) = sizes.get(&attacker.attacker) else {
                continue;
            };
            let blocked = combat
                .blockers
                .iter()
                .filter(|blocker| blocker.attackers.contains(&attacker.attacker))
                .count();
            let side = Self::side(perspective, *controller);
            self.emit(
                sink,
                Family::Attack,
                [
                    side,
                    *power,
                    count_bucket(clamp_count(i64::try_from(blocked).unwrap_or(0))),
                    0,
                ],
            );
            // Only my own attack is crossed with what the opponent plays.
            // What a declaration risks is a question about their deck, and
            // theirs attacking into mine is the mirror question about a deck
            // this summary does not describe.
            if side == 0 {
                self.emit(
                    sink,
                    Family::CompositionAttack,
                    [composition, *power, u32::from(blocked > 0), 0],
                );
            }
        }
    }

    fn aggregates<S: TokenSink>(
        &self,
        view: &MagicView,
        perspective: PlayerId,
        my_turn: u32,
        totals: &[SideTotals; 2],
        sink: &mut S,
    ) {
        for (side, slot) in totals.iter().enumerate() {
            let side = u32::try_from(side).unwrap_or(0);
            self.emit(
                sink,
                Family::CreatureCount,
                [side, count_bucket(slot.creatures), 0, 0],
            );
            self.emit(
                sink,
                Family::Lands,
                [
                    side,
                    count_bucket(slot.untapped_lands),
                    count_bucket(slot.tapped_lands),
                    0,
                ],
            );
        }
        let own_life = view
            .players
            .iter()
            .find(|player| player.id == perspective)
            .map_or(0, |player| player.life);
        let other_life: i64 = view
            .players
            .iter()
            .filter(|player| player.id != perspective)
            .map(|player| player.life)
            .sum();
        let race = [
            count_bucket(clamp_count(totals[0].power)),
            count_bucket(clamp_count(totals[1].power)),
            diff_bucket(own_life - other_life),
            0,
        ];
        self.emit(sink, Family::Race, race);
        // Composition crossed with what varies between candidates, and never
        // emitted alone. A deck summary is identical for every sibling at a
        // decision; on its own it can only shift them all.
        let composition = self.composition(view, perspective).bucket();
        self.emit(
            sink,
            Family::CompositionRace,
            [composition, race[0], race[2], 0],
        );
        let hand = view
            .players
            .iter()
            .find(|player| player.id == perspective)
            .map_or(0, |player| player.hand_size);
        self.emit(
            sink,
            Family::CompositionHand,
            [composition, count_bucket(hand), my_turn, 0],
        );
    }
}

fn clamp_count(value: i64) -> u32 {
    u32::try_from(value.clamp(0, 1_000)).unwrap_or(0)
}

/// Reads a key back as the fact it prices, resolving definitions through the
/// pack. This is what makes a fitted linear model auditable.
#[must_use]
pub fn describe(key: TokenKey, pack: &CardPack) -> String {
    let side = |index: u32| if index == 0 { "mine" } else { "theirs" };
    let composition = |bucket: u32| {
        let shape = bucket / 4;
        let evidence = match bucket % 4 {
            0 => "from-pool",
            1 => "few-seen",
            2 => "many-seen",
            _ => "disclosed",
        };
        format!("creatures{} curve{} {evidence}", shape / 3, shape % 3)
    };
    let card = |part: u32| {
        pack.name_for_definition(CardDefId::from_index(part))
            .map_or_else(|| format!("def#{part}"), ToOwned::to_owned)
    };
    let parts = key.parts;
    match key.family {
        Family::Bias => "bias".to_owned(),
        Family::Phase => format!(
            "phase p{} s{} {}",
            parts[0],
            parts[1],
            if parts[2] == 1 {
                "my-turn"
            } else {
                "their-turn"
            }
        ),
        Family::Life => format!("life {} bucket {}", side(parts[0]), parts[1]),
        Family::LifeDiff => format!(
            "life-diff bucket {} {}",
            parts[0],
            if parts[1] == 1 {
                "my-turn"
            } else {
                "their-turn"
            }
        ),
        Family::HandSize => format!("hand-size {} bucket {}", side(parts[0]), parts[1]),
        Family::LibrarySize => format!("library-size {} bucket {}", side(parts[0]), parts[1]),
        Family::HandCard => format!("hand-card {}", card(parts[0])),
        Family::HandCost => format!(
            "hand-cost mv-bucket {} {}",
            parts[0],
            if parts[1] == 1 {
                "affordable"
            } else {
                "not-yet"
            }
        ),
        Family::Permanent => format!(
            "permanent {} {} {}",
            side(parts[0]),
            card(parts[1]),
            if parts[2] == 1 { "tapped" } else { "untapped" }
        ),
        Family::PermanentSize => format!(
            "permanent-size {} {}/{} {}",
            side(parts[0]),
            parts[1],
            parts[2],
            if parts[3] == 1 { "tapped" } else { "untapped" }
        ),
        Family::PermanentAnchor => format!(
            "permanent-anchor {} {}/{} anchor {}",
            side(parts[0]),
            parts[1],
            parts[2],
            parts[3]
        ),
        Family::Keyword => format!(
            "keyword {} {} power {}",
            side(parts[0]),
            keyword_label(parts[1]),
            parts[2]
        ),
        Family::Evasion => format!(
            "evasion {} power {} unblockable {} of {}",
            side(parts[0]),
            parts[1],
            parts[2],
            parts[3]
        ),
        Family::Lands => format!(
            "lands {} untapped {} tapped {}",
            side(parts[0]),
            parts[1],
            parts[2]
        ),
        Family::Pool => format!("pool {} bucket {}", side(parts[0]), parts[1]),
        Family::Graveyard => format!("graveyard {} {}", side(parts[0]), card(parts[1])),
        Family::Stack => format!("stack {} {}", side(parts[0]), card(parts[1])),
        Family::Attack => format!(
            "attack {} power {} blockers {}",
            side(parts[0]),
            parts[1],
            parts[2]
        ),
        Family::CreatureCount => format!("creature-count {} bucket {}", side(parts[0]), parts[1]),
        Family::Race => format!(
            "race mine {} theirs {} life-diff {}",
            parts[0], parts[1], parts[2]
        ),
        Family::CompositionRace => format!(
            "composition {} race power {} life-diff {}",
            composition(parts[0]),
            parts[1],
            parts[2]
        ),
        Family::CompositionAttack => format!(
            "composition {} attacking power {} {}",
            composition(parts[0]),
            parts[1],
            if parts[2] == 1 {
                "blocked"
            } else {
                "unblocked"
            }
        ),
        Family::CompositionHand => format!(
            "composition {} hand-size {} {}",
            composition(parts[0]),
            parts[1],
            if parts[2] == 1 {
                "my-turn"
            } else {
                "their-turn"
            }
        ),
    }
}

fn keyword_label(index: u32) -> &'static str {
    match index {
        0 => "first-strike",
        1 => "trample",
        2 => "indestructible",
        3 => "defender",
        4 => "banding",
        _ => "unknown",
    }
}

/// The permanents report and the view agree on which objects are creatures,
/// which the encoder relies on when it crosses identity with size.
#[must_use]
pub fn creature_permanents(observation: &SimulationEvaluationObservation) -> usize {
    observation
        .permanents
        .iter()
        .filter(|permanent| matches!(permanent.kind, EvaluationPermanentKind::Creature(_)))
        .count()
}

/// The rules-reported permanents, exposed so a caller can assert the encoder
/// saw the same board the evaluator does.
#[must_use]
pub fn reported_permanents(
    observation: &SimulationEvaluationObservation,
) -> &[EvaluationPermanent] {
    &observation.permanents
}

#[cfg(test)]
#[path = "features_tests.rs"]
mod features_tests;

#[cfg(test)]
#[path = "features_bounds_tests.rs"]
mod features_bounds_tests;
