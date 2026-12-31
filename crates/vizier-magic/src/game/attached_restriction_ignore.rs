//! CR 116.2c: paying a static ability's cost to ignore its effect is a special
//! action. Selection, payment and the player-scoped exception commit together.
use super::command::{BoundaryPlan, faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage};
use super::{
    AbilityActivation, CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingObjectChoiceDecision,
};
use crate::state::{
    Duration, EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    RegionPlacement, RuleQueryEffect, RuleQueryKind, RulesSource, TurnIdRef, TypedValue,
    ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};
use vizier_content_magic::{AbilityDefinition, AbilityKind, StaticOperation};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn ability(
    engine: &MagicEngine,
    action: AbilityActivation,
) -> Option<(&AbilityDefinition, bool)> {
    let current = engine
        .rules_query()
        .current_characteristics(action.source)
        .ok()?;
    current
        .abilities
        .iter()
        .filter_map(|id| engine.pack.catalog().ability(*id))
        .filter(|ability| {
            ability.kind == AbilityKind::Static && ability.ordinal == action.ability_ordinal
        })
        .find_map(|ability| {
            ability
                .static_contributions
                .iter()
                .find_map(|contribution| {
                    engine
                        .pack
                        .catalog()
                        .static_operations(contribution.program)
                        .ok()?
                        .iter()
                        .find_map(|operation| match operation {
                            StaticOperation::AllowControllerIgnoreAttachedRestrictions {
                                sacrifice,
                            } => Some((ability, *sacrifice)),
                            _ => None,
                        })
                })
        })
}

pub(super) fn controller(engine: &MagicEngine, action: AbilityActivation) -> Option<PlayerId> {
    let source = engine.state.active_object(action.source)?;
    if !matches!(&source.role, ObjectRole::Permanent(permanent) if !permanent.phased_out) {
        return None;
    }
    let attached = engine.rules_query().attached_object(action.source)?;
    engine
        .rules_query()
        .current_characteristics(attached)
        .ok()?
        .controller
}

pub(super) fn current_candidates(
    engine: &MagicEngine,
    action: AbilityActivation,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    let (_, sacrifice) = ability(engine, action)?;
    let player = controller(engine, action)?;
    let count = if sacrifice { 1 } else { 3 };
    if chosen.len() >= count {
        return None;
    }
    let location = if sacrifice {
        engine.location(ZoneKind::Battlefield, None)
    } else {
        engine.location(ZoneKind::Graveyard, Some(player))
    };
    let all = engine
        .rules_query()
        .rules_objects_in(location)
        .filter(|id| !sacrifice || engine.controller(*id) == Some(player))
        .collect::<Vec<_>>();
    if chosen
        .iter()
        .enumerate()
        .any(|(index, id)| !all.contains(id) || chosen[..index].contains(id))
        || all.len() < count
    {
        return None;
    }
    Some(all.into_iter().filter(|id| !chosen.contains(id)).collect())
}

