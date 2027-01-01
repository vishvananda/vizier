//! Per-pair observers whose source need not be a combatant (rules 509.3b,
//! 509.3d and 603.10). All pairs of one declaration see the same combat.

use super::super::{EngineFault, MagicEngine, combat_trigger_definitions, query, triggers};
use crate::state::{
    BlockOrigin, CauseRef, CombatState, MagicEventKind, ObjectReference, ObjectRole, RuleTag,
    RulesSource, TargetRef, ZoneKind,
};
use vizier_content_magic::{TriggerEventKind, TriggerSubject};
use vizier_core::{EventSeq, ObjectId, Shared};

/// The caller supplies just the new pairs, even when other blockers of the
/// same attacker already exist. The observer reads power and color after
/// blocks have been made, before any of the triggers can resolve.
pub(in crate::game) fn observe_pairs(
    engine: &MagicEngine,
    after: &CombatState,
    pairs: &(impl Iterator<Item = (ObjectId, ObjectId, BlockOrigin)> + Clone),
    caused_by: EventSeq,
    output: &mut Vec<triggers::ObservedTrigger>,
) -> Result<(), EngineFault> {
    if !engine.pack.has_block_pair_observers() || pairs.clone().next().is_none() {
        return Ok(());
    }
    let view = engine.rules_query();
    let battlefield = view.location(ZoneKind::Battlefield, None);
    if view.battlefield_ability_sources(battlefield).is_empty()
        || (!crate::state::verifying_memos()
            && view
                .battlefield_trigger_mask()
                .is_some_and(|mask| mask & crate::state::battlefield_trigger_bits::COMBAT == 0))
    {
        return Ok(());
    }
    let change = MagicEventKind::CombatChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: engine.active_flow().combat.clone(),
        after: Some(Shared::new(after.clone())),
    };
    let block_tag = RuleTag(31);
    view.with_staged_changes(
        &RulesSource::Rule(block_tag),
        CauseRef::Rule(block_tag),
        &[change],
        |query| {
            for &source in query.battlefield_ability_sources(battlefield) {
                if !matches!(query.object(source).map(|object| &object.role),
                    Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out)
                {
                    continue;
                }
                let current = query
                    .current_characteristics_shared(source)
                    .map_err(|_| EngineFault::Characteristics)?;
                for ability in combat_trigger_definitions::current_instances(
                    query,
                    source,
                    TriggerEventKind::CombatBlock,
                    &current.abilities,
                )? {
                    let trigger = ability
                        .trigger
                        .as_ref()
                        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
                    if !trigger.subject.observes_block_pairs() {
                        continue;
                    }
                    let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
                    let filter = trigger
                        .object_filter
                        .as_ref()
                        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
                    for (attacker, blocker, origin) in pairs.clone() {
                        let Some((subject, other, role, less)) =
                            orient(trigger.subject, attacker, blocker, origin)
                        else {
                            continue;
                        };
                        if !members_match(query, subject, other, less)?
                            || !query::predicate_matches(
                                query,
                                filter,
                                controller,
                                None,
                                &TargetRef::Object(other),
                            )
                        {
                            continue;
                        }
                        output.push(triggers::ObservedTrigger {
                            address: query.address(),
                            ability: ability.clone(),
                            source: ObjectReference::Live(source),
                            controller,
                            caused_by,
                            captured: super::pair_values(trigger, subject, other, role),
                        });
                    }
                }
            }
            Ok(())
        },
    )
}

fn orient(
    subject: TriggerSubject,
    attacker: ObjectId,
    blocker: ObjectId,
    origin: BlockOrigin,
) -> Option<(ObjectId, ObjectId, TriggerSubject, bool)> {
    if let TriggerSubject::EachBlockedAttacker { lesser_power_only } = subject {
        Some((
            attacker,
            blocker,
            TriggerSubject::CombatAttacker,
            lesser_power_only,
        ))
    } else if let TriggerSubject::EachBlockingCreature { lesser_power_only } = subject
        && origin != BlockOrigin::PutBlocking
    {
        Some((
            blocker,
            attacker,
            TriggerSubject::CombatBlocker,
            lesser_power_only,
        ))
    } else {
        None
    }
}

fn members_match(
    query: query::RulesQuery<'_>,
    subject: ObjectId,
    other: ObjectId,
    lesser_power_only: bool,
) -> Result<bool, EngineFault> {
    let Some(creature) = query
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
    else {
        return Ok(false);
    };
    let current = |object| {
        query
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::Characteristics)
    };
    let first = current(subject)?;
    let second = current(other)?;
    Ok(first.type_line.card_types.contains(&creature)
        && second.type_line.card_types.contains(&creature)
        && (!lesser_power_only
            || matches!((first.power, second.power), (Some(a), Some(b)) if b < a)))
}

#[test]
fn entering_already_blocking_only_triggers_the_attacker_side() {
    let attacker = ObjectId::from_parts(1, 1);
    let blocker = ObjectId::from_parts(2, 1);
    for lesser_power_only in [false, true] {
        let attacker_trigger = TriggerSubject::EachBlockedAttacker { lesser_power_only };
        let blocking = TriggerSubject::EachBlockingCreature { lesser_power_only };
        let put = BlockOrigin::PutBlocking;
        let made = BlockOrigin::EffectMadeBlocking;
        assert_eq!(
            orient(attacker_trigger, attacker, blocker, put),
            Some((
                attacker,
                blocker,
                TriggerSubject::CombatAttacker,
                lesser_power_only
            ))
        );
        assert_eq!(orient(blocking, attacker, blocker, put), None);
        assert_eq!(
            orient(blocking, attacker, blocker, made),
            Some((
                blocker,
                attacker,
                TriggerSubject::CombatBlocker,
                lesser_power_only
            ))
        );
        assert_eq!(orient(TriggerSubject::Any, attacker, blocker, put), None);
    }
}
