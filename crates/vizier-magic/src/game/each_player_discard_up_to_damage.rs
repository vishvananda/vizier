//! Resolves an ordered set of optional hand choices followed by damage based
//! on how many cards each player chose to discard.

use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::resolve::{InstantResolutionEffects, start_resolving};
use super::{
    EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectGroupChoiceKind,
};
use crate::state::{
    DamageRecipient, DiscardCause, MagicEventKind, ObjectReference, ObjectRole, RegionPlacement,
    SpellState, TargetRef, ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};

enum Progress {
    Choice {
        player: PlayerId,
        spec: ObjectGroupChoiceSpec,
    },
    DiscardPlacement {
        player: PlayerId,
        source: ObjectId,
        cards: Vec<ObjectId>,
    },
    Complete {
        batches: Vec<Vec<ZoneChangeRequest>>,
        counts: Vec<(PlayerId, usize)>,
    },
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    _spell: &SpellState,
    players: &[PlayerId],
    maximum: i64,
    controller: PlayerId,
) -> MagicOutcome {
    let Ok((expected_players, expected_maximum, expected_controller)) =
        action(engine, stack_object)
    else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if players != expected_players
        || maximum != expected_maximum
        || controller != expected_controller
    {
        return faulted(EngineFault::ProgramEvaluation);
    }
    match plan(engine, stack_object, players, maximum) {
        Ok(Progress::Choice { player, spec }) if engine.in_flight.is_none() => {
            begin(engine, meta, stack_object, player, spec)
        }
        Ok(Progress::Choice { player, spec }) => suspend(engine, meta, stack_object, player, spec),
        Ok(Progress::DiscardPlacement {
            player,
            source,
            cards,
            ..
        }) => super::discard_replacement::suspend(engine, meta, player, source, cards),
        Ok(Progress::Complete { batches, counts }) => {
            finish(engine, meta, stack_object, batches, counts, maximum)
        }
        Err(error) => faulted(error),
    }
}

pub(super) fn current_choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let (players, maximum, _) = action(engine, stack_object).ok()?;
    match plan(engine, stack_object, &players, maximum).ok()? {
        Progress::Choice { player, spec } => Some((player, spec)),
        Progress::DiscardPlacement { .. } | Progress::Complete { .. } => None,
    }
}

