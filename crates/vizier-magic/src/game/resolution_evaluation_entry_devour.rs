//! Entry object selections: devour sacrifices and amplify hand reveals.
//! The historical `EntryDevour` wire layout also carries amplify answers; typed
//! replacement programs determine each choice, without storing a second rule.
use super::entry_integer::{operand::EntryOperandRef, visit};
use crate::cardpack::EntryTake;
use crate::game::command::{InitialPlan, faulted, rejected};
use crate::game::evaluator::EvaluationContinuationExt as _;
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
use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, DevourQuality, EntryExiledCards, EntryProducer, EntryReader,
};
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

/// Whether a token that the ability creates asks for a devour sacrifice as
/// it enters (rule 702.82a). Such a resolution runs on the cursor, which can
/// wait for the answer. The work is linear in the abilities of the tokens.
pub(super) fn creates_devourer(engine: &MagicEngine, definition: &AbilityDefinition) -> bool {
    definition.token_definitions.iter().any(|token| {
        engine
            .pack
            .catalog()
            .token(*token)
            .is_some_and(|token| !instances(engine, &token.abilities).is_empty())
    })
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
        DevourQuality::Food => return has_subtype(engine, object, "Food"),
        DevourQuality::UntappedForest => {
            return has_subtype(engine, object, "Forest")
                && engine.state.objects().get(object).is_some_and(|state| {
                    matches!(
                        &state.role,
                        crate::state::ObjectRole::Permanent(permanent) if !permanent.tapped
                    )
                });
        }
    };
    has(kind)
}

fn has_subtype(engine: &MagicEngine, object: ObjectId, name: &str) -> bool {
    let Some(subtype) = engine.pack.catalog().registries.subtypes.id_for(name) else {
        return false;
    };
    engine
        .current_characteristics(object)
        .is_ok_and(|current| current.type_line.subtypes.contains(&subtype))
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
            let limit = if one { 1 } else { u32::MAX };
            // "Exile a card" takes one when there is one (rule 609.3).
            return exile_offer(engine, choice, cards, used, (u32::from(one), limit));
        }
        EntryTake::Read {
            producer:
                EntryProducer::Exiled {
                    cards,
                    up_to_announced,
                },
            ..
        } => {
            let limit = if up_to_announced {
                let number = crate::game::entry_results::announced(engine, choice.entrant);
                u32::try_from(number).map_err(|_| EngineFault::ProgramEvaluation)?
            } else {
                u32::MAX
            };
            return exile_offer(engine, choice, cards, used, (0, limit));
        }
        EntryTake::Read {
            producer: EntryProducer::Sacrificed(quality),
            ..
        }
        | EntryTake::Devour { quality, .. } => quality,
        EntryTake::Read {
            producer: EntryProducer::CountersRemovedFromAll | EntryProducer::DiceTotal { .. },
            ..
        } => return Err(EngineFault::UnsupportedSpellProgram),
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

