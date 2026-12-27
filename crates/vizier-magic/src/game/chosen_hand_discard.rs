//! A declared chooser selects cards from a player's hand for discard (CR 701.9a).
//! Choosing another player's cards grants a look at that hand. The affected
//! player uses the same continuation when choosing their own discard.

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ActionKind;

use super::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::resolve::{InstantResolutionEffects, start_resolving};
use super::triggers::{StackEffectCommit, commit_stack_ability_effects};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::state::{
    DiscardCause, MagicEventKind, ObjectReference, ObjectRole, RegionPlacement, RulesSource,
    SpellState, StackAbilityState, ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};

#[path = "chosen_hand_discard_group.rs"]
pub(super) mod group;

struct Action {
    players: Option<Vec<PlayerId>>,
    player: PlayerId,
    chooser: PlayerId,
    count: i64,
    look: bool,
    reveal: bool,
    filter: super::evaluator::HandDiscardFilter,
    optional: bool,
}

enum Progress {
    Choice {
        chooser: PlayerId,
        subject: PlayerId,
        spec: ObjectGroupChoiceSpec,
    },
    DiscardPlacement {
        player: PlayerId,
        source: ObjectId,
        cards: Vec<ObjectId>,
    },
    Complete(Vec<Vec<ZoneChangeRequest>>),
}

pub(super) fn is_spell(engine: &MagicEngine, stack_object: ObjectId) -> bool {
    let Some(object) = engine.state.objects().get(stack_object) else {
        return false;
    };
    let ObjectRole::Spell(spell) = &object.role else {
        return false;
    };
    engine
        .pack
        .catalog()
        .program(spell.program)
        .is_some_and(|program| {
            super::program_action::contains(
                &program.operations,
                ActionKind::TargetHandDiscardByChooser,
            ) || super::program_action::contains(
                &program.operations,
                ActionKind::RevealHandDiscardByChooser,
            ) || super::program_action::contains(
                &program.operations,
                ActionKind::RevealHandSpellDiscardByChooser,
            ) || super::program_action::contains(
                &program.operations,
                ActionKind::TargetHandOptionalNonlandDiscardByChooser,
            )
        })
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    spell: &SpellState,
    player: PlayerId,
    chooser: PlayerId,
    count: i64,
) -> MagicOutcome {
    if (chooser != spell.controller && chooser != player)
        || count < 0
        || !is_spell(engine, stack_object)
    {
        return faulted(EngineFault::ProgramEvaluation);
    }
    resolve_chosen_discard(engine, meta, stack_object)
}

pub(super) fn resolve_chosen_discard(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
) -> MagicOutcome {
    let Some(action) = action(engine, stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    match plan(engine, stack_object, &action) {
        Ok(Progress::Choice {
            chooser,
            subject,
            spec,
        }) => begin(
            engine,
            meta,
            InFlightSubject::ResolutionSpell(stack_object),
            chooser,
            subject,
            &spec,
            None,
        ),
        Ok(Progress::DiscardPlacement {
            player,
            source,
            cards,
        }) => super::discard_replacement::suspend(engine, meta, player, source, cards),
        Ok(Progress::Complete(batches)) => finish(
            engine,
            meta,
            stack_object,
            InFlightSubject::ResolutionSpell(stack_object),
            batches,
            None,
        ),
        Err(error) => faulted(error),
    }
}

pub(super) fn begin_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    effects: &[super::evaluator::ProgramEffect],
) -> Option<MagicOutcome> {
    if group::is_group(engine, object) {
        return Some(resume_ability(engine, meta, object));
    }
    let action = action_from_effects(effects)?;
    // A discarding player who chooses for themselves, or a targeted trigger's
    // discarding player, uses the private chosen-hand continuation.
    if !action.reveal
        && !action.optional
        && action.chooser != action.player
        && engine
            .rules_query()
            .resolution_ability(object)
            .and_then(|ability| engine.pack.catalog().ability(ability.definition))
            .is_none_or(|definition| {
                definition.resolution_sacrifice.is_some()
                    || definition.kind != vizier_content_magic::AbilityKind::Triggered
                    || definition.targets.is_empty()
            })
    {
        return None;
    }
    Some(resume_ability(engine, meta, object))
}

