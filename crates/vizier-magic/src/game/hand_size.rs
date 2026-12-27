use crate::game::in_flight::suspend_object_group_choice;
use vizier_content_magic::{MaximumHandSize, StaticPlayerReference, StaticRestriction};
use vizier_core::{ArenaError, ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::in_flight::{
    InFlightStage, InFlightSubject, ObjectGroupChoiceSpec, ObjectGroupSelection,
};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::state::{
    DiscardCause, Duration, EffectKind, EffectState, FormatRuleId, MagicState, ObjectRole,
    RegionPlacement, RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, TypedValue,
    ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};

const DEFAULT_MAXIMUM_HAND_SIZE: u16 = 7;

pub(super) const FORMAT_MAXIMUM_HAND_SIZE: RuleTag = RuleTag(402_002);
const FORMAT_HAND_SIZE_RULE: FormatRuleId = FormatRuleId(402_002);

pub(super) fn setup_maximum(
    state: &mut MagicState,
    player: PlayerId,
    maximum: u16,
) -> Result<(), ArenaError> {
    let game = state.active_game_id();
    let created_at = state.next_timestamp;
    state.effects_mut().insert_with(|id| EffectState {
        id,
        game,
        flow: None,
        source: RulesSource::Format(FORMAT_HAND_SIZE_RULE),
        controller: Some(player),
        created_at,
        duration: Duration::Permanent,
        program: super::query::CORE_SPELL_PROGRAM,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Restriction,
            query: FORMAT_MAXIMUM_HAND_SIZE,
            predicate: None,
            priority: 0,
        }),
        captured: vec![TypedValue::Integer(i64::from(maximum).into())],
    })?;
    Ok(())
}

fn format_maximum(engine: &MagicEngine, player: PlayerId) -> u16 {
    if engine.state.effects().is_empty() {
        return DEFAULT_MAXIMUM_HAND_SIZE;
    }
    engine.state.active_effects().find_map(|(_, effect)| {
        if effect.controller != Some(player)
            || effect.source != RulesSource::Format(FORMAT_HAND_SIZE_RULE)
            || !matches!(&effect.kind, EffectKind::Query(query)
                if query.kind == RuleQueryKind::Restriction && query.query == FORMAT_MAXIMUM_HAND_SIZE)
        {
            return None;
        }
        match effect.captured.as_slice() {
            [TypedValue::Integer(size)] => u16::try_from(size.get()).ok(),
            _ => None,
        }
    }).unwrap_or(DEFAULT_MAXIMUM_HAND_SIZE)
}

pub(super) enum CleanupDiscardPlan {
    Complete(Vec<ZoneChangeRequest>),
    Choice(ObjectGroupChoiceSpec),
}

pub(super) fn plan(engine: &MagicEngine) -> Result<CleanupDiscardPlan, EngineFault> {
    let selections = engine
        .in_flight
        .as_ref()
        .map(|in_flight| in_flight.object_group_selections.as_slice())
        .unwrap_or_default();
    plan_with(engine, selections)
}