/// The offer of cards of the graveyard, at least and at most so many.
fn exile_offer(
    engine: &MagicEngine,
    choice: &Choice,
    cards: EntryExiledCards,
    used: &BTreeSet<ObjectId>,
    (minimum, maximum): (u32, u32),
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    let candidates = exilable(engine, choice.player, cards, used);
    let found = u32::try_from(candidates.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
    Ok(ObjectGroupChoiceSpec {
        source: Some(choice.entrant),
        kind: ObjectGroupChoiceKind::CostPayment,
        minimum: minimum.min(found),
        maximum: maximum.min(found),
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

/// Take what left with the player out of a waiting devour entry (rules 800.4a
/// and 800.4b): their entrants with what was answered for them, and their
/// permanents out of the other answers. Whether an object was taken out.
pub(super) fn remove_departed(
    engine: &MagicEngine,
    request: &mut EntryDevourInstruction,
    leaving: PlayerId,
) -> Result<bool, EngineFault> {
    let entrants = choices(engine, &request.entry)?;
    let DevourEntry::Effects { mutations, .. } = &mut request.entry else {
        // Its controller resolves it, so their departure ends the resolution.
        return Ok(false);
    };
    let gone = super::entry_integer::departed::departed(engine, mutations, leaving)?;
    super::entry_integer::departed::retain(mutations, &gone);
    let mut entrants = entrants.iter();
    request.answers.retain(|_| {
        entrants
            .next()
            .is_some_and(|choice| !gone.contains(&choice.entrant))
    });
    for answer in &mut request.answers {
        answer.retain(|object| engine.owner(*object) != Some(leaving));
    }
    Ok(!gone.is_empty())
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
    if let Some(copy) = &copy
        && let ObjectReference::Live(source) = copy.copied_from
        && crate::game::copy_entry::prepared_copy(engine, object, controller, &[source]).as_ref()
            == Some(copy)
    {
        evaluation.entry_copy_answers = vec![Some(source)];
    }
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

/// One permanent leaves once, also when the operations of two entrants take
/// it, as two that enter together do (rule 614.13b).
fn move_each_once(mutations: &mut Vec<ResolutionMutation>) {
    let mut taken = std::collections::BTreeSet::new();
    mutations.retain_mut(|mutation| {
        let ResolutionMutation::ZoneChanges(requests) = mutation else {
            return true;
        };
        requests.retain(|request| taken.insert(request.object));
        !requests.is_empty()
    });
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
    let EntryPayments {
        mut counters,
        moves: sacrifices,
        reveals,
        devoured,
        base,
    } = payments(engine, request)?;
    // Each entrant's operations read what the ones before it did.
    let mut results = Vec::new();
    let mut view = None::<MagicEngine>;
    for (entrant, player, abilities) in operators(engine, &request.entry)? {
        let current = view.as_ref().unwrap_or(engine);
        let planned = crate::game::entry_results::with_planned(current, entrant, mutations)?;
        let current = planned.as_ref().unwrap_or(current);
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
    // An entrant that is not yet on the battlefield is a new object there, so
    // it takes the record of what its entry exiles with it (rule 607.2a).
    let records = exile_records(engine, &sacrifices)?;
    let mut mutations = mutations.clone();
    visit(&mut mutations, &mut |mut operand| {
        if let Some(entries) = records.get(&operand.object()) {
            operand.designations().extend(entries.iter().cloned());
        }
        if let Some(&count) = devoured.get(&operand.object()) {
            crate::game::devour_count::record(engine, count, operand.designations());
        }
        let count = counters.get(&operand.object()).copied();
        if let Some(&(power, toughness)) = base.get(&operand.object()) {
            operand.set_base(engine, power, toughness)?;
        }
        if let Some(count) = count {
            operand.add_counters(count)?;
        }
        Ok(())
    })?;
    for card in reveals.into_iter().rev() {
        mutations.insert(0, ResolutionMutation::Reveal(card));
    }
    let mut operations = Vec::new();
    for (entrant, player, abilities) in operators(engine, &request.entry)? {
        // Each operation reads the game before the first, with its own
        // entrant: two tokens of one creation do not see each other.
        let planned = crate::game::entry_results::with_planned(engine, entrant, &mutations)?;
        operations.extend(crate::game::entry_operations::mutations(
            planned.as_ref().unwrap_or(engine),
            object,
            entrant,
            player,
            &abilities,
        )?);
    }
    operations.extend(results);
    let mut before = Vec::with_capacity(operations.len() + 1);
    if !sacrifices.is_empty() {
        before.push(ResolutionMutation::ZoneChanges(sacrifices));
    }
    before.extend(operations);
    move_each_once(&mut before);
    creation::after_sacrifices(engine, object, cause, before.clone(), &mut mutations)?;
    // The reveals of the answers stay after what the operations did.
    mutations.splice(0..0, before);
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

/// What the answers of an entry do.
#[derive(Default)]
struct EntryPayments {
    /// The +1/+1 counters of each entrant.
    counters: BTreeMap<ObjectId, GameInt>,
    /// Sacrifices and exiles, which move before the permanent enters.
    moves: Vec<ZoneChangeRequest>,
    reveals: Vec<ObjectId>,
    /// What each entrant devoured, or sacrificed for a later reader.
    devoured: BTreeMap<ObjectId, i64>,
    /// The base power and toughness that an entrant gets from what it took.
    base: BTreeMap<ObjectId, (GameInt, GameInt)>,
}

impl EntryPayments {
    fn count(&mut self, entrant: ObjectId, chosen: i64, each: u32) -> Result<(), EngineFault> {
        let count = chosen
            .checked_mul(i64::from(each))
            .ok_or(EngineFault::ProgramEvaluation)?;
        let total = self.counters.entry(entrant).or_insert(GameInt::ZERO);
        *total = total
            .checked_add(GameInt::new(count))
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        Ok(())
    }

    fn exile(
        &mut self,
        engine: &MagicEngine,
        entrant: ObjectId,
        host: Option<ObjectId>,
        cards: &[ObjectId],
    ) {
        let moves = crate::game::permanent_resolution::entry_exile_moves(
            engine,
            entrant,
            cards.iter().copied(),
        );
        self.moves.extend(moves.map(|mut request| {
            request.exiled_with = host;
            request
        }));
    }

    fn read(
        &mut self,
        engine: &MagicEngine,
        entrant: ObjectId,
        reader: EntryReader,
        taken: &[ObjectId],
    ) -> Result<(), EngineFault> {
        let number = i64::try_from(taken.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
        match reader {
            EntryReader::Counters { each } => self.count(entrant, number, each)?,
            EntryReader::Record => *self.devoured.entry(entrant).or_default() += number,
            EntryReader::TotalPowerToughness => {
                let mut total = (0_i64, 0_i64);
                for &object in taken {
                    let current = engine
                        .current_characteristics(object)
                        .map_err(|_| EngineFault::Characteristics)?;
                    total.0 += current.power.map_or(0, GameInt::get);
                    total.1 += current.toughness.map_or(0, GameInt::get);
                }
                self.base
                    .insert(entrant, (GameInt::new(total.0), GameInt::new(total.1)));
            }
        }
        Ok(())
    }
}

/// The host of the record of the cards that the entry of `entrant` exiles
/// (rule 607.2a). A chosen copy gives the abilities that read it.
fn record_host(
    engine: &MagicEngine,
    entry: &DevourEntry,
    entrant: ObjectId,
) -> Result<Option<ObjectId>, EngineFault> {
    let abilities = match entry {
        DevourEntry::Spell { object, copy, .. } => (*object == entrant)
            .then(|| copy.as_ref().map(|copy| copy.copiable.abilities.to_vec()))
            .flatten(),
        DevourEntry::Effects { mutations, .. } => {
            let mut found = None;
            super::entry_integer::inspect(mutations, &mut |operand| {
                if operand.object() == entrant {
                    found = operand
                        .entry(engine)
                        .map(|(_, abilities)| abilities.clone());
                }
                Ok(())
            })?;
            found
        }
    };
    let catalog = engine.pack.catalog();
    Ok(abilities.map_or_else(
        || crate::game::exile_record::reading_card(&engine.state, catalog, entrant),
        |abilities| {
            crate::game::exile_record::entrant_reads(catalog, &abilities).then_some(entrant)
        },
    ))
}

/// The record entries of each host, for the new objects of `moves`.
fn exile_records(
    engine: &MagicEngine,
    moves: &[ZoneChangeRequest],
) -> Result<BTreeMap<ObjectId, Vec<DesignationState>>, EngineFault> {
    let mut records = BTreeMap::<ObjectId, Vec<DesignationState>>::new();
    if moves.iter().all(|request| request.exiled_with.is_none()) {
        return Ok(records);
    }
    let batch = engine
        .zone_batch(moves)
        .map_err(|_| EngineFault::ZoneChange)?;
    for (request, transition) in moves.iter().zip(&batch.transitions) {
        let Some(host) = request.exiled_with else {
            continue;
        };
        records.entry(host).or_default().extend(
            transition
                .successors
                .iter()
                .map(|card| crate::game::exile_record::entry(&engine.state, card.object.id)),
        );
    }
    Ok(records)
}

fn payments(
    engine: &MagicEngine,
    request: &EntryDevourInstruction,
) -> Result<EntryPayments, EngineFault> {
    next(engine, request)?;
    let mut paid = EntryPayments::default();
    for (choice, answer) in choices(engine, &request.entry)?
        .iter()
        .zip(&request.answers)
    {
        let chosen = i64::try_from(answer.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
        match choice.take {
            EntryTake::Devour {
                multiplier,
                quality,
            } => {
                let each = match multiplier {
                    Some(each) => each,
                    None => u32::try_from(chosen).map_err(|_| EngineFault::ProgramEvaluation)?,
                };
                paid.count(choice.entrant, chosen, each)?;
                *paid.devoured.entry(choice.entrant).or_default() += chosen;
                paid.moves.extend(sacrifices::requests(
                    engine,
                    choice.player,
                    quality,
                    answer,
                )?);
            }
            EntryTake::Amplify { multiplier } => {
                paid.count(choice.entrant, chosen, multiplier)?;
                paid.reveals.extend(answer.iter().copied());
            }
            EntryTake::Exile { .. } => {
                let host = record_host(engine, &request.entry, choice.entrant)?;
                paid.exile(engine, choice.entrant, host, answer);
            }
            EntryTake::Read { producer, reader } => {
                paid.read(engine, choice.entrant, reader, answer)?;
                match producer {
                    EntryProducer::Sacrificed(quality) => paid.moves.extend(sacrifices::requests(
                        engine,
                        choice.player,
                        quality,
                        answer,
                    )?),
                    EntryProducer::Exiled { .. } => {
                        let host = record_host(engine, &request.entry, choice.entrant)?;
                        paid.exile(engine, choice.entrant, host, answer);
                    }
                    EntryProducer::CountersRemovedFromAll | EntryProducer::DiceTotal { .. } => {
                        return Err(EngineFault::UnsupportedSpellProgram);
                    }
                }
            }
        }
    }
    Ok(paid)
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
        let EntryPayments {
            counters,
            moves: sacrificed,
            reveals: revealed,
            devoured,
            base,
        } = match payments(engine, request) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        let mut entry = crate::game::permanent_resolution::EntryExileResolution {
            sacrificed,
            revealed,
            devoured: devoured.get(&object).copied().unwrap_or_default(),
            base: base.get(&object).copied(),
            ..Default::default()
        };
        if let Some(count) = counters
            .get(&object)
            .filter(|count| **count != GameInt::ZERO)
        {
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
                        | vizier_content_magic::StaticOperation::EntersReading { .. }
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
