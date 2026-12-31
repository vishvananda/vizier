//! What a position counts, for each thing the hand-written theory prices.
//!
//! This is the `phi(observation, perspective)` the
//! [search agent plan](../../../../design/bot-search-agent.md) asks for: the
//! same board reading the evaluator always did, stopped one step short of
//! multiplying by a constant. A leaf value is
//! `weights · features`, so the constants can be fitted from play without
//! any of the reading changing.
//!
//! Features are the difference between the perspective's counts and everyone
//! else's, which is the quantity the evaluator has always scored, and which a
//! logistic fit can consume directly.

use vizier_core::PlayerId;

use crate::state::{OpeningHandState, OpeningHandStatus};
use crate::{
    CardPack, EvaluationCreature, EvaluationKeyword, EvaluationPermanent, EvaluationPermanentKind,
    MagicView, SimulationEvaluationObservation, VisiblePermanent, VisiblePermanentDefinition,
    VisibleStackObjectKind,
};

use super::material_weights::{MaterialTerm, MaterialWeights};

/// One count per [`MaterialTerm`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialFeatures([i64; MaterialTerm::COUNT]);

impl Default for MaterialFeatures {
    fn default() -> Self {
        Self::ZERO
    }
}

impl MaterialFeatures {
    /// An empty position: every count zero.
    pub const ZERO: Self = Self([0; MaterialTerm::COUNT]);

    #[must_use]
    pub const fn count(&self, term: MaterialTerm) -> i64 {
        self.0[term.index()]
    }

    #[must_use]
    pub const fn values(&self) -> &[i64; MaterialTerm::COUNT] {
        &self.0
    }

    pub const fn add(&mut self, term: MaterialTerm, amount: i64) {
        let slot = &mut self.0[term.index()];
        *slot = slot.saturating_add(amount);
    }

    /// Subtracts another side's counts, which is how a perspective's view of
    /// a position is formed.
    pub const fn subtract(&mut self, other: &Self) {
        let mut index = 0;
        while index < MaterialTerm::COUNT {
            self.0[index] = self.0[index].saturating_sub(other.0[index]);
            index += 1;
        }
    }

    /// The value these counts have under `weights`.
    #[must_use]
    pub fn value(&self, weights: &MaterialWeights) -> i64 {
        MaterialTerm::ALL.into_iter().fold(0_i64, |total, term| {
            total.saturating_add(weights.contribution(term, self.count(term)))
        })
    }

    /// The counts a full rules report supports, from `perspective`.
    #[must_use]
    pub fn of(
        pack: &CardPack,
        observation: &SimulationEvaluationObservation,
        perspective: PlayerId,
    ) -> Self {
        Board {
            pack,
            view: &observation.view,
            opening_hands: &observation.opening_hands,
            permanents: &observation.permanents,
            floating_mana: &observation.floating_mana,
        }
        .difference(perspective)
    }

    /// The counts a bare view supports, from `perspective`. Without a rules
    /// report a permanent is priced by its visible size alone.
    #[must_use]
    pub fn of_view(pack: &CardPack, view: &MagicView, perspective: PlayerId) -> Self {
        Board {
            pack,
            view,
            opening_hands: &[],
            permanents: &[],
            floating_mana: &[],
        }
        .difference(perspective)
    }