/// Continue a successful conditional sacrifice into a typed chosen discard.
/// The sacrifice itself is committed in the pause before the hand choice, so
/// replacement effects observe the required "if you do" ordering.
pub(super) fn begin_ability_after_sacrifice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    definition: &vizier_content_magic::AbilityDefinition,
    effects: &[super::evaluator::ProgramEffect],
    sacrifice: ZoneChangeRequest,
) -> Option<MagicOutcome> {
    definition.resolution_sacrifice.as_ref()?;
    let action = action_from_effects(effects)?;
    if action.count < 0 {
        return Some(faulted(EngineFault::ProgramEvaluation));
    }
    Some(match plan(engine, stack_object, &action) {
        Ok(Progress::Choice {
            chooser,
            subject,
            spec,
        }) => begin(
            engine,
            meta,
            InFlightSubject::ResolutionAbility(stack_object),
            chooser,
            subject,
            &spec,
            Some(sacrifice),
        ),
        Ok(Progress::DiscardPlacement {
            player,
            source,
            cards,
        }) => super::discard_replacement::suspend(engine, meta, player, source, cards),
        Ok(Progress::Complete(batches)) => finish(
            engine,
            meta,
            stack_object,
            InFlightSubject::ResolutionAbility(stack_object),
            batches,
            Some(sacrifice),
        ),
        Err(error) => faulted(error),
    })
}

pub(super) fn current_choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    match plan(engine, stack_object, &action(engine, stack_object)?).ok()? {
        Progress::Choice { chooser, spec, .. } => Some((chooser, spec)),
        Progress::DiscardPlacement { .. } | Progress::Complete(_) => None,
    }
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
            InFlightSubject::ResolutionSpell(object)
            | InFlightSubject::ResolutionAbility(object) => Some(object),
            _ => None,
        })?;
    let action = action(engine, stack_object)?;
    matches!(
        plan(engine, stack_object, &action),
        Ok(Progress::Complete(_))
    )
    .then(|| engine.in_flight.take())
    .flatten()
}

/// Reads the spell's own typed action back out of its program and stack
/// choices, so a restored cursor is checked against the same specification.
fn action(engine: &MagicEngine, stack_object: ObjectId) -> Option<Action> {
    if let Some(action) = group::action(engine, stack_object) {
        return Some(action);
    }
    let object = engine.state.objects().get(stack_object)?;
    let effects = match &object.role {
        ObjectRole::Spell(spell) => spell_effects(engine, stack_object, spell)?,
        ObjectRole::StackAbility(ability) => ability_effects(engine, ability)?,
        _ => return None,
    };
    action_from_effects(&effects)
}

