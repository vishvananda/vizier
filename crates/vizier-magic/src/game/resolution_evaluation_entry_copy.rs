//! The copy that an entrant of a frozen entry enters as is its first entry
//! question (CR 614.12a, 707.5). The chosen copy is written to the entrant
//! before any other question is read, so "as enters" and "enters with"
//! questions come from the copied abilities.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::{BTreeMap, BTreeSet};

use super::entry_integer::{self, operand::Operand};
use crate::game::command::faulted;
use crate::game::copy_entry::{self, EntrantCopy};
use crate::game::copy_entry_changes::{self, Applied};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, CopyState, CounterKindId, EntryIntegerInstruction, EvaluationRequest,
    EvaluationValue, GameInt, LOYALTY_COUNTER, MagicEventKind, ObjectReference, ObjectRole,
    ObjectState, ProgramEvaluation, ResolutionMutation, RuleTag, RulesSource, ZoneChangeRequest,
    ZoneDestination,
};
use vizier_core::{ObjectId, PlayerId};

/// Provenance of the preview that finds the arrivals.
const COPY_CHANGES_RULE: RuleTag = RuleTag(707_500);

pub(super) struct Offer {
    pub(super) player: PlayerId,
    /// The entrant that may copy.
    pub(super) entrant: ObjectId,
    candidates: Vec<ObjectId>,
}

impl Offer {
    pub(super) fn stage(&self) -> InFlightStage {
        InFlightStage::ObjectChoice {
            candidates: self.candidates.clone(),
            chosen: Vec::new(),
        }
    }
}

/// A permanent about to enter that has an entry copy effect.
struct Entrant {
    object: ObjectId,
    controller: PlayerId,
    original: CopyState,
}

enum Answers {
    Ask(Offer),
    /// The chosen copy of each entrant that accepted one.
    All(BTreeMap<ObjectId, CopyState>),
}

/// One pass over the entrants of the frozen entry.
fn entrants(
    view: &MagicEngine,
    mutations: &[ResolutionMutation],
) -> Result<Vec<Entrant>, EngineFault> {
    // A card turned face down before it enters has no ability (CR 708.3).
    let face_down = entry_integer::turned_face_down(mutations);
    let mut found = Vec::new();
    entry_integer::inspect(mutations, &mut |operand| {
        let object = operand.object();
        if face_down.contains(&object) {
            return Ok(());
        }
        let Some((controller, abilities)) = operand.entry(view) else {
            return Ok(());
        };
        let copies = |ids: &[vizier_content_magic::AbilityDefId]| {
            ids.iter()
                .any(|&ability| view.pack.copy_entry(ability).is_some())
        };
        // A permanent that would have no ability does not copy (rule 614.12).
        if !copies(&abilities) || !copies(&operand.entering(view, abilities)?) {
            return Ok(());
        }
        let original = match operand {
            Operand::Move(request) => moved_values(view, request)?,
            Operand::Created(token) => token
                .representation
                .card_like()
                .and_then(|card| card.copy.as_deref())
                .cloned()
                .ok_or(EngineFault::InvalidResolutionEffect)?,
            Operand::Meld(_) => return Err(EngineFault::UnsupportedSpellProgram),
        };
        found.push(Entrant {
            object,
            controller,
            original,
        });
        Ok(())
    })?;
    Ok(found)
}

/// What a card that moves to the battlefield would be before it copies.
fn moved_values(view: &MagicEngine, request: &ZoneChangeRequest) -> Result<CopyState, EngineFault> {
    if let ZoneDestination::Move {
        copy: Some(copy), ..
    } = &request.destination
    {
        return Ok(copy.as_ref().clone());
    }
    Ok(CopyState {
        established_at: view.state.next_timestamp,
        copiable: copy_entry::values(view, request.object).ok_or(EngineFault::Characteristics)?,
        copied_from: ObjectReference::Live(request.object),
        creator: crate::game::object_provenance::creator_of_copy(
            view,
            &ObjectReference::Live(request.object),
        ),
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    })
}

/// Read the announced answers, in the order of the entrants. The entrants are
/// not on the battlefield yet, so none of them can be copied for another.
fn answered(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
    answers: &[Option<ObjectId>],
) -> Result<Answers, EngineFault> {
    let mut copies = BTreeMap::new();
    if request.copies_settled {
        return Ok(Answers::All(copies));
    }
    let mut rest = answers;
    for entrant in entrants(view, &request.mutations)? {
        match copy_entry::prepare_entrant(
            view,
            entrant.controller,
            entrant.object,
            &entrant.original,
            rest,
        )? {
            EntrantCopy::Pending(candidates) => {
                return Ok(Answers::Ask(Offer {
                    player: entrant.controller,
                    entrant: entrant.object,
                    candidates,
                }));
            }
            EntrantCopy::Ready { copy, answered } => {
                rest = rest
                    .get(answered..)
                    .ok_or(EngineFault::InvalidInFlightChoices)?;
                if let Some(copy) = copy {
                    copies.insert(entrant.object, copy);
                }
            }
        }
    }
    if !rest.is_empty() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(Answers::All(copies))
}