pub(super) fn current_discard_placement(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(PlayerId, ObjectId, Vec<ObjectId>)> {
    let (players, maximum, _) = action(engine, stack_object).ok()?;
    match plan(engine, stack_object, &players, maximum).ok()? {
        Progress::DiscardPlacement {
            player,
            source,
            cards,
            ..
        } => Some((player, source, cards)),
        Progress::Choice { .. } | Progress::Complete { .. } => None,
    }
}

pub(super) fn is_spell(engine: &MagicEngine, stack_object: ObjectId) -> bool {
    action(engine, stack_object).is_ok()
}

pub(super) fn after_departure(
    engine: &MagicEngine,
    spell: ObjectId,
) -> Result<super::concession::MultiplayerProgress, EngineFault> {
    use super::concession::MultiplayerProgress as Next;
    use super::prevention::DamageResolution;
    let (players, maximum, _) = action(engine, spell)?;
    Ok(match plan(engine, spell, &players, maximum)? {
        Progress::Choice { player, spec } => Next::Group(player, spec),
        Progress::DiscardPlacement {
            player,
            source,
            cards,
        } => Next::Placement(player, source, cards),
        Progress::Complete { batches, counts } => {
            let recipients = damage_recipients(engine, counts, maximum)?;
            match engine.plan_spell_damage(spell, recipients, Vec::new())? {
                DamageResolution::Choice(choice) => Next::Damage(choice),
                DamageResolution::Complete {
                    damage,
                    mut mutations,
                } => {
                    mutations.extend(damage.map(MagicEventKind::DamageDealt));
                    Next::Complete {
                        batches,
                        middle: mutations,
                    }
                }
            }
        }
    })
}

pub(super) fn clear_completed_cursor(engine: &mut MagicEngine) -> Option<InFlightAction> {
    let stack_object = engine
        .in_flight
        .as_ref()
        .and_then(|cursor| {
            matches!(cursor.stage, InFlightStage::ObjectGroupChoice { .. })
                .then_some(cursor.subject)
        })
        .and_then(|subject| match subject {
            InFlightSubject::ResolutionSpell(object) => Some(object),
            _ => None,
        })?;
    let (players, maximum, _) = action(engine, stack_object).ok()?;
    matches!(
        plan(engine, stack_object, &players, maximum),
        Ok(Progress::Complete { .. })
    )
    .then(|| engine.in_flight.take())
    .flatten()
}

fn plan(
    engine: &MagicEngine,
    stack_object: ObjectId,
    players: &[PlayerId],
    maximum: i64,
) -> Result<Progress, EngineFault> {
    plan_with_choice_players(engine, stack_object, players, maximum, |_| {}, |_| {})
}

/// Identify prior answer subjects through the same production plan.
pub(super) fn prior_choice_players(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<PlayerId>> {
    let (players, maximum, _) = action(engine, stack_object).ok()?;
    let mut subjects = Vec::new();
    plan_with_choice_players(
        engine,
        stack_object,
        &players,
        maximum,
        |player| {
            subjects.push(player);
        },
        |_| {},
    )
    .ok()?;
    Some(subjects)
}

/// Identify consumed placement subjects through the same production plan.
pub(super) fn prior_placement_players(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<PlayerId>> {
    let mut subjects = Vec::new();
    let (players, maximum, _) = action(engine, stack_object).ok()?;
    plan_with_choice_players(
        engine,
        stack_object,
        &players,
        maximum,
        |_| {},
        |player| subjects.push(player),
    )
    .ok()?;
    Some(subjects)
}

fn plan_with_choice_players(
    engine: &MagicEngine,
    stack_object: ObjectId,
    players: &[PlayerId],
    maximum: i64,
    mut record_player: impl FnMut(PlayerId),
    mut record_placement: impl FnMut(PlayerId),
) -> Result<Progress, EngineFault> {
    let maximum = usize::try_from(maximum).map_err(|_| EngineFault::ProgramEvaluation)?;
    let selections = engine
        .in_flight
        .as_ref()
        .map(|cursor| cursor.object_group_selections.as_slice())
        .unwrap_or_default();
    let mut selection_index = 0_usize;
    let mut requests = Vec::new();
    let mut counts = Vec::new();
    for player in players.iter().copied() {
        let mut candidates = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .to_vec();
        candidates.sort_unstable();
        let maximum_for_player = maximum.min(candidates.len());
        if maximum_for_player == 0 {
            counts.push((player, 0));
            continue;
        }
        let spec = ObjectGroupChoiceSpec {
            source: Some(stack_object),
            kind: ObjectGroupChoiceKind::CleanupDiscard,
            minimum: 0,
            maximum: u32::try_from(maximum_for_player)
                .map_err(|_| EngineFault::ProgramEvaluation)?,
            ordered: false,
            candidates,
        };
        let Some(selection) = selections.get(selection_index) else {
            return Ok(Progress::Choice { player, spec });
        };
        validate_selection(selection, &spec)?;
        record_player(player);
        selection_index = selection_index
            .checked_add(1)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        let selected = selection.objects.clone();
        counts.push((player, selected.len()));
        requests.extend(
            selected
                .into_iter()
                .map(|object| request(engine, object))
                .collect::<Result<Vec<_>, _>>()?,
        );
    }
    if selection_index != selections.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let batches = if requests.is_empty() {
        Vec::new()
    } else {
        vec![requests]
    };
    let preview = BoundaryPlan {
        before_zone_change_batches: batches.clone(),
        ..BoundaryPlan::default()
    };
    match super::discard_replacement::plan_with_placement_players(
        engine,
        preview,
        &mut record_placement,
    )? {
        super::discard_replacement::DiscardReplacementPlan::Choice {
            player,
            source,
            cards,
            ..
        } => Ok(Progress::DiscardPlacement {
            player,
            source,
            cards,
        }),
        super::discard_replacement::DiscardReplacementPlan::Complete(_) => {
            Ok(Progress::Complete { batches, counts })
        }
    }
}

fn validate_selection(
    selection: &super::in_flight::ObjectGroupSelection,
    spec: &ObjectGroupChoiceSpec,
) -> Result<(), EngineFault> {
    let unique = selection.objects.iter().copied().collect::<BTreeSet<_>>();
    let count =
        u32::try_from(selection.objects.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?;
    if !selection.choice.same_selection_domain(spec)
        || count < spec.minimum
        || count > spec.maximum
        || unique.len() != selection.objects.len()
        || selection
            .objects
            .iter()
            .any(|object| !spec.candidates.contains(object))
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

fn request(engine: &MagicEngine, object: ObjectId) -> Result<ZoneChangeRequest, EngineFault> {
    let owner = engine.owner(object).ok_or(EngineFault::SpellOwner)?;
    Ok(ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Graveyard, Some(owner)),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
    .with_reason(ZoneMoveReason::Discard(DiscardCause::Effect)))
}

fn action(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Result<(Vec<PlayerId>, i64, PlayerId), EngineFault> {
    let object = engine
        .state
        .objects()
        .get(stack_object)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let ObjectRole::Spell(spell) = &object.role else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let query = engine.rules_query();
    let ability = query
        .spell_ability(stack_object)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let (program, verification) = query
        .pack
        .verified_program(spell.program)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let parameters =
        super::resolve::spell_program_inputs(program, ability, &spell.choices, spell.controller)
            .ok_or(EngineFault::ProgramEvaluation)?;
    let effects = super::evaluator::evaluate_verified(
        &super::query::AbilityTargetQueries {
            observation: crate::game::query::TargetObservation::default(),
            query,
            ability: ability.id,
            groups: &ability.targets,
            choices: &spell.choices,
            source_controller: spell.controller,
            source: ObjectReference::Live(stack_object),
            variables: Some(&spell.choices.variables),
            settled: None,
        },
        query.pack.ruleset(),
        program,
        verification,
        parameters,
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    let [
        super::evaluator::ProgramEffect::CoreAction(
            super::evaluator::CoreActionEffect::EachPlayerMayDiscardUpToThenDamage {
                players,
                maximum,
                controller,
            },
        ),
    ] = effects.as_slice()
    else {
        return Err(EngineFault::ProgramEvaluation);
    };
    Ok((players.clone(), *maximum, *controller))
}

fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    player: PlayerId,
    spec: ObjectGroupChoiceSpec,
) -> MagicOutcome {
    let decision = ResolutionDecision {
        subject: InFlightSubject::ResolutionSpell(stack_object),
        player,
        stage: InFlightStage::ObjectGroupChoice {
            source: spec.source,
            kind: spec.kind,
            minimum: spec.minimum,
            maximum: spec.maximum,
            ordered: spec.ordered,
            candidates: spec.candidates,
        },
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: None,
        answers: ResolutionAnswers::default(),
    };
    let source = crate::state::RulesSource::Object(ObjectReference::Live(stack_object));
    let outcome = engine.commit_resolution_pause(
        meta,
        source,
        BoundaryPlan {
            before: vec![start_resolving(engine, stack_object)],
            ..BoundaryPlan::default()
        },
        decision,
    );
    if matches!(outcome, MagicOutcome::Committed(_)) {
        MagicOutcome::SuspendedObjectGroup(
            engine
                .pending_object_group_decision()
                .expect("stored discard choice projects"),
        )
    } else {
        outcome
    }
}

fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    player: PlayerId,
    spec: ObjectGroupChoiceSpec,
) -> MagicOutcome {
    let in_flight = match engine.in_flight.take() {
        Some(mut value) => {
            if let Err(error) = value.continue_object_group_choice(player, spec.clone()) {
                engine.in_flight = Some(value);
                return faulted(error);
            }
            value
        }
        None => match InFlightAction::for_object_group_choice(
            &engine.state,
            meta,
            player,
            InFlightSubject::ResolutionSpell(stack_object),
            spec,
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        },
    };
    engine.in_flight = Some(in_flight);
    MagicOutcome::SuspendedObjectGroup(
        engine
            .pending_object_group_decision()
            .expect("stored discard choice projects"),
    )
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    batches: Vec<Vec<ZoneChangeRequest>>,
    counts: Vec<(PlayerId, usize)>,
    maximum: i64,
) -> MagicOutcome {
    let mutations = if engine.in_flight.is_some() {
        Vec::new()
    } else {
        vec![start_resolving(engine, stack_object)]
    };
    let mut middle = Vec::new();
    let recipients = match damage_recipients(engine, counts, maximum) {
        Ok(recipients) => recipients,
        Err(error) => return faulted(error),
    };
    if !recipients.is_empty() {
        // Keep the completed discard selections while an optional damage
        // replacement is pending. Resuming that decision re-evaluates this
        // spell, so dropping the cursor here would ask every player to choose
        // their discards again.
        if let Some(outcome) = engine.resolve_planned_spell_damage(
            meta,
            stack_object,
            recipients,
            Vec::new(),
            &mut middle,
        ) {
            return outcome;
        }
    }
    engine.finish_instant_with_middle(
        meta,
        stack_object,
        InstantResolutionEffects {
            mutations,
            before_zone_change_batches: batches,
            ..InstantResolutionEffects::default()
        },
        middle,
    )
}

fn damage_recipients(
    engine: &MagicEngine,
    counts: Vec<(PlayerId, usize)>,
    maximum: i64,
) -> Result<Vec<DamageRecipient>, EngineFault> {
    let mut recipients = Vec::new();
    for (player, discarded) in counts {
        let discarded = i64::try_from(discarded).map_err(|_| EngineFault::ProgramEvaluation)?;
        let amount = maximum
            .checked_sub(discarded)
            .ok_or(EngineFault::ProgramEvaluation)?;
        if amount > 0 {
            recipients.extend(engine.damage_recipient(&TargetRef::Player(player), amount)?);
        }
    }
    Ok(recipients)
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    super::in_flight::resume_spell_object_group(engine, meta, command, current_choice)
}