fn spell_effects(
    engine: &MagicEngine,
    stack_object: ObjectId,
    spell: &SpellState,
) -> Option<Vec<super::evaluator::ProgramEffect>> {
    let query = engine.rules_query();
    let ability = query.spell_ability(stack_object)?;
    let (program, verification) = query.pack.verified_program(spell.program)?;
    let parameters =
        super::resolve::spell_program_inputs(program, ability, &spell.choices, spell.controller)?;
    let mode_targets = ability.mode_choice.as_ref().and_then(|choice| {
        spell.choices.modes.first().and_then(|selected| {
            choice
                .modes
                .iter()
                .find(|mode| mode.ordinal == selected.0)
                .map(|mode| mode.targets.as_slice())
        })
    });
    super::evaluator::evaluate_verified(
        &super::query::AbilityTargetQueries {
            observation: crate::game::query::TargetObservation::default(),
            query,
            ability: ability.id,
            groups: mode_targets.unwrap_or(&ability.targets),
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
    .ok()
}

fn ability_effects(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Option<Vec<super::evaluator::ProgramEffect>> {
    let definition = engine.pack.catalog().ability(ability.definition)?;
    super::triggers::conditional_stack_effects(
        engine,
        ability,
        definition,
        true,
        None,
        &crate::state::StackChoices::default(),
    )
    .ok()
}

fn action_from_effects(effects: &[super::evaluator::ProgramEffect]) -> Option<Action> {
    let [
        super::evaluator::ProgramEffect::CoreAction(
            super::evaluator::CoreActionEffect::TargetHandDiscardByChooser {
                player,
                chooser,
                count,
                look,
                reveal,
                filter,
                optional,
            },
        ),
        ..,
    ] = effects
    else {
        return None;
    };
    if effects.len() != 1 && !*reveal {
        return None;
    }
    Some(Action {
        players: None,
        player: *player,
        chooser: *chooser,
        count: *count,
        look: *look,
        reveal: *reveal,
        filter: *filter,
        optional: *optional,
    })
}

fn plan(
    engine: &MagicEngine,
    stack_object: ObjectId,
    action: &Action,
) -> Result<Progress, EngineFault> {
    group::plan(engine, stack_object, action)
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

fn observe_hand(
    engine: &MagicEngine,
    stack_object: ObjectId,
    action: &Action,
    chooser: PlayerId,
    subject: PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if action.reveal {
        return super::hand_discard_filter::reveal(engine, stack_object, subject);
    }
    if action.look || chooser != subject {
        let source = RulesSource::Object(ObjectReference::Live(stack_object));
        return Ok(
            super::knowledge::inspected_hand_mutation(engine, &source, chooser, subject)?
                .into_iter()
                .collect(),
        );
    }
    Ok(Vec::new())
}

fn observe_unstaged_hand(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if engine.in_flight.is_none()
        && let Some(action) = action(engine, stack_object)
    {
        return observe_hand(engine, stack_object, &action, action.chooser, action.player);
    }
    Ok(Vec::new())
}

/// Make any required hand disclosure before asking for the cards.
fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    resolution: InFlightSubject,
    chooser: PlayerId,
    subject: PlayerId,
    spec: &ObjectGroupChoiceSpec,
    sacrifice: Option<ZoneChangeRequest>,
) -> MagicOutcome {
    let (InFlightSubject::ResolutionSpell(stack_object)
    | InFlightSubject::ResolutionAbility(stack_object)) = resolution
    else {
        unreachable!("chosen discard owns only stack resolution subjects");
    };
    if group::is_group(engine, stack_object)
        && let Some(cursor) = engine.in_flight.as_mut()
    {
        if let Err(error) = cursor.continue_object_group_choice(chooser, spec.clone()) {
            return faulted(error);
        }
        return MagicOutcome::SuspendedObjectGroup(
            engine
                .pending_object_group_decision()
                .expect("retained hand choice projects"),
        );
    }
    let source = RulesSource::Object(ObjectReference::Live(stack_object));
    let mut before = vec![start_resolving(engine, stack_object)];
    if let Some(action) = action(engine, stack_object) {
        match observe_hand(engine, stack_object, &action, chooser, subject) {
            Ok(mutations) => before.extend(mutations),
            Err(error) => return faulted(error),
        }
    }
    let decision = ResolutionDecision {
        subject: resolution,
        player: chooser,
        stage: InFlightStage::ObjectGroupChoice {
            source: spec.source,
            kind: spec.kind,
            minimum: spec.minimum,
            maximum: spec.maximum,
            ordered: spec.ordered,
            candidates: spec.candidates.clone(),
        },
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: None,
        answers: ResolutionAnswers::default(),
    };
    let outcome = engine.commit_resolution_pause(
        meta,
        source,
        BoundaryPlan {
            before,
            middle_zone_change_batches: sacrifice
                .into_iter()
                .map(|request| vec![request])
                .collect(),
            ..BoundaryPlan::default()
        },
        decision,
    );
    if matches!(resolution, InFlightSubject::ResolutionSpell(_))
        && matches!(outcome, MagicOutcome::Committed(_))
    {
        MagicOutcome::SuspendedObjectGroup(
            engine
                .pending_object_group_decision()
                .expect("stored hand-discard choice projects"),
        )
    } else {
        outcome
    }
}

fn ability_commit(
    mutations: Vec<MagicEventKind>,
    batches: Vec<Vec<ZoneChangeRequest>>,
    sacrifice: Option<ZoneChangeRequest>,
) -> StackEffectCommit {
    StackEffectCommit {
        reveal_grants: Vec::new(),
        finalize: true,
        source_plan: super::payment::ManaSourcePaymentPlan::default(),
        payment_change: Vec::new(),
        mutations,
        after: Vec::new(),
        damage: super::prevention::DamageResolution::Complete {
            damage: None,
            mutations: Vec::new(),
        },
        draws: Vec::new(),
        random_discards: Vec::new(),
        requests: batches.into_iter().flatten().collect(),
        payment_zone_changes: sacrifice.into_iter().collect(),
        conditional_zone_moves: Vec::new(),
        library_edits: Vec::new(),
    }
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    resolution: InFlightSubject,
    batches: Vec<Vec<ZoneChangeRequest>>,
    sacrifice: Option<ZoneChangeRequest>,
) -> MagicOutcome {
    match resolution {
        InFlightSubject::ResolutionSpell(_) => {
            let mut mutations = if engine.in_flight.is_some() {
                Vec::new()
            } else {
                vec![start_resolving(engine, stack_object)]
            };
            match observe_unstaged_hand(engine, stack_object) {
                Ok(observations) => mutations.extend(observations),
                Err(error) => return faulted(error),
            }
            if super::chosen_object_sequence::has_choice_tail(engine, stack_object) {
                let Some(ObjectRole::Spell(spell)) = engine
                    .state
                    .objects()
                    .get(stack_object)
                    .map(|object| &object.role)
                else {
                    return faulted(EngineFault::StackObject);
                };
                let spell = spell.clone();
                return super::chosen_object_sequence::finish_prefix(
                    engine,
                    meta,
                    stack_object,
                    &spell,
                    BoundaryPlan {
                        before: mutations,
                        before_zone_change_batches: batches,
                        ..BoundaryPlan::default()
                    },
                );
            }
            if super::resolution_evaluation::has_hand_discard_tail(engine, stack_object) {
                return super::resolution_evaluation::begin_after_hand_discard(
                    engine,
                    meta,
                    stack_object,
                    BoundaryPlan {
                        before: mutations,
                        before_zone_change_batches: batches,
                        ..BoundaryPlan::default()
                    },
                );
            }
            engine.finish_instant(
                meta,
                stack_object,
                InstantResolutionEffects {
                    mutations,
                    before_zone_change_batches: batches,
                    ..InstantResolutionEffects::default()
                },
            )
        }
        InFlightSubject::ResolutionAbility(_) => {
            let mutations = match observe_unstaged_hand(engine, stack_object) {
                Ok(observations) => observations,
                Err(error) => return faulted(error),
            };
            commit_stack_ability_effects(
                engine,
                meta,
                stack_object,
                ability_commit(mutations, batches, sacrifice),
            )
        }
        _ => unreachable!("chosen discard owns only stack resolution subjects"),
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
    let key = engine.resume_key(meta, &command);
    let Some(stored) = engine.idempotency.get(&key).cloned() else {
        return rejected(CommandRejection::NoPendingCommand);
    };
    if stored.has_resume(meta, &command) {
        return stored.outcome;
    }
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(in_flight) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let (InFlightSubject::ResolutionSpell(stack_object)
    | InFlightSubject::ResolutionAbility(stack_object)) = in_flight.subject
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let Some((player, expected)) = current_choice(engine, stack_object) else {
        return rejected(CommandRejection::IllegalObjectDecision);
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
        || player != meta.player
        || in_flight.decision_player != meta.player
        || in_flight.decision != decision_id
        || in_flight.decision_revision != decision_revision
        || in_flight.validate_fence_in(engine).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let (Ok(minimum), Ok(maximum)) = (
        usize::try_from(expected.minimum),
        usize::try_from(expected.maximum),
    ) else {
        return faulted(EngineFault::InvalidInFlightChoices);
    };
    if !vizier_engine::search_selection::can_finish(&expected.candidates, objects, minimum, maximum)
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine
        .in_flight
        .take()
        .expect("validated hand-discard choice");
    if let Err(error) = cursor.select_object_group(objects.clone()) {
        engine.in_flight = Some(cursor);
        return faulted(error);
    }
    let resolution = cursor.subject;
    engine.in_flight = Some(cursor);
    let outcome = match resolution {
        InFlightSubject::ResolutionAbility(object) => resume_ability(engine, meta, object),
        // A concession already committed the departure and rebound this
        // choice. Resume the resolving spell without replaying the loss.
        InFlightSubject::ResolutionSpell(object)
            if matches!(stored.command, MagicCommand::Concede)
                && group::is_group(engine, object) =>
        {
            engine.resolve_top(stored.meta, object)
        }
        InFlightSubject::ResolutionSpell(_) => engine.execute(stored.meta, &stored.command),
        _ => unreachable!("validated hand-discard choices have a resolution subject"),
    };
    engine.record_resumed_outcome(key, meta, command, outcome)
}

fn resume_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    let Some(action) = action(engine, object) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    match plan(engine, object, &action) {
        Ok(Progress::DiscardPlacement {
            player,
            source,
            cards,
        }) => super::discard_replacement::suspend(engine, meta, player, source, cards),
        Ok(Progress::Complete(batches)) => finish(
            engine,
            meta,
            object,
            InFlightSubject::ResolutionAbility(object),
            batches,
            None,
        ),
        Ok(Progress::Choice {
            chooser,
            subject,
            spec,
        }) => begin(
            engine,
            meta,
            InFlightSubject::ResolutionAbility(object),
            chooser,
            subject,
            &spec,
            None,
        ),
        Err(error) => faulted(error),
    }
}

pub(super) fn resume_discard_placement(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
) -> Option<MagicOutcome> {
    let object = engine.in_flight.as_ref().and_then(|cursor| {
        matches!(cursor.stage, InFlightStage::DiscardPlacementChoice { .. })
            .then_some(cursor.subject)
            .and_then(|subject| match subject {
                InFlightSubject::ResolutionAbility(object) => Some(object),
                _ => None,
            })
    })?;
    Some(resume_ability(engine, meta, object))
}