/// The copy answers that are not about an entrant in `gone`, in the same
/// order. `None` when the answers cannot be told apart: a copy of a copy asks
/// its entrant more than once.
pub(super) fn surviving_answers(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
    answers: &[Option<ObjectId>],
    gone: &BTreeSet<ObjectId>,
) -> Result<Option<Vec<Option<ObjectId>>>, EngineFault> {
    if answers.is_empty() {
        return Ok(Some(Vec::new()));
    }
    // A settled entrant has the copied abilities: read the printed ones.
    let mut askers = Vec::new();
    entry_integer::inspect(&request.mutations, &mut |operand| {
        let object = operand.object();
        let printed = view.card_definition(object).is_some_and(|definition| {
            view.pack
                .abilities(definition)
                .iter()
                .any(|ability| view.pack.copy_entry(ability.id).is_some())
        });
        if printed && operand.entry(view).is_some() {
            askers.push(object);
        }
        Ok(())
    })?;
    if answers.len() > askers.len() {
        return Ok(None);
    }
    Ok(Some(
        askers
            .iter()
            .zip(answers)
            .filter(|(object, _)| !gone.contains(object))
            .map(|(_, answer)| *answer)
            .collect(),
    ))
}

/// The copy question that waits after these answers.
pub(super) fn offer(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
    answers: &[Option<ObjectId>],
) -> Result<Option<Offer>, EngineFault> {
    Ok(match answered(view, request, answers)? {
        Answers::Ask(offer) => Some(offer),
        Answers::All(_) => None,
    })
}

/// Write the chosen copies to their entrants once every copy question has an
/// answer. Return the question that still waits.
pub(super) fn settle(
    view: &MagicEngine,
    request: &mut EntryIntegerInstruction,
    answers: &[Option<ObjectId>],
) -> Result<Option<Offer>, EngineFault> {
    let copies = match answered(view, request, answers)? {
        Answers::Ask(offer) => return Ok(Some(offer)),
        Answers::All(copies) => copies,
    };
    if answers.is_empty() || request.copies_settled {
        return Ok(None);
    }
    let mut changes = changes(view, &request.mutations, &copies)?;
    let mut arrivals = Vec::new();
    entry_integer::visit(&mut request.mutations, &mut |operand| {
        let object = operand.object();
        let Some(copy) = copies.get(&object) else {
            return Ok(());
        };
        let change = changes.remove(&object);
        let added = match &change {
            Some((controller, applied)) => Some((
                applied.counters(view, object, *controller, copy)?,
                applied.tapped(),
            )),
            None => None,
        };
        let (successor, moved) = match operand {
            Operand::Move(movement) => {
                apply_to_move(view, movement, copy.clone(), added.as_ref())?;
                (object, true)
            }
            Operand::Created(token) => {
                crate::game::token_creation::apply_entry_copy(view, token, copy.clone())?;
                if let Some((counters, tapped)) = &added {
                    add_to_token(token, counters, *tapped)?;
                }
                (token.id, false)
            }
            Operand::Meld(_) => return Err(EngineFault::UnsupportedSpellProgram),
        };
        if let Some((controller, applied)) = change {
            arrivals.push((successor, moved, controller, applied, copy.clone()));
        }
        Ok(())
    })?;
    append_effects(view, &mut request.mutations, &arrivals)?;
    request.copies_settled = true;
    Ok(None)
}

/// The changes of the chosen copies, with each entrant's controller.
fn changes(
    view: &MagicEngine,
    mutations: &[ResolutionMutation],
    copies: &BTreeMap<ObjectId, CopyState>,
) -> Result<BTreeMap<ObjectId, (PlayerId, Applied)>, EngineFault> {
    let mut changes = BTreeMap::new();
    if copies.is_empty() {
        return Ok(changes);
    }
    for entrant in entrants(view, mutations)? {
        let Some(copy) = copies.get(&entrant.object) else {
            continue;
        };
        if let Some(applied) = copy_entry_changes::applied(
            view,
            entrant.object,
            entrant.controller,
            &entrant.original.copiable,
            copy,
        )? {
            changes.insert(entrant.object, (entrant.controller, applied));
        }
    }
    Ok(changes)
}