    /// The exact same counts as [`Self::of`] over `observe_for_evaluation`,
    /// read directly from `engine` without constructing a `MagicView` or
    /// allocating an intermediate `Vec<EvaluationPermanent>`.
    ///
    /// Returns `None` only in the degenerate case where a battlefield object
    /// failed characteristic derivation and the view-based fallback would read
    /// `view.battlefield`.
    #[must_use]
    pub(crate) fn of_engine(engine: &crate::MagicEngine, perspective: PlayerId) -> Option<Self> {
        let _span = crate::state::profile::span("material_features_direct");
        let mut acc: (
            smallvec::SmallVec<[(PlayerId, Self, i64); 4]>,
            Option<usize>,
        ) = (smallvec::SmallVec::new(), None);
        let ok = crate::game::visit_material_board(
            engine,
            perspective,
            &mut acc,
            |(per_player, perspective_slot),
             player_id,
             raw_life,
             hand_size,
             opening,
             raw_floating| {
                let mut features = Self::ZERO;
                let life = raw_life.clamp(-1_000, 1_000);
                let short = (10 - life).clamp(0, 30);
                features.add(MaterialTerm::Life, life);
                features.add(MaterialTerm::LifeShortfall, short * short);
                let hand = effective_hand_size(hand_size, opening).min(4_096);
                features.add(MaterialTerm::HandCard, i64::from(hand));
                features.add(MaterialTerm::FloatingMana, raw_floating.clamp(0, 1_000));
                if player_id == perspective {
                    *perspective_slot = Some(per_player.len());
                }
                per_player.push((player_id, features, 0_i64));
            },
            |(per_player, _), permanent| {
                let Some((_, features, lands)) = per_player
                    .iter_mut()
                    .find(|(id, _, _)| *id == permanent.controller)
                else {
                    return;
                };
                match &permanent.kind {
                    EvaluationPermanentKind::Land => {
                        *lands += 1;
                        if !permanent.tapped {
                            features.add(MaterialTerm::UntappedLand, 1);
                        }
                    }
                    EvaluationPermanentKind::Attachment => {}
                    EvaluationPermanentKind::Other { mana_value } => {
                        features.add(MaterialTerm::OtherPermanentBase, 1);
                        features.add(MaterialTerm::OtherPermanentMana, (*mana_value).clamp(0, 20));
                    }
                    EvaluationPermanentKind::Creature(creature) => {
                        creature_features(creature, permanent.tapped, features);
                    }
                }
            },
            |(per_player, _), controller, is_creature| {
                let Some((_, features, _)) =
                    per_player.iter_mut().find(|(id, _, _)| *id == controller)
                else {
                    return;
                };
                if is_creature {
                    features.add(MaterialTerm::StackCreature, 1);
                } else {
                    features.add(MaterialTerm::StackOther, 1);
                }
            },
        );
        if !ok {
            return None;
        }
        let (mut per_player, mut perspective_slot) = acc;
        if perspective_slot.is_none() {
            perspective_slot = Some(per_player.len());
            per_player.push((perspective, Self::ZERO, 0_i64));
        }
        for (_, features, lands) in &mut per_player {
            features.add(MaterialTerm::LandsToSix, (*lands).min(6));
            features.add(MaterialTerm::LandsBeyondSix, (*lands - 6).max(0));
        }
        let p_slot = perspective_slot.expect("perspective slot initialized");
        let mut total = per_player[p_slot].1;
        for (idx, (_, other, _)) in per_player.iter().enumerate() {
            if idx != p_slot {
                total.subtract(other);
            }
        }
        Some(total)
    }
}

/// Everything one reading of a position needs, gathered so that counting a
/// seat is one argument rather than five.
struct Board<'a> {
    pack: &'a CardPack,
    view: &'a MagicView,
    opening_hands: &'a [(PlayerId, OpeningHandState)],
    permanents: &'a [EvaluationPermanent],
    floating_mana: &'a [(PlayerId, i64)],
}

