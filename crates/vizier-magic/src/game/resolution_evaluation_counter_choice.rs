//! Ask a number for each counter kind of each holder, then change all the
//! counters at once (rules 608.2d and 122.5).
//!
//! A question asks only for a pair that holds counters. Its bounds count what
//! the later pairs can still give, so the least total stays reachable. A
//! holder that leaves and a counter that goes while the questions are open
//! take nothing (rules 608.2d and 609.3). Work: one pass over the pairs for
//! each question.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

use super::Step;
use crate::game::command::faulted;
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, CounterChoiceInstruction, CounterKindId, CounterNumberPick, DecisionValue,
    EvaluationRequest, MagicEventKind, ObjectReference, ObjectRole, ProgramEvaluation, TargetRef,
};

/// The largest number that one question offers. A pair with more takes
/// further questions.
pub(in crate::game) const MOST_OF_ONE_QUESTION: u8 = 62;

/// One holder and kind that holds counters now.
struct Pair {
    holder: u16,
    kind: CounterKindId,
    count: u32,
}

/// The question for one pair.
#[derive(Debug, Clone, Copy)]
pub(in crate::game) struct Question {
    pub holder: ObjectId,
    pub place: u16,
    pub kind: CounterKindId,
    least: u8,
    most: u8,
    /// How many counters the pair can still give.
    open: u32,
}

impl Question {
    pub(in crate::game) fn options(self) -> Vec<DecisionValue> {
        (self.least..=self.most)
            .map(|number| DecisionValue::VoteOption(u16::from(number)))
            .collect()
    }

    fn pick(self, number: u8) -> CounterNumberPick {
        CounterNumberPick {
            holder: self.place,
            kind: self.kind,
            number,
            more: number == MOST_OF_ONE_QUESTION && self.open > u32::from(number),
        }
    }
}

/// The counters that the choice can take now, holders in their order and the
/// kinds of each in the order of its bag.
fn pairs(engine: &MagicEngine, request: &CounterChoiceInstruction) -> Vec<Pair> {
    let query = engine.rules_query();
    let mut pairs = Vec::new();
    // For a divided move every eligible recipient draws from the same
    // supply. A receiving permanent need not already have counters.
    if let Some(donor) = request.donor {
        let Some(kind) = request.kind else {
            return pairs;
        };
        let Some(source) = query
            .object(donor)
            .filter(|state| matches!(&state.role, ObjectRole::Permanent(p) if !p.phased_out))
        else {
            return pairs;
        };
        let count = source
            .counters
            .get(&kind)
            .map_or(0, |n| u32::try_from(n.get().max(0)).unwrap_or(u32::MAX));
        if count == 0 || !crate::game::forbidden_change::can_remove(query, donor, kind) {
            return pairs;
        }
        for (index, &object) in request.holders.iter().enumerate() {
            if object != donor
                && query.object(object).is_some_and(
                    |state| matches!(&state.role, ObjectRole::Permanent(p) if !p.phased_out),
                )
                && crate::game::forbidden_change::can_receive(query, object, kind)
                && let Ok(holder) = u16::try_from(index)
            {
                pairs.push(Pair {
                    holder,
                    kind,
                    count,
                });
            }
        }
        return pairs;
    }
    for (place, &object) in request.holders.iter().enumerate() {
        let Ok(place) = u16::try_from(place) else {
            break;
        };
        let Some(state) = query.object(object).filter(|state| {
            matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        }) else {
            continue;
        };
        for (&kind, count) in &state.counters {
            let count = u32::try_from(count.get().max(0)).unwrap_or(u32::MAX);
            if count > 0
                && request.allows_kind(kind)
                && crate::game::forbidden_change::can_remove(query, object, kind)
                && request.destination.is_none_or(|destination| {
                    destination != object
                        && crate::game::forbidden_change::can_receive(query, destination, kind)
                })
            {
                pairs.push(Pair {
                    holder: place,
                    kind,
                    count,
                });
            }
        }
    }
    pairs
}