fn add_counters(
    counters: &mut BTreeMap<CounterKindId, GameInt>,
    added: &BTreeMap<CounterKindId, GameInt>,
) -> Result<(), EngineFault> {
    for (kind, count) in added {
        let total = counters.entry(*kind).or_insert(GameInt::ZERO);
        *total = total
            .checked_add(*count)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
    }
    Ok(())
}

fn add_to_token(
    token: &mut ObjectState,
    counters: &BTreeMap<CounterKindId, GameInt>,
    tapped: bool,
) -> Result<(), EngineFault> {
    add_counters(&mut token.counters, counters)?;
    token.keyword_counter_stamps =
        crate::state::keyword_counter_stamps::initial(&token.counters, token.entered_location_at);
    let entered = token.entered_location_at;
    let ObjectRole::Permanent(permanent) = &mut token.role else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    if tapped {
        permanent.set_tapped(true, entered);
    }
    Ok(())
}

/// The effects that begin with these arrivals, after the events that move or
/// create them. A moved card's successor is read from one preview of the
/// planned mutations.
fn append_effects(
    view: &MagicEngine,
    mutations: &mut Vec<ResolutionMutation>,
    arrivals: &[(ObjectId, bool, PlayerId, Applied, CopyState)],
) -> Result<(), EngineFault> {
    if arrivals
        .iter()
        .all(|(_, _, _, applied, _)| !applied.has_effects())
    {
        return Ok(());
    }
    let (preview, events) = view.preview_initial_mutations(
        &view.state,
        RulesSource::Rule(COPY_CHANGES_RULE),
        CauseRef::Rule(COPY_CHANGES_RULE),
        mutations.clone(),
    )?;
    let mut moved = BTreeMap::new();
    for event in &events {
        if let MagicEventKind::ZoneChanged(batch) = &event.kind {
            for transition in &batch.transitions {
                if let [successor] = transition.successors.as_slice() {
                    moved.insert(transition.old_object, successor.object.id);
                }
            }
        }
    }
    let mut effects = Vec::new();
    for (object, was_moved, controller, applied, copy) in arrivals {
        let successor = if *was_moved {
            // A move that another effect stopped has nothing to change.
            let Some(successor) = moved.get(object) else {
                continue;
            };
            *successor
        } else {
            *object
        };
        applied.append_effects(view, &preview, successor, *controller, copy, &mut effects)?;
    }
    if !effects.is_empty() {
        mutations.push(ResolutionMutation::Events(effects));
    }
    Ok(())
}

/// A move was planned from the printed card. Add what the copied values give
/// the entering permanent: counters, loyalty and whether it enters tapped.
pub(in crate::game) fn apply_to_move(
    view: &MagicEngine,
    request: &mut ZoneChangeRequest,
    replacement: CopyState,
    added: Option<&(BTreeMap<CounterKindId, GameInt>, bool)>,
) -> Result<(), EngineFault> {
    let object = request.object;
    let ZoneDestination::Move {
        role,
        counters,
        copy,
        ..
    } = &mut request.destination
    else {
        return Err(EngineFault::ZoneChange);
    };
    let ObjectRole::Permanent(permanent) = role.as_mut() else {
        return Err(EngineFault::ZoneChange);
    };
    let controller = permanent.base_controller;
    let query = view.rules_query();
    let definition = view
        .card_definition(object)
        .ok_or(EngineFault::SpellDefinition)?;
    let printed = view
        .pack
        .abilities(definition)
        .iter()
        .map(|ability| ability.id)
        .collect::<Vec<_>>();
    // The planned counters of the printed card cannot be told from those that
    // the effect adds, so a card with its own counters is refused.
    if !query
        .entry_counters_for_abilities(&printed, None, None, controller, Some(object))?
        .is_empty()
        || crate::game::planeswalker_loyalty::initial_loyalty(
            &view.pack, definition, None, None, None,
        )?
        .is_some()
        || crate::game::battle::initial_defense(&view.pack, definition, None, None)?.is_some()
    {
        return Err(EngineFault::UnsupportedSpellProgram);
    }
    let mut copied = query.entry_counters_for_abilities(
        &replacement.copiable.abilities,
        None,
        None,
        controller,
        Some(object),
    )?;
    if let Some(loyalty) = replacement.copiable.loyalty
        && loyalty > crate::state::GameInt::ZERO
    {
        copied.insert(LOYALTY_COUNTER, loyalty);
    }
    crate::game::battle::add_entry_counters(&mut copied, replacement.copiable.defense);
    add_counters(counters, &copied.into_iter().collect())?;
    if let Some((added, _)) = added {
        add_counters(counters, added)?;
    }
    let printed_tapped = query
        .entry_tap_selected_face(object, controller, None, None)?
        .apply(query.entry_abilities_enter_tapped(object, &printed, controller)?);
    let copied_tapped = query
        .entry_tap_selected_face(object, controller, Some(&replacement), None)?
        .apply(query.entry_abilities_enter_tapped(
            object,
            &replacement.copiable.abilities,
            controller,
        )?);
    // A tapped plan may come from the effect or from the printed types. If the
    // copy would not be tapped, the two cannot be told apart.
    let tapped = if !permanent.tapped {
        copied_tapped
    } else if !printed_tapped || copied_tapped {
        true
    } else {
        return Err(EngineFault::UnsupportedSpellProgram);
    };
    let entered = permanent.battlefield_timestamp;
    permanent.set_tapped(tapped || added.is_some_and(|(_, tapped)| *tapped), entered);
    *copy = Some(Box::new(replacement));
    Ok(())
}