/// The cleanup discard, given the choices the turn boundary has been told.
fn plan_with(
    engine: &MagicEngine,
    selections: &[ObjectGroupSelection],
) -> Result<CleanupDiscardPlan, EngineFault> {
    let Some(player) = engine.active_player() else {
        return Ok(CleanupDiscardPlan::Complete(Vec::new()));
    };
    let hand = engine.location(ZoneKind::Hand, Some(player));
    // Hand order is visible to the chooser and survives recipient-root
    // reconstruction; object allocator order does not.
    let candidates = engine.objects_in(hand).to_vec();
    let discard_count = required_discard_count(engine, candidates.len())?;
    let choice = ObjectGroupChoiceSpec {
        source: None,
        kind: ObjectGroupChoiceKind::CleanupDiscard,
        minimum: discard_count,
        maximum: discard_count,
        ordered: false,
        candidates,
    };
    if discard_count == 0 {
        return if selections.is_empty() {
            Ok(CleanupDiscardPlan::Complete(Vec::new()))
        } else {
            Err(EngineFault::InvalidInFlightChoices)
        };
    }
    let Some(selection) = selections.first() else {
        return Ok(CleanupDiscardPlan::Choice(choice));
    };
    if selections.len() != 1 || selection.choice != choice {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    cleanup_requests(engine, &selection.objects).map(CleanupDiscardPlan::Complete)
}

/// The public cleanup cardinality, derived by the same live maximum-hand rule.
pub(super) fn required_discard_count(
    engine: &MagicEngine,
    hand_size: usize,
) -> Result<u32, EngineFault> {
    let Some(player) = engine.active_player() else {
        return Ok(0);
    };
    let count =
        current_maximum(engine, player)?.map_or(0, |maximum| hand_size.saturating_sub(maximum));
    u32::try_from(count).map_err(|_| EngineFault::ProgramEvaluation)
}

/// CR 613.11. The latest fixed or unlimited effect supersedes everything
/// before it. Later adjustments commute, so two scans suffice without
/// sorting the battlefield. None means the player has no maximum.
fn current_maximum(engine: &MagicEngine, player: PlayerId) -> Result<Option<usize>, EngineFault> {
    let restrictions = engine.live_static_restrictions()?;
    let applicable = restrictions.iter().filter_map(|restriction| {
        let StaticRestriction::MaximumHandSize {
            player: subject,
            maximum,
        } = restriction.restriction
        else {
            return None;
        };
        player_matches(engine, restriction, subject, player).then_some((
            (
                restriction.timestamp,
                restriction.source,
                restriction.program,
            ),
            restriction,
            maximum,
        ))
    });
    let latest = applicable
        .clone()
        .filter(|(_, _, maximum)| !matches!(maximum, MaximumHandSize::Adjust(_)))
        .max_by_key(|(order, _, _)| *order);
    let (since, mut size) = match latest {
        Some((_, _, MaximumHandSize::Unlimited)) => return Ok(None),
        Some((order, live, maximum)) => (Some(order), set_size(engine, live, maximum)?),
        None => (None, i64::from(format_maximum(engine, player))),
    };
    for (order, _, maximum) in applicable {
        if let MaximumHandSize::Adjust(delta) = maximum
            && since.is_none_or(|reset| order > reset)
        {
            size = size
                .checked_add(i64::from(delta))
                .ok_or(EngineFault::ProgramEvaluation)?;
        }
    }
    // A negative maximum requires discarding the entire hand (CR 514.1).
    usize::try_from(size.max(0))
        .map(Some)
        .map_err(|_| EngineFault::ProgramEvaluation)
}

/// The size that a rule of the "is" form states now.
fn set_size(
    engine: &MagicEngine,
    live: &super::turn::LiveStaticRestriction,
    maximum: MaximumHandSize,
) -> Result<i64, EngineFault> {
    match maximum {
        MaximumHandSize::Fixed(size) => Ok(i64::from(size)),
        MaximumHandSize::SourceCounters(kind) => Ok(engine
            .state
            .objects()
            .get(live.source)
            .and_then(|object| object.counters.get(&super::source_counter::kind_id(kind)))
            .map_or(0, |count| count.get())),
        MaximumHandSize::LessGraveyardCardTypes(value) => {
            let Some(controller) = live.you(engine.rules_query()) else {
                return Err(EngineFault::Characteristics);
            };
            let graveyard = engine.location(ZoneKind::Graveyard, Some(controller));
            let mut types = std::collections::BTreeSet::new();
            for card in engine.objects_in(graveyard) {
                let current = engine
                    .rules_query()
                    .current_characteristics_shared(*card)
                    .map_err(|_| EngineFault::Characteristics)?;
                types.extend(current.type_line.card_types.iter().copied());
            }
            let types = i64::try_from(types.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
            Ok(i64::from(value) - types)
        }
        MaximumHandSize::Unlimited | MaximumHandSize::Adjust(_) => {
            Err(EngineFault::ProgramEvaluation)
        }
    }
}

fn player_matches(
    engine: &MagicEngine,
    live: &super::turn::LiveStaticRestriction,
    subject: StaticPlayerReference,
    player: PlayerId,
) -> bool {
    let you = || live.you(engine.rules_query());
    match subject {
        StaticPlayerReference::SourceController => you() == Some(player),
        StaticPlayerReference::EachPlayer => true,
        StaticPlayerReference::Opponents => you().is_some_and(|controller| {
            super::query::players_are_opponents(&engine.state, controller, player)
        }),
        StaticPlayerReference::ChosenPlayer => {
            super::entry_values::chosen_player(&engine.state, live.source) == Some(player)
        }
    }
}

pub(super) fn begin_turn(engine: &mut MagicEngine, meta: MagicCommandMeta) -> MagicOutcome {
    match plan(engine) {
        Ok(CleanupDiscardPlan::Complete(_)) => super::skip_replacement::begin_turn(engine, meta),
        Ok(CleanupDiscardPlan::Choice(choice)) => suspend(engine, meta, choice),
        Err(error) => faulted(error),
    }
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        ref objects,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, stored) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    let stored = stored.clone();
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(in_flight) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let expected = match plan(engine) {
        Ok(CleanupDiscardPlan::Choice(choice)) => choice,
        Ok(CleanupDiscardPlan::Complete(_)) | Err(_) => {
            return rejected(CommandRejection::IllegalObjectDecision);
        }
    };
    let stage_matches = matches!(
        &in_flight.stage,
        InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } if *source == expected.source
            && *kind == expected.kind
            && *minimum == expected.minimum
            && *maximum == expected.maximum
            && *ordered == expected.ordered
            && *candidates == expected.candidates
    );
    if !stage_matches
        || !in_flight.matches_resume_meta(meta)
        || in_flight.decision_player != meta.player
        || in_flight.decision != decision_id
        || in_flight.decision_revision != decision_revision
        || in_flight.validate_fence_in(engine).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine.in_flight.take().expect("validated cleanup choice");
    if let Err(error) = cursor.select_object_group(objects.clone()) {
        engine.in_flight = Some(cursor);
        return faulted(error);
    }
    engine.in_flight = Some(cursor);
    let outcome = super::turn_end::replay_boundary(engine, stored.meta, &stored.command);
    engine.record_resumed_outcome(key, meta, command, outcome)
}

fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    choice: ObjectGroupChoiceSpec,
) -> MagicOutcome {
    let player = engine
        .active_player()
        .expect("turn boundary has an active player");
    suspend_object_group_choice(engine, meta, player, InFlightSubject::TurnBoundary, choice)
}

fn cleanup_requests(
    engine: &MagicEngine,
    objects: &[ObjectId],
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    objects
        .iter()
        .copied()
        .map(|object| {
            let owner = engine.owner(object).ok_or(EngineFault::SpellOwner)?;
            Ok(ZoneChangeRequest::move_to(
                object,
                engine.state.active_game_id(),
                engine.location(ZoneKind::Graveyard, Some(owner)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
            .with_reason(ZoneMoveReason::Discard(DiscardCause::TurnBased)))
        })
        .collect()
}

pub(super) fn cleanup_zone_changes(
    engine: &MagicEngine,
    selections: &[ObjectGroupSelection],
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    match plan_with(engine, selections)? {
        CleanupDiscardPlan::Complete(requests) => Ok(requests),
        CleanupDiscardPlan::Choice(_) => Err(EngineFault::InvalidInFlightChoices),
    }
}