impl Board<'_> {
    /// The perspective's counts less everyone else's.
    fn difference(&self, perspective: PlayerId) -> MaterialFeatures {
        let mut features = self.player(perspective);
        for player in &self.view.players {
            if player.id != perspective {
                features.subtract(&self.player(player.id));
            }
        }
        features
    }

    fn player(&self, player: PlayerId) -> MaterialFeatures {
        let mut features = MaterialFeatures::ZERO;
        if let Some(facts) = self.view.players.iter().find(|facts| facts.id == player) {
            let life = facts.life.clamp(-1_000, 1_000);
            let short = (10 - life).clamp(0, 30);
            features.add(MaterialTerm::Life, life);
            features.add(MaterialTerm::LifeShortfall, short * short);
            let opening = self
                .opening_hands
                .iter()
                .find_map(|(id, state)| (*id == player).then_some(*state));
            let hand = effective_hand_size(facts.hand_size, opening).min(4_096);
            features.add(MaterialTerm::HandCard, i64::from(hand));
        }
        let floating = self
            .floating_mana
            .iter()
            .find_map(|(id, mana)| (*id == player).then_some(*mana))
            .unwrap_or(0);
        features.add(MaterialTerm::FloatingMana, floating.clamp(0, 1_000));
        let mut lands = 0_i64;
        if self.permanents.is_empty() {
            lands += self.visible(player, &mut features);
        }
        lands += self.reported(player, &mut features);
        self.stack(player, &mut features);
        features.add(MaterialTerm::LandsToSix, lands.min(6));
        features.add(MaterialTerm::LandsBeyondSix, (lands - 6).max(0));
        features
    }

    /// A battlefield with no rules report behind it. Returns the lands seen.
    fn visible(&self, player: PlayerId, features: &mut MaterialFeatures) -> i64 {
        let mut lands = 0_i64;
        for card in self
            .view
            .battlefield
            .iter()
            .filter(|card| card.controller == player)
        {
            if let VisiblePermanentDefinition::Card(definition) = card.definition
                && self.pack.is_land(definition)
            {
                lands += 1;
                if !card.tapped {
                    features.add(MaterialTerm::UntappedLand, 1);
                }
                continue;
            }
            visible_permanent(card, features);
        }
        lands
    }

    /// The permanents the rules reported. Returns the lands among them.
    fn reported(&self, player: PlayerId, features: &mut MaterialFeatures) -> i64 {
        let mut lands = 0_i64;
        for permanent in self
            .permanents
            .iter()
            .filter(|permanent| permanent.controller == player)
        {
            match &permanent.kind {
                EvaluationPermanentKind::Land => {
                    lands += 1;
                    if !permanent.tapped {
                        features.add(MaterialTerm::UntappedLand, 1);
                    }
                }
                EvaluationPermanentKind::Attachment => {}
                EvaluationPermanentKind::Other { mana_value } => {
                    features.add(MaterialTerm::OtherPermanentBase, 1);
                    features.add(MaterialTerm::OtherPermanentMana, (*mana_value).clamp(0, 20));
                }
                EvaluationPermanentKind::Creature(creature) => {
                    creature_features(creature, permanent.tapped, features);
                }
            }
        }
        lands
    }

    fn stack(&self, player: PlayerId, features: &mut MaterialFeatures) {
        for spell in &self.view.stack {
            if spell.controller != player
                || spell.object_kind != Some(VisibleStackObjectKind::Spell)
            {
                continue;
            }
            if spell.definition.is_some_and(|id| self.pack.is_creature(id)) {
                features.add(MaterialTerm::StackCreature, 1);
            } else {
                features.add(MaterialTerm::StackOther, 1);
            }
        }
    }
}

