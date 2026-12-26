//! The cost change of a spell that is cast by a granted play permission
//! (rule 601.2f): "that spell costs {2} more to cast". The grant records it
//! for each card that it names, so it applies to a cast of that incarnation
//! by the permitted player and to no other cast.
//!
//! Work: one pass over the records for each cost that is determined.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{ProgramId, StaticGenericCostModification};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{GrantCost, GrantCostChange, SpellAbility, SpellChange};

use super::MagicEngine;
use super::query::RulesQuery;
use crate::state::{
    EffectId, EffectKind, EffectState, GameInt, MagicEventKind, ObjectReference, RuleQueryEffect,
    RuleQueryKind, RuleTag, RulesSource, TypedValue,
};

pub(super) const GRANTED_COST: RuleTag = RuleTag(116_072);

pub(super) fn opposes(engine: RulesQuery<'_>, controller: PlayerId, player: PlayerId) -> bool {
    engine
        .count_matching_opponents(controller, |opponent| opponent.id == player)
        .is_some_and(|count| count > 0)
}

/// The record for one card that a grant names.
pub(super) fn record(
    engine: RulesQuery<'_>,
    id: EffectId,
    (source, controller, program): (&ObjectReference, PlayerId, ProgramId),
    (cost, card, player): (GrantCost, ObjectId, PlayerId),
    duration: crate::state::Duration,
) -> MagicEventKind {
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(source.clone()),
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration,
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: GRANTED_COST,
            predicate: None,
            priority: 0,
        }),
        captured: vec![
            TypedValue::Object(ObjectReference::Live(card)),
            TypedValue::Player(player),
            TypedValue::Integer(GameInt::new(cost.code())),
        ],
    }))
}

/// Add the changes that grants make to a cast of `card` by `caster`.
pub(super) fn modifications(
    engine: &MagicEngine,
    card: ObjectId,
    caster: PlayerId,
    matched: &mut Vec<(RulesSource, StaticGenericCostModification)>,
) -> Option<()> {
    let query = engine.rules_query();
    if query.magic_state().effects().is_empty() {
        return Some(());
    }
    for (_, record) in query.rule_effects(GRANTED_COST) {
        let [
            TypedValue::Object(granted),
            TypedValue::Player(player),
            TypedValue::Integer(code),
        ] = record.captured.as_slice()
        else {
            return None;
        };
        // A card that left the zone of the grant is named no longer.
        if *granted != ObjectReference::Live(card)
            || *player != caster
            || !query.duration_active(&record.duration)
        {
            continue;
        }
        let change = match GrantCost::from_code(code.get())?.change {
            GrantCostChange::Increase(amount) => SpellChange::IncreaseGeneric(amount.into()),
            GrantCostChange::Reduce(amount) => SpellChange::ReduceGeneric(amount.into()),
            GrantCostChange::Undaunted => SpellChange::GrantAbility(SpellAbility::Undaunted),
        };
        if let Some(modification) =
            super::spell_change::cost_change(engine, card, caster, None, &change)?
        {
            matched.push((
                RulesSource::Rule(super::spell_change::AWAITED_SPELL_CHANGE),
                modification,
            ));
        }
    }
    Some(())
}
