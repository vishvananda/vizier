//! Entry object selections: devour sacrifices and amplify hand reveals.
//! The historical `EntryDevour` wire layout also carries amplify answers; typed
//! replacement programs determine each choice, without storing a second rule.
use super::entry_integer::{operand::EntryOperandRef, visit};
use crate::cardpack::EntryTake;
use crate::game::command::{InitialPlan, faulted, rejected};
use crate::game::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec,
};
use crate::game::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::state::{
    CauseRef, CopyState, DesignationState, DevourEntry, EntryDevourInstruction, EvaluationRequest,
    GameInt, ObjectReference, ProgramEvaluation, ResolutionMutation, TargetRef, ZoneChangeRequest,
    ZoneKind,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::{AbilityDefId, DevourQuality, EntryExiledCards};
use vizier_core::{ObjectId, PlayerId};
#[path = "devour_sacrifices.rs"]
pub(in crate::game) mod sacrifices;

#[derive(Clone)]
struct Choice {
    entrant: ObjectId,
    prospective: bool,
    player: PlayerId,
    take: EntryTake,
    subtypes: Vec<vizier_content_magic::SubtypeId>,
}

#[path = "amplify_entry.rs"]
mod amplify;

#[path = "devour_creation.rs"]
mod creation;

/// Devour and exile abilities in printed order, then amplify abilities.
fn instances(engine: &MagicEngine, abilities: &[AbilityDefId]) -> Vec<EntryTake> {
    engine
        .pack
        .entry_takes(abilities)
        .into_iter()
        .chain(
            engine
                .pack
                .amplify_multipliers(abilities)
                .into_iter()
                .map(|multiplier| EntryTake::Amplify { multiplier }),
        )
        .collect()
}

fn spell_abilities(
    engine: &MagicEngine,
    object: ObjectId,
    copy: Option<&CopyState>,
) -> Option<Vec<AbilityDefId>> {
    let definition = engine.card_definition(object)?;
    Some(copy.map_or_else(
        || crate::game::modal_dfc_entry::abilities_for_entry(engine, object, definition),
        |copy| copy.copiable.abilities.to_vec(),
    ))
}

pub(in crate::game) fn applicable(
    engine: &MagicEngine,
    object: ObjectId,
    copy: Option<&CopyState>,
) -> bool {
    spell_abilities(engine, object, copy)
        .is_some_and(|abilities| !instances(engine, &abilities).is_empty())
}

fn choices(engine: &MagicEngine, entry: &DevourEntry) -> Result<Vec<Choice>, EngineFault> {
    let mut result = Vec::new();
    match entry {
        DevourEntry::Spell {
            object,
            controller,
            copy,
            ..
        } => {
            let abilities = spell_abilities(engine, *object, copy.as_deref())
                .ok_or(EngineFault::SpellDefinition)?;
            result.extend(
                instances(engine, &abilities)
                    .into_iter()
                    .map(|take| Choice {
                        entrant: *object,
                        prospective: false,
                        player: *controller,
                        take,
                        subtypes: amplify::subtypes(engine, *object, copy.as_deref()),
                    }),
            );
        }
        DevourEntry::Effects { mutations, .. } => {
            super::entry_integer::inspect(mutations, &mut |operand| {
                if let Some((player, abilities)) = operand.entry(engine) {
                    let subtypes = amplify::operand_subtypes(engine, &operand);
                    result.extend(
                        instances(engine, &abilities)
                            .into_iter()
                            .map(|take| Choice {
                                entrant: operand.object(),
                                prospective: matches!(operand, EntryOperandRef::Created(_)),
                                player,
                                take,
                                subtypes: subtypes.clone(),
                            }),
                    );
                }
                Ok(())
            })?;
        }
    }
    Ok(result)
}

fn has_quality(engine: &MagicEngine, object: ObjectId, quality: DevourQuality) -> bool {
    let has = |kind| {
        engine
            .rules_query()
            .object_has_permanent_type(object, kind)
            .unwrap_or(false)
    };
    let kind = match quality {
        DevourQuality::Permanent => return true,
        DevourQuality::CreatureOrPlaneswalker => {
            return has(vizier_content_magic::PermanentType::Creature)
                || has(vizier_content_magic::PermanentType::Planeswalker);
        }
        DevourQuality::Creature => vizier_content_magic::PermanentType::Creature,
        DevourQuality::Artifact => vizier_content_magic::PermanentType::Artifact,
        DevourQuality::Land => vizier_content_magic::PermanentType::Land,
        DevourQuality::Food => {
            let Some(food) = engine.pack.catalog().registries.subtypes.id_for("Food") else {
                return false;
            };
            return engine
                .current_characteristics(object)
                .is_ok_and(|current| current.type_line.subtypes.contains(&food));
        }
    };
    has(kind)
}

/// The cards of the player's graveyard that an entry exile may name. A card
/// that enters at the same time cannot be chosen (rule 614.13a).
fn exilable(
    engine: &MagicEngine,
    player: PlayerId,
    cards: EntryExiledCards,
    used: &BTreeSet<ObjectId>,
) -> Vec<ObjectId> {
    let types = &engine.pack.catalog().registries.card_types;
    let wanted = match cards {
        EntryExiledCards::Creature => [types.id_for("Creature"), None],
        EntryExiledCards::InstantOrSorcery => [types.id_for("Instant"), types.id_for("Sorcery")],
    };
    let mut candidates = engine
        .objects_in(engine.location(ZoneKind::Graveyard, Some(player)))
        .iter()
        .copied()
        .filter(|card| !used.contains(card))
        .filter(|card| {
            engine.current_characteristics(*card).is_ok_and(|current| {
                wanted
                    .iter()
                    .flatten()
                    .any(|kind| current.type_line.card_types.contains(kind))
            })
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    candidates
}

fn offered(
    engine: &MagicEngine,
    choice: &Choice,
    used: &BTreeSet<ObjectId>,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    let quality = match choice.take {
        EntryTake::Amplify { .. } => return amplify::offered(engine, choice),
        EntryTake::Exile { cards, one } => {
            let candidates = exilable(engine, choice.player, cards, used);
            let found =
                u32::try_from(candidates.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
            return Ok(ObjectGroupChoiceSpec {
                source: Some(choice.entrant),
                kind: ObjectGroupChoiceKind::CostPayment,
                // "Exile a card" takes one when there is one (rule 609.3).
                minimum: if one { found.min(1) } else { 0 },
                maximum: if one { found.min(1) } else { found },
                ordered: false,
                candidates,
            });
        }
        EntryTake::Devour { quality, .. } => quality,
    };
    let mut candidates = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            !used.contains(object) && engine.controller(*object) == Some(choice.player)
        })
        .filter(|object| has_quality(engine, *object, quality))
        .filter(|object| {
            crate::game::sacrifice::request(engine.rules_query(), &TargetRef::Object(*object))
                .is_ok_and(|request| request.is_some())
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    let maximum = u32::try_from(candidates.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
    Ok(ObjectGroupChoiceSpec {
        source: Some(choice.entrant),
        kind: ObjectGroupChoiceKind::SacrificePermanents,
        minimum: 0,
        maximum,
        ordered: false,
        candidates,
    })
}

pub(in crate::game) fn current(
    engine: &MagicEngine,
    resolver: ObjectId,
    request: &EntryDevourInstruction,
) -> Result<Option<(PlayerId, ObjectGroupChoiceSpec)>, EngineFault> {
    next(engine, request).map(|next| {
        next.map(|(choice, mut offer)| {
            if choice.prospective {
                // The entrant's identity is reserved until its entry choices finish.
                // Bind the decision to the resolving object that creates it.
                offer.source = Some(resolver);
            }
            (choice.player, offer)
        })
    })
}

fn next(
    engine: &MagicEngine,
    request: &EntryDevourInstruction,
) -> Result<Option<(Choice, ObjectGroupChoiceSpec)>, EngineFault> {
    let choices = choices(engine, &request.entry)?;
    if request.answers.len() > choices.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    // No entry takes a card that enters at the same time (rule 614.13a), and
    // no object is taken twice (rule 614.13b).
    let mut used = choices
        .iter()
        .map(|choice| choice.entrant)
        .collect::<BTreeSet<_>>();
    for (choice, answer) in choices.iter().zip(&request.answers) {
        let expected = offered(engine, choice, &used)?;
        let policy = vizier_engine::mode_selection::SelectionPolicy {
            minimum: expected.minimum,
            maximum: expected.maximum,
            allow_repetition: false,
        };
        if !policy.accepts(&expected.candidates, answer)
            || (!matches!(choice.take, EntryTake::Amplify { .. })
                && answer.iter().any(|object| !used.insert(*object)))
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    }
    choices
        .into_iter()
        .nth(request.answers.len())
        .map(|choice| offered(engine, &choice, &used).map(|offered| (choice, offered)))
        .transpose()
}

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .is_some_and(|evaluation| {
            matches!(
                evaluation.requests.front(),
                Some(EvaluationRequest::EntryDevour(_))
            )
        })
}

pub(in crate::game) fn prospective_pending(cursor: &InFlightAction) -> bool {
    matches!(
        instruction(cursor),
        Some(EntryDevourInstruction {
            entry: DevourEntry::Effects { .. },
            ..
        })
    ) && matches!(&cursor.stage, InFlightStage::ObjectGroupChoice { source, .. }
        if *source == cursor.subject.object_opt())
}

pub(in crate::game) fn validate_instruction(
    engine: &MagicEngine,
    request: &EntryDevourInstruction,
) -> Result<(), EngineFault> {
    match &request.entry {
        DevourEntry::Spell {
            object, controller, ..
        } => {
            let Some(state) = engine.state.objects().get(*object) else {
                return Err(EngineFault::InvalidInFlightCursor);
            };
            if !matches!(&state.role, crate::state::ObjectRole::Spell(spell) if spell.controller == *controller)
                || crate::game::face_down_cast::is_face_down(engine, *object)
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
        }
        DevourEntry::Effects {
            match_id,
            mutations,
            ..
        } => {
            if *match_id != engine.state.header.match_id
                || mutations.is_empty()
                || mutations.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
        }
    }
    next(engine, request)?;
    Ok(())
}

pub(in crate::game) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<(), EngineFault> {
    let request = instruction(cursor).ok_or(EngineFault::InvalidInFlightCursor)?;
    validate_instruction(engine, request)?;
    public::validate_history(engine, cursor)?;
    let (player, expected) = current(engine, cursor.subject.object(), request)?
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let InFlightStage::ObjectGroupChoice {
        source,
        kind,
        minimum,
        maximum,
        ordered,
        candidates,
    } = &cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let actual = ObjectGroupChoiceSpec {
        source: *source,
        kind: *kind,
        minimum: *minimum,
        maximum: *maximum,
        ordered: *ordered,
        candidates: candidates.clone(),
    };
    if player != cursor.decision_player
        || actual != expected
        || cursor.object_group_selections.len() != request.answers.len()
        || cursor
            .object_group_selections
            .iter()
            .zip(&request.answers)
            .any(|(selection, answer)| selection.objects != *answer)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

fn instruction(cursor: &InFlightAction) -> Option<&EntryDevourInstruction> {
    let EvaluationRequest::EntryDevour(request) = cursor.evaluation.as_ref()?.requests.front()?
    else {
        return None;
    };
    Some(request)
}

pub(in crate::game) fn begin_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    controller: PlayerId,
    copy: Option<CopyState>,
    designations: Vec<DesignationState>,
) -> MagicOutcome {
    let mut evaluation = match spell_evaluation(engine, object, copy.as_ref()) {
        Ok(evaluation) => evaluation,
        Err(error) => return faulted(error),
    };
    let request = EntryDevourInstruction {
        entry: DevourEntry::Spell {
            object,
            controller,
            copy: copy.map(Box::new),
            designations,
        },
        answers: Vec::new(),
    };
    evaluation
        .requests
        .push_back(EvaluationRequest::EntryDevour(request.clone()));
    open_spell(engine, meta, evaluation, &request)
}

fn open_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    evaluation: ProgramEvaluation,
    request: &EntryDevourInstruction,
) -> MagicOutcome {
    let DevourEntry::Spell { object, .. } = request.entry else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Ok(Some((player, choice))) = current(engine, object, request) else {
        return faulted(EngineFault::InvalidInFlightChoices);
    };
    let mut cursor = match InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        player,
        InFlightSubject::ResolutionSpell(object),
        choice,
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    MagicOutcome::SuspendedObjectGroup(
        engine
            .pending_object_group_decision()
            .expect("devour projects"),
    )
}

/// An entrant that runs an operation before it enters.
type Operator = (ObjectId, PlayerId, Vec<AbilityDefId>);

fn operators(engine: &MagicEngine, entry: &DevourEntry) -> Result<Vec<Operator>, EngineFault> {
    let mut result = Vec::new();
    if let DevourEntry::Effects { mutations, .. } = entry {
        super::entry_integer::inspect(mutations, &mut |operand| {
            if let Some((player, abilities)) = operand.entry(engine)
                && (engine
                    .pack
                    .entry_operation_programs(&abilities)
                    .next()
                    .is_some()
                    || !engine.pack.entry_results(&abilities).is_empty())
            {
                result.push((operand.object(), player, abilities));
            }
            Ok(())
        })?;
    }
    Ok(result)
}

pub(super) fn freeze_initial(
    engine: &MagicEngine,
    initial: InitialPlan,
    complete: bool,
) -> Result<Result<InitialPlan, EntryDevourInstruction>, EngineFault> {
    let InitialPlan {
        mutations,
        lifelink,
        mana_activations,
    } = initial;
    let mut request = EntryDevourInstruction {
        entry: DevourEntry::Effects {
            complete,
            match_id: engine.state.header.match_id,
            mutations,
        },
        answers: Vec::new(),
    };
    if choices(engine, &request.entry)?.is_empty() && operators(engine, &request.entry)?.is_empty()
    {
        let DevourEntry::Effects { mutations, .. } = request.entry else {
            unreachable!("effect entry is retained without a devour choice");
        };
        return Ok(Ok(InitialPlan {
            mutations,
            lifelink,
            mana_activations,
        }));
    }
    if !mana_activations.is_empty() {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    if let DevourEntry::Effects { mutations, .. } = &mut request.entry {
        for mutation in mutations.iter_mut() {
            if let ResolutionMutation::Events(events) = mutation {
                events.retain(|event| {
                    !matches!(
                        event,
                        crate::state::MagicEventKind::StackResolvingChanged {
                            before: None,
                            after: Some(_),
                            ..
                        }
                    )
                });
            }
        }
        mutations.retain(
            |mutation| !matches!(mutation, ResolutionMutation::Events(events) if events.is_empty()),
        );
    }
    Ok(Err(request))
}

pub(super) fn step(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &EntryDevourInstruction,
) -> Result<super::Step, EngineFault> {
    validate_instruction(engine, request)?;
    if let Some((player, choice)) = current(engine, object, request)? {
        let prefix = super::resolution_prefix(engine, object);
        let (state, initial, events) = super::stage_prepared(engine, object, cause, prefix)?;
        return Ok(super::Step {
            state,
            initial,
            events,
            decision: Some((
                player,
                InFlightStage::ObjectGroupChoice {
                    source: choice.source,
                    kind: choice.kind,
                    minimum: choice.minimum,
                    maximum: choice.maximum,
                    ordered: choice.ordered,
                    candidates: choice.candidates,
                },
            )),
            pending: None,
            complete: false,
            work_required: None,
        });
    }
    let DevourEntry::Effects {
        complete,
        mutations,
        ..
    } = &request.entry
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let (mut counters, sacrifices, reveals, devoured) = payments(engine, request)?;
    // Each entrant's operations read what the ones before it did.
    let mut results = Vec::new();
    let mut view = None::<MagicEngine>;
    for (entrant, player, abilities) in operators(engine, &request.entry)? {
        let current = view.as_ref().unwrap_or(engine);
        let found = crate::game::entry_results::run(current, entrant, player, &abilities)?;
        let total = counters.entry(entrant).or_insert(GameInt::ZERO);
        *total = total
            .checked_add(found.counters)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if !found.changes.is_empty() {
            view = Some(crate::game::entry_results::after(
                current,
                entrant,
                &found.changes,
            )?);
            results.extend(found.changes);
        }
    }
    let mut mutations = mutations.clone();
    visit(&mut mutations, &mut |mut operand| {
        if let Some(&count) = devoured.get(&operand.object()) {
            crate::game::devour_count::record(engine, count, operand.designations());
        }
        if let Some(&count) = counters.get(&operand.object()) {
            operand.add_counters(count)?;
        }
        Ok(())
    })?;
    creation::after_sacrifices(engine, object, cause, &sacrifices, &mut mutations)?;
    for card in reveals.into_iter().rev() {
        mutations.insert(0, ResolutionMutation::Reveal(card));
    }
    let mut operations = Vec::new();
    for (entrant, player, abilities) in operators(engine, &request.entry)? {
        operations.extend(crate::game::entry_operations::mutations(
            engine, object, entrant, player, &abilities,
        )?);
    }
    operations.extend(results);
    mutations.splice(0..0, operations);
    if !sacrifices.is_empty() {
        mutations.insert(0, ResolutionMutation::ZoneChanges(sacrifices));
    }
    let initial = InitialPlan {
        lifelink: Vec::new(),
        mutations,
        mana_activations: Vec::new(),
    };
    let (state, events) = engine.preview_initial_mutations(
        &engine.state,
        crate::state::RulesSource::Object(ObjectReference::Live(object)),
        cause,
        initial.mutations.clone(),
    )?;
    evaluation.requests.pop_front();
    evaluation.entry_copy_answers.clear();
    Ok(super::Step {
        state,
        initial,
        events,
        decision: None,
        pending: None,
        complete: *complete,
        work_required: None,
    })
}

type EntryPayments = (
    BTreeMap<ObjectId, GameInt>,
    Vec<ZoneChangeRequest>,
    Vec<ObjectId>,
    // What each entrant devoured.
    BTreeMap<ObjectId, i64>,
);

fn payments(
    engine: &MagicEngine,
    request: &EntryDevourInstruction,
) -> Result<EntryPayments, EngineFault> {
    next(engine, request)?;
    let mut counters = BTreeMap::<ObjectId, GameInt>::new();
    // Sacrifices and exiles, which move before the permanent enters.
    let mut moves = Vec::new();
    let mut reveals = Vec::new();
    let mut devoured = BTreeMap::<ObjectId, i64>::new();
    for (choice, answer) in choices(engine, &request.entry)?
        .iter()
        .zip(&request.answers)
    {
        let chosen = i64::try_from(answer.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
        let multiplier = match choice.take {
            EntryTake::Devour { multiplier, .. } => multiplier.map_or(chosen, i64::from),
            EntryTake::Amplify { multiplier } => i64::from(multiplier),
            EntryTake::Exile { .. } => {
                moves.extend(crate::game::permanent_resolution::entry_exile_moves(
                    engine,
                    choice.entrant,
                    answer.iter().copied(),
                ));
                continue;
            }
        };
        let count = GameInt::new(
            chosen
                .checked_mul(multiplier)
                .ok_or(EngineFault::ProgramEvaluation)?,
        );
        let total = counters.entry(choice.entrant).or_insert(GameInt::ZERO);
        *total = total
            .checked_add(count)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if let EntryTake::Devour { quality, .. } = choice.take {
            *devoured.entry(choice.entrant).or_default() += chosen;
            moves.extend(sacrifices::requests(
                engine,
                choice.player,
                quality,
                answer,
            )?);
        } else {
            reveals.extend(answer.iter().copied());
        }
    }
    Ok((counters, moves, reveals, devoured))
}

pub(in crate::game) fn handles(engine: &MagicEngine, command: &MagicCommand) -> bool {
    pending(engine) && matches!(command, MagicCommand::ChooseObjectGroup { .. })
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(mut cursor) = engine.in_flight.clone() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        ref objects,
    } = command
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    if !cursor.matches_resume_meta(meta)
        || cursor.decision_player != meta.player
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || cursor.validate_fence_in(engine).is_err()
        || validate(engine, &cursor).is_err()
        || cursor.select_object_group(objects.clone()).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(EvaluationRequest::EntryDevour(request)) = evaluation.requests.front_mut() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    request.answers.push(objects.clone());
    let next = match current(engine, cursor.subject.object(), request) {
        Ok(next) => next,
        Err(error) => return faulted(error),
    };
    let previous = engine.in_flight.clone();
    let outcome = if let Some((player, choice)) = next {
        if let Err(error) = cursor.continue_object_group_choice(player, choice) {
            return faulted(error);
        }
        cursor.evaluation = Some(evaluation);
        cursor.refresh_hash();
        engine.in_flight = Some(cursor);
        MagicOutcome::SuspendedObjectGroup(
            engine
                .pending_object_group_decision()
                .expect("devour projects"),
        )
    } else if let DevourEntry::Spell {
        object,
        controller,
        copy,
        designations,
    } = request.entry.clone()
    {
        let (counters, sacrificed, revealed, devoured) = match payments(engine, request) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        let mut entry = crate::game::permanent_resolution::EntryExileResolution {
            sacrificed,
            revealed,
            devoured: devoured.get(&object).copied().unwrap_or_default(),
            ..Default::default()
        };
        if let Some(count) = counters.get(&object) {
            entry
                .counters
                .insert(crate::game::PLUS_ONE_PLUS_ONE_COUNTER, *count);
        }
        engine.in_flight = None;
        engine.commit_permanent_entry_with_exile(
            meta,
            object,
            controller,
            designations,
            copy.map(|copy| *copy),
            entry,
        )
    } else {
        cursor.evaluation = Some(evaluation.clone());
        cursor.refresh_hash();
        engine.in_flight = Some(cursor.clone());
        super::run(
            engine,
            cursor.meta,
            cursor.subject.object(),
            evaluation,
            None,
        )
    };
    if outcome.refused() {
        engine.in_flight = previous;
        return outcome;
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}

#[cfg(test)]
#[path = "amplify_tests.rs"]
pub(crate) mod amplify_tests;

#[cfg(test)]
#[path = "devour_tests.rs"]
pub(crate) mod tests;

fn spell_evaluation(
    engine: &MagicEngine,
    object: ObjectId,
    copy: Option<&CopyState>,
) -> Result<ProgramEvaluation, EngineFault> {
    let abilities = spell_abilities(engine, object, copy).ok_or(EngineFault::SpellDefinition)?;
    let program_id = abilities
        .iter()
        .find_map(|id| {
            let ability = engine.pack.catalog().ability(*id)?;
            let program = ability.programs.replacement?;
            matches!(
                engine.pack.catalog().program(program).and_then(|program| {
                    vizier_content_magic::decode_static_operation(program).ok()
                }),
                Some(
                    vizier_content_magic::StaticOperation::Devour { .. }
                        | vizier_content_magic::StaticOperation::DevourPerDevoured
                        | vizier_content_magic::StaticOperation::EntersExilingCards { .. }
                        | vizier_content_magic::StaticOperation::Amplify { .. }
                )
            )
            .then_some(program)
        })
        .ok_or(EngineFault::AbilityProgram)?;
    let (program, report) = engine
        .pack
        .verified_program(program_id)
        .ok_or(EngineFault::AbilityProgram)?;
    Ok(ProgramEvaluation {
        caller: None,
        program: program_id,
        splice_ordinal: None,
        mode_ordinal: None,
        completed_mode_credit: 0,
        clash_replenished_work: 0,
        completed_vote: None,
        entry_copy_answers: Vec::new(),
        awaits_discard_placement: false,
        continuation: crate::state::EvaluationContinuation::new(
            program,
            vec![crate::state::EvaluationValue::Target(TargetRef::Object(
                object,
            ))],
            report.register_count,
            report.worst_case_work,
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?,
        requests: std::collections::VecDeque::new(),
    })
}

#[path = "devour_public.rs"]
pub(in crate::game) mod public;
