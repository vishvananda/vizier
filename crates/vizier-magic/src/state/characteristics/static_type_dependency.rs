//! Dependency between two changes of layer 4 (rule 613.8). A static change
//! depends on another change when applying that other one first would end its
//! reach over the object, so the other one applies first whatever the
//! timestamps are. A change that only extends the reach needs no test: the
//! layer matches again after each change. Changes that depend on each other
//! apply in timestamp order (rule 613.8b).
use super::super::super::{
    CharacteristicError, CharacteristicQuery, CurrentCharacteristics,
    matching_static_contributions_for_scope, static_matching::MatchingScope,
};
use super::{Change, Pending, Phase, apply_one, effect_application, is_type_operation};
use vizier_core::ObjectId;

/// The waiting changes that change the types of the object as they are now,
/// each with the object after it. A change that leaves the types as they are
/// ends no reach, and of the changes with one result the first two stand for
/// all: at most one of them is the candidate.
pub(super) struct Trials {
    statics: Vec<(usize, CurrentCharacteristics)>,
    resolved: Vec<(usize, CurrentCharacteristics)>,
}

/// One application of each waiting change, so the work is linear in them.
fn trials<'a>(
    query: &mut CharacteristicQuery<'a>,
    object: ObjectId,
    current: &CurrentCharacteristics,
    pending: &Pending<'_, 'a, '_>,
) -> Result<Trials, CharacteristicError> {
    let mut statics: Vec<(usize, CurrentCharacteristics)> = Vec::new();
    for (index, other) in pending.contributions.iter().enumerate() {
        if pending.done[index]
            || !is_type_operation(&other.operation)
            || !other.condition_holds(query)?
        {
            continue;
        }
        let mut after = current.clone();
        apply_one(query, object, &mut after, Phase::LandType, other)?;
        apply_one(query, object, &mut after, Phase::Animation, other)?;
        if after.type_line != current.type_line
            && statics
                .iter()
                .filter(|(_, earlier)| earlier.type_line == after.type_line)
                .count()
                < 2
        {
            statics.push((index, after));
        }
    }
    let mut resolved: Vec<(usize, CurrentCharacteristics)> = Vec::new();
    let application = effect_application(query, object);
    let mut after = current.clone();
    for (index, effect) in pending.resolved.iter().enumerate() {
        application.apply_one(effect, &mut after, None)?;
        if after.type_line != current.type_line
            && resolved
                .iter()
                .all(|(_, earlier)| earlier.type_line != after.type_line)
        {
            resolved.push((index, after.clone()));
        }
    }
    Ok(Trials { statics, resolved })
}

/// The change to apply now, when the static contribution at `next` is the
/// earliest that waits. `known` holds the trials of the present object.
pub(super) fn first<'a>(
    query: &mut CharacteristicQuery<'a>,
    object: ObjectId,
    current: &CurrentCharacteristics,
    scope: MatchingScope,
    pending: &Pending<'_, 'a, '_>,
    known: &mut Option<Trials>,
    next: usize,
) -> Result<Change, CharacteristicError> {
    let trials = match known {
        Some(trials) => trials,
        None => known.insert(trials(query, object, current, pending)?),
    };
    let mut candidate = next;
    let mut seen = vec![next];
    'candidate: loop {
        for (index, after) in &trials.statics {
            if *index != candidate
                && !pending.done[*index]
                && ends_reach(query, object, after, scope, pending, candidate)?
            {
                if seen.contains(index) {
                    return Ok(Change::Static(next));
                }
                seen.push(*index);
                candidate = *index;
                continue 'candidate;
            }
        }
        for (last, after) in &trials.resolved {
            if ends_reach(query, object, after, scope, pending, candidate)? {
                return Ok(Change::Resolved(*last));
            }
        }
        return Ok(Change::Static(candidate));
    }
}

fn ends_reach<'a>(
    query: &CharacteristicQuery<'a>,
    object: ObjectId,
    after: &CurrentCharacteristics,
    scope: MatchingScope,
    pending: &Pending<'_, 'a, '_>,
    candidate: usize,
) -> Result<bool, CharacteristicError> {
    let matched = matching_static_contributions_for_scope(
        query.state,
        query.catalog,
        query.rules,
        object,
        after,
        scope,
    )?;
    Ok(!matched.contains(&pending.contributions[candidate]))
}
