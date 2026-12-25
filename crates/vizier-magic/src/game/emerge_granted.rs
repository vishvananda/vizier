//! A static rule that gives emerge to the spells of a player (rules 601.2b,
//! 611.3 and 702.119a). The emerge cost is the mana cost of the spell. A card
//! with an election of its own keeps that one, and gets no second emerge
//! cost.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AdditionalCostDefinition, CostExprId, PermanentType, RegionCardType, TargetPredicate,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{SpellAbility, SpellChange};

use super::super::MagicEngine;
use crate::state::ObjectReference;

/// "By sacrificing a creature" (rule 702.119a).
pub(super) fn sacrifice(engine: &MagicEngine) -> Option<AdditionalCostDefinition> {
    let creature = engine
        .pack
        .region_card_type_id(RegionCardType::Permanent(PermanentType::Creature))?;
    Some(AdditionalCostDefinition::SacrificePermanent(
        TargetPredicate::PermanentTypes(vec![creature]),
    ))
}

/// The mana cost of the card, while some rule gives spells emerge.
pub(super) fn cost_id(engine: &MagicEngine, object: ObjectId) -> Option<CostExprId> {
    let player = engine
        .in_flight
        .as_ref()
        .map(|cursor| cursor.meta.player)
        .or_else(|| engine.priority_holder())?;
    applies(engine, object, player)
        .then(|| {
            engine
                .rules_query()
                .payable_reference_face_mana_cost(&ObjectReference::Live(object))
        })
        .flatten()
}

/// Whether a rule gives the spell which `player` casts from this card emerge.
/// One pass over the live rules, and one test of each face for each rule.
pub(super) fn applies(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    let granted = SpellChange::GrantAbility(SpellAbility::Emerge);
    let live = engine.live_static_restrictions().unwrap_or_default();
    if live.is_empty() {
        return false;
    }
    let rules =
        super::super::standing_spells::rules(engine.rules_query(), &live, player, |change| {
            *change == granted
        });
    !rules.is_empty()
        && !has_other_election(engine, object, player)
        && engine
            .announced_faces(object, None)
            .into_iter()
            .any(|face| engine.face_described(&rules, player, face))
}

fn has_other_election(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    use super::super::{
        adventure_layout, bestow, blitz, casualty, dash, evoke, freerunning, offspring, prowl,
        sneak, spectacle, surge, warp, web_slinging,
    };
    blitz::can_elect(engine, object, player)
        || freerunning::can_elect(engine, object, player)
        || prowl::can_elect(engine, object, player)
        || spectacle::can_elect(engine, object, player)
        || dash::can_elect(engine, object, player)
        || casualty::cost(engine, object).is_some()
        || offspring::cost(engine, object).is_some()
        || warp::can_elect(engine, object, player)
        || sneak::can_elect(engine, object, player)
        || web_slinging::can_elect(engine, object, player)
        || surge::can_elect(engine, object, player)
        || evoke::can_elect(engine, object, player)
        || adventure_layout::is_hand_cast_choice(engine, object, player)
        || bestow::cost_id(engine, object).is_some()
}