/// A creature as the rules report it, counted rather than priced. The shape
/// follows [`super::MaterialEvaluator`]'s reading exactly: a creature
/// stranded tapped contributes only that fact, and evasion keeps its own
/// rounding because the share is a ratio the rules answer per creature.
fn creature_features(creature: &EvaluationCreature, tapped: bool, features: &mut MaterialFeatures) {
    if tapped && !creature.untaps_normally {
        features.add(MaterialTerm::CreatureStranded, 1);
        return;
    }
    let power = creature.power.clamp(0, 1_000);
    let toughness = creature.toughness.clamp(0, 1_000);
    features.add(MaterialTerm::CreatureBase, 1);
    features.add(MaterialTerm::CreaturePower, power);
    features.add(MaterialTerm::CreatureToughness, toughness);
    if creature.opposing_creatures > 0 {
        let unable = i64::from(
            creature.opposing_creatures - creature.blockers.min(creature.opposing_creatures),
        );
        let share = power * 30 * unable / i64::from(creature.opposing_creatures);
        features.add(MaterialTerm::CreatureEvasion, share);
    }
    let keywords = creature.keywords;
    if keywords.contains(EvaluationKeyword::FirstStrike) {
        features.add(MaterialTerm::FirstStrikeBase, 1);
        features.add(MaterialTerm::FirstStrikePower, power);
    }
    if keywords.contains(EvaluationKeyword::Trample) {
        features.add(MaterialTerm::Trample, (power - 1).max(0));
    }
    if keywords.contains(EvaluationKeyword::Indestructible) {
        features.add(MaterialTerm::Indestructible, 1);
    }
    if keywords.contains(EvaluationKeyword::Banding) {
        features.add(MaterialTerm::Banding, 1);
    }
    if keywords.contains(EvaluationKeyword::Defender) {
        features.add(MaterialTerm::DefenderBase, 1);
        features.add(MaterialTerm::DefenderPower, power);
    }
    if tapped {
        features.add(MaterialTerm::CreatureTapped, 1);
    }
}

fn visible_permanent(card: &VisiblePermanent, features: &mut MaterialFeatures) {
    match (card.power, card.toughness) {
        (Some(power), Some(toughness)) => {
            features.add(MaterialTerm::ViewCreatureBase, 1);
            features.add(MaterialTerm::ViewCreaturePower, power.clamp(0, 1_000));
            features.add(
                MaterialTerm::ViewCreatureToughness,
                toughness.clamp(0, 1_000),
            );
        }
        _ => features.add(MaterialTerm::ViewOther, 1),
    }
}

/// A hand as the evaluator counts it: a declared mulligan already counts at
/// the size it will keep, not at the temporary full redraw.
fn effective_hand_size(size: u32, opening: Option<OpeningHandState>) -> u32 {
    let Some(opening) = opening else {
        return size;
    };
    match opening.status {
        OpeningHandStatus::Bottoming => size.saturating_sub(opening.bottom_count()),
        OpeningHandStatus::MulliganDeclared => {
            // A redraw is already declared, but has not yet taken effect. Count
            // its eventual kept size, not the temporary full redraw. This is a
            // value estimate over public setup facts, never a rules mutation.
            let paid = (u64::from(opening.mulligans_taken) + 1)
                .saturating_sub(u64::from(opening.free_mulligans));
            let kept = u64::from(opening.starting_size).saturating_sub(paid);
            size.min(u32::try_from(kept).expect("bounded starting size"))
        }
        OpeningHandStatus::ChoosingStartingPlayer
        | OpeningHandStatus::Deciding
        | OpeningHandStatus::Kept
        | OpeningHandStatus::PregameFinished => size,
    }
}

/// What the theory says one creature is worth on its own. This is the
/// evaluator's own reading, exposed so a test and a weight report can state
/// a claim about a creature without building a board around it.
#[must_use]
pub fn creature_points(
    creature: &EvaluationCreature,
    tapped: bool,
    weights: &MaterialWeights,
) -> i64 {
    let mut features = MaterialFeatures::ZERO;
    creature_features(creature, tapped, &mut features);
    features.value(weights)
}

/// What the theory says a life total is worth, including the convexity of
/// the last ten points.
#[must_use]
pub fn life_points(life: i64, weights: &MaterialWeights) -> i64 {
    let life = life.clamp(-1_000, 1_000);
    let short = (10 - life).clamp(0, 30);
    let mut features = MaterialFeatures::ZERO;
    features.add(MaterialTerm::Life, life);
    features.add(MaterialTerm::LifeShortfall, short * short);
    features.value(weights)
}

#[cfg(test)]
#[path = "material_features_tests.rs"]
mod material_features_tests;