/// Add each number that needs no answer, up to the next question. `None` when
/// the choice is complete.
pub(in crate::game) fn advance(
    engine: &MagicEngine,
    request: &mut CounterChoiceInstruction,
) -> Result<Option<Question>, EngineFault> {
    let pairs = pairs(engine, request);
    let mut total: u32 = 0;
    for pick in &request.picks {
        total = total.saturating_add(u32::from(pick.number));
    }
    let mut later: u32 = 0;
    for pair in &pairs {
        later = later.saturating_add(pair.count);
    }
    for pair in &pairs {
        if request.donor.is_some() && total >= pair.count {
            return Ok(None);
        }
        later = later.saturating_sub(pair.count);
        let mut taken: u32 = 0;
        let mut done = false;
        for pick in request
            .picks
            .iter()
            .filter(|pick| pick.holder == pair.holder && pick.kind == pair.kind)
        {
            taken = taken.saturating_add(u32::from(pick.number));
            done = !pick.more;
        }
        while !done {
            let open = pair.count.saturating_sub(taken);
            let limit = if request.donor.is_some() {
                pair.count
            } else {
                request.maximum
            };
            let most = open.min(limit.saturating_sub(total));
            let least = request
                .minimum
                .saturating_sub(total)
                .saturating_sub(later)
                .min(most);
            let limit = u32::from(MOST_OF_ONE_QUESTION);
            let question = Question {
                holder: *request
                    .holders
                    .get(usize::from(pair.holder))
                    .ok_or(EngineFault::InvalidInFlightCursor)?,
                place: pair.holder,
                kind: pair.kind,
                least: u8::try_from(least.min(limit)).unwrap_or(MOST_OF_ONE_QUESTION),
                most: u8::try_from(most.min(limit)).unwrap_or(MOST_OF_ONE_QUESTION),
                open: most,
            };
            if question.least != question.most {
                return Ok(Some(question));
            }
            // Nothing to decide.
            let pick = question.pick(question.most);
            if request.picks.len() >= usize::from(MAXIMUM_BOUNDED_ITEMS) {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            request.picks.push(pick);
            taken = taken.saturating_add(u32::from(pick.number));
            total = total.saturating_add(u32::from(pick.number));
            done = !pick.more;
        }
    }
    Ok(None)
}

/// Change the counters of every pick.
fn plan(
    engine: &MagicEngine,
    request: &CounterChoiceInstruction,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let mut chosen = BTreeMap::<(u16, CounterKindId), i64>::new();
    for pick in &request.picks {
        *chosen.entry((pick.holder, pick.kind)).or_insert(0) += i64::from(pick.number);
    }
    let changes = pairs(engine, request)
        .into_iter()
        .filter_map(|pair| {
            let number = chosen.get(&(pair.holder, pair.kind))?;
            let number = (*number).min(i64::from(pair.count));
            let holder = *request.holders.get(usize::from(pair.holder))?;
            (number > 0).then_some((holder, pair.kind, number))
        })
        .collect::<Vec<_>>();
    if let Some(donor) = request.donor {
        return crate::game::counter_move::distribute(engine, donor, &changes, mutations);
    }
    let Some(destination) = request.destination else {
        let targets = changes
            .iter()
            .map(|&(holder, kind, number)| (TargetRef::Object(holder), kind, number))
            .collect::<Vec<_>>();
        return crate::game::source_counter::plan_target_batch(
            engine.rules_query(),
            targets
                .iter()
                .map(|(target, kind, number)| Ok((target, *kind, -*number))),
            mutations,
        );
    };
    crate::game::counter_move::gather(
        engine,
        &changes,
        &ObjectReference::Live(destination),
        mutations,
    )
}

/// Forget the holders that hold no counter for this choice any more. The
/// picks keep their holder.
fn prune(engine: &MagicEngine, request: &mut CounterChoiceInstruction) {
    let held = pairs(engine, request)
        .iter()
        .map(|pair| pair.holder)
        .collect::<BTreeSet<_>>();
    let mut places = BTreeMap::new();
    let mut holders = Vec::with_capacity(held.len());
    for (old, &object) in request.holders.iter().enumerate() {
        let Ok(old) = u16::try_from(old) else {
            break;
        };
        if held.contains(&old)
            && let Ok(new) = u16::try_from(holders.len())
        {
            places.insert(old, new);
            holders.push(object);
        }
    }
    request.holders = holders;
    request.picks.retain_mut(|pick| {
        places.get(&pick.holder).is_some_and(|&place| {
            pick.holder = place;
            true
        })
    });
}

fn front(evaluation: &ProgramEvaluation) -> Option<&CounterChoiceInstruction> {
    let EvaluationRequest::CounterChoice(request) = evaluation.requests.front()? else {
        return None;
    };
    Some(request)
}

/// The question that the player answers now.
pub(in crate::game) fn current(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Option<(CounterChoiceInstruction, Question)> {
    let mut request = front(evaluation)?.clone();
    validate_instruction(engine, &request).ok()?;
    let question = advance(engine, &mut request).ok()??;
    Some((request, question))
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &CounterChoiceInstruction,
) -> Result<(), EngineFault> {
    validate_instruction(engine, request)?;
    let mut expected = request.clone();
    // A checkpoint must bind the direction and every previous answer to the
    // verified program, including when an alleged removal omits the donor.
    let evaluation = cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if request.donor.is_some()
        || program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::DistributeMovedCounters,
                    ..
                }
            )
        })
    {
        let fresh = rebuild(
            engine,
            cursor.subject.object(),
            request.player,
            &request.picks,
        )?;
        if !super::same_pending(engine, &fresh, evaluation) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    }
    let question = advance(engine, &mut expected)?;
    if expected != *request
        || cursor.decision_player != request.player
        || !question.is_some_and(|question| {
            matches!(&cursor.stage, InFlightStage::ValueChoice { candidates }
                if *candidates == question.options())
        })
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