pub(super) fn actions(engine: &MagicEngine, player: PlayerId) -> Vec<AbilityActivation> {
    if engine.state.relations().is_empty() {
        return Vec::new();
    }
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .filter(|source| engine.rules_query().attached_object(**source).is_some())
        .flat_map(|source| {
            engine
                .rules_query()
                .current_characteristics(*source)
                .ok()
                .into_iter()
                .flat_map(move |current| {
                    current.abilities.into_iter().filter_map(move |id| {
                        let ability = engine.pack.catalog().ability(id)?;
                        let action = AbilityActivation {
                            source: *source,
                            ability_ordinal: ability.ordinal,
                        };
                        (controller(engine, action) == Some(player)
                            && current_candidates(engine, action, &[]).is_some())
                        .then_some(action)
                    })
                })
        })
        .collect()
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    action: AbilityActivation,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    if controller(engine, action) != Some(meta.player) {
        return rejected(CommandRejection::UnknownAbility);
    }
    let Some(candidates) = current_candidates(engine, action, &[]) else {
        return rejected(CommandRejection::CannotPay);
    };
    let cursor = match InFlightAction::for_static_ability_choice(
        &engine.state,
        meta,
        action,
        candidates.clone(),
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    let outcome = pending(engine, &cursor, action.source, candidates);
    engine.in_flight = Some(cursor);
    outcome
}

/// Rebuild the unpaid selection prefix from current rules and a local command fence.
pub(super) fn cursor_for_prefix(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    action: AbilityActivation,
    chosen: &[ObjectId],
) -> Result<InFlightAction, EngineFault> {
    let candidates =
        current_candidates(engine, action, &[]).ok_or(EngineFault::InvalidInFlightCursor)?;
    let mut cursor =
        InFlightAction::for_static_ability_choice(&engine.state, meta, action, candidates)?;
    for (index, selected) in chosen.iter().enumerate() {
        if !current_candidates(engine, action, &chosen[..index])
            .is_some_and(|candidates| candidates.contains(selected))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let prefix = chosen[..=index].to_vec();
        let remaining = current_candidates(engine, action, &prefix)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        cursor.continue_static_ability_choice(action, remaining, prefix)?;
    }
    Ok(cursor)
}

pub(super) fn valid_cursor(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    action: AbilityActivation,
) -> bool {
    let InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage else {
        return false;
    };
    controller(engine, action) == Some(cursor.meta.player)
        && cursor.decision_player == cursor.meta.player
        && current_candidates(engine, action, chosen).as_ref() == Some(candidates)
}

pub(super) fn finish_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: super::in_flight::InFlightSubject,
    selected: Option<ObjectId>,
    chosen: &[ObjectId],
    cursor: &mut InFlightAction,
) -> MagicOutcome {
    let super::in_flight::InFlightSubject::ActivatedAbility(action) = subject else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(selected) = selected else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let Some((ability, sacrifice)) = ability(engine, action) else {
        return rejected(CommandRejection::UnknownAbility);
    };
    let ability_id = ability.id;
    let program = ability.static_contributions[0].program;
    if controller(engine, action) != Some(meta.player)
        || !current_candidates(engine, action, chosen).is_some_and(|ids| ids.contains(&selected))
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut next = chosen.to_vec();
    next.push(selected);
    if next.len() < if sacrifice { 1 } else { 3 } {
        let Some(candidates) = current_candidates(engine, action, &next) else {
            return rejected(CommandRejection::CannotPay);
        };
        if let Err(error) = cursor.continue_static_ability_choice(action, candidates.clone(), next)
        {
            return faulted(error);
        }
        return pending(engine, cursor, action.source, candidates);
    }
    let moves = next
        .iter()
        .map(|id| {
            let destination = if sacrifice {
                engine.location(ZoneKind::Graveyard, engine.owner(*id))
            } else {
                engine.location(ZoneKind::Exile, None)
            };
            let request = ZoneChangeRequest::move_to(
                *id,
                engine.state.active_game_id(),
                destination,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            );
            if sacrifice {
                request.with_reason(ZoneMoveReason::Sacrifice)
            } else {
                request
            }
        })
        .collect();
    let Ok(ids) = engine
        .state
        .effects()
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
    else {
        return faulted(EngineFault::EffectIdentity);
    };
    let source = RulesSource::Object(ObjectReference::Live(action.source));
    let effect = EffectState {
        id: ids[0],
        game: engine.state.active_game_id(),
        flow: Some(engine.active_flow_id()),
        source: source.clone(),
        controller: Some(meta.player),
        created_at: engine.state.next_timestamp,
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: crate::state::ignored_restrictions::IGNORE_ATTACHED_RESTRICTIONS,
            predicate: None,
            priority: 0,
        }),
        captured: vec![TypedValue::AbilityDefinition(ability_id)],
    };
    engine.commit_plan(
        meta,
        source,
        BoundaryPlan {
            before: vec![MagicEventKind::EffectCreated(Box::new(effect))],
            zone_change_batches: vec![moves],
            after: vec![engine.reset_priority_mutation(meta.player)],
            ..BoundaryPlan::default()
        },
    )
}

fn pending(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    source: ObjectId,
    candidates: Vec<ObjectId>,
) -> MagicOutcome {
    MagicOutcome::SuspendedObjectChoice(PendingObjectChoiceDecision {
        id: cursor.decision,
        player: cursor.decision_player,
        authority: engine
            .decision_authority(cursor.decision_player)
            .expect("priority player"),
        source,
        expected_revision: cursor.decision_revision,
        candidates,
    })
}