/// Whether an earlier instruction of this resolution moved the object here.
fn moved_by_this_resolution(
    view: &MagicEngine,
    evaluation: &ProgramEvaluation,
    object: ObjectId,
) -> Result<bool, EngineFault> {
    let program = view
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let arrival = ObjectReference::Live(object);
    Ok(entry_integer::walk_operations(
        &program.operations,
        &|operation| {
            let vizier_rules::Operation::ProposeEventWithResult { out, kind, .. } = operation
            else {
                return false;
            };
            if *kind != vizier_rules::ProposalKind::ZoneMove {
                return false;
            }
            let Some(capture) = vizier_rules::zone_move_arrivals_capture(*out) else {
                return false;
            };
            let Some(EvaluationValue::ObjectSet(arrivals)) =
                evaluation.continuation.state.captures.get(&capture.tag)
            else {
                return false;
            };
            arrivals.contains(&arrival)
        },
    ))
}

/// A replay from the start runs before the moves of this resolution, so it cannot
/// rebuild a copy question for a card that one of them moved. Refuse it rather
/// than open a decision that no answer can pass.
pub(super) fn refuse_unreplayable(
    view: &MagicEngine,
    evaluation: &ProgramEvaluation,
    request: &EntryIntegerInstruction,
    answers: &[Option<ObjectId>],
) -> Result<(), EngineFault> {
    if request.recorded.is_some()
        || offer(view, request, answers)?.is_none()
        || super::staged_prefix::starts_past_effects(view, evaluation)
    {
        return Ok(());
    }
    for entrant in entrants(view, &request.mutations)? {
        if moved_by_this_resolution(view, evaluation, entrant.object)? {
            return Err(EngineFault::UnsupportedSpellProgram);
        }
    }
    Ok(())
}

pub(in crate::game) fn current(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, &[ObjectId])> {
    let cursor = engine.in_flight.as_ref()?;
    let InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage else {
        return None;
    };
    if cursor.subject.object_opt() != Some(object)
        || !chosen.is_empty()
        || !matches!(
            cursor.evaluation.as_ref()?.requests.front(),
            Some(EvaluationRequest::EntryInteger(_))
        )
    {
        return None;
    }
    // Checkpoint validation and command admission rederive the offer. Reading
    // the validated live projection needs no additional battlefield traversal.
    Some((cursor.decision_player, candidates))
}

/// The waiting copy question of a resolving object, from its program or from
/// the recorded cards of the entry.
pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    subject: InFlightSubject,
    answers: &[Option<ObjectId>],
    seed: Option<ProgramEvaluation>,
) -> Result<(ProgramEvaluation, PlayerId, Vec<ObjectId>), EngineFault> {
    let evaluation =
        entry_integer::rebuild_public_values_from(engine, subject, &[], &[], &[], answers, seed)?;
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let waiting = offer(engine, request, answers)?.ok_or(EngineFault::InvalidInFlightChoices)?;
    Ok((evaluation, waiting.player, waiting.candidates))
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &EntryIntegerInstruction,
) -> Result<(), EngineFault> {
    let evaluation = cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let waiting = offer(engine, request, &evaluation.entry_copy_answers)?
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    if waiting.player != cursor.decision_player || cursor.stage != waiting.stage() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    // A request that the program replay can build must be the replayed one.
    entry_integer::public_history(engine, cursor).map(drop)
}

pub(in crate::game) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    selected: Option<ObjectId>,
    cursor: &InFlightAction,
) -> MagicOutcome {
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let mut answers = evaluation.entry_copy_answers.clone();
    answers.push(selected);
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front_mut() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let waiting = match settle(engine, request, &answers) {
        Ok(waiting) => waiting,
        Err(error) => return faulted(error),
    };
    evaluation.entry_copy_answers = answers;
    engine.in_flight = Some(cursor.clone());
    if let Some(waiting) = waiting {
        return super::choice::continue_choice(
            engine,
            waiting.player,
            waiting.stage(),
            evaluation,
            true,
        );
    }
    super::run(engine, meta, object, evaluation, None)
}