/// The bounds of the retained instruction.
pub(super) fn validate_instruction(
    engine: &MagicEngine,
    request: &CounterChoiceInstruction,
) -> Result<(), EngineFault> {
    let bound = usize::from(MAXIMUM_BOUNDED_ITEMS);
    if request.holders.len() > bound
        || !request.valid_direction()
        || request.picks.len() > bound
        || request.minimum > request.maximum
        || !request.has_valid_pick_kinds()
        || engine.decision_authority(request.player).is_none()
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
) -> Result<Step, EngineFault> {
    let Some(EvaluationRequest::CounterChoice(request)) = evaluation.requests.front_mut() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    validate_instruction(view, request)?;
    prune(view, request);
    let question = advance(view, request)?;
    let mut prefix = super::resolution_prefix(view, object);
    let decision = if let Some(question) = question {
        Some((
            request.player,
            InFlightStage::ValueChoice {
                candidates: question.options(),
            },
        ))
    } else {
        plan(view, request, &mut prefix.before)?;
        evaluation.requests.pop_front();
        None
    };
    let (state, initial, events) = super::stage_prepared(view, object, cause, prefix)?;
    Ok(Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    mut evaluation: ProgramEvaluation,
    selected: DecisionValue,
) -> MagicOutcome {
    let Some((mut request, question)) = current(engine, &evaluation) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if !question.options().contains(&selected) {
        return faulted(EngineFault::InvalidInFlightChoices);
    }
    let DecisionValue::VoteOption(number) = selected else {
        return faulted(EngineFault::InvalidInFlightChoices);
    };
    let Ok(number) = u8::try_from(number) else {
        return faulted(EngineFault::InvalidInFlightChoices);
    };
    request.picks.push(question.pick(number));
    if let Some(front) = evaluation.requests.front_mut() {
        *front = EvaluationRequest::CounterChoice(request);
    }
    engine.in_flight = Some(cursor.clone());
    let object = cursor.subject.object();
    let prefix = super::resolution_prefix(engine, object);
    super::run(
        engine,
        cursor.meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(prefix)),
    )
}

/// The evaluation of a recipient, from the verified program and the public
/// picks.
pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    picks: &[CounterNumberPick],
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = super::request_prefix::rebuild_counter_choice(engine, object, player)?;
    let Some(EvaluationRequest::CounterChoice(request)) = evaluation.requests.front_mut() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    prune(engine, request);
    validate_instruction(engine, request)?;
    if picks.len() > usize::from(MAXIMUM_BOUNDED_ITEMS)
        || picks.iter().any(|pick| !request.allows_kind(pick.kind))
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    // Recover each automatic pick and answer from the verified action and
    // current public state. The action itself supplies the kind restriction.
    loop {
        let question = advance(engine, request)?;
        let held = request.picks.len();
        if held > picks.len() || request.picks.as_slice() != &picks[..held] {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let Some(question) = question else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        if held == picks.len() {
            break;
        }
        let pick = picks[held];
        if !question
            .options()
            .contains(&DecisionValue::VoteOption(u16::from(pick.number)))
            || question.pick(pick.number) != pick
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        request.picks.push(pick);
    }
    validate_instruction(engine, request)?;
    Ok(evaluation)
}
