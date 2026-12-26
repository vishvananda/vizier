//! What the chosen objects of an activation cost must be together, as "two
//! cards that share a color" or "three cards with different names" (rule
//! 601.2h). The offers of the payment and the test of a named answer read the
//! same relation.
//!
//! Work, for `n` offered objects: each object's qualities are read once, and
//! each offer is one pass over the pool. An ability without the relation costs
//! one lookup of its traits.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::{AbilityTrait, CostObjectRelation};
use vizier_core::ObjectId;
use vizier_rules::ObjectQuality;

use crate::game::MagicEngine;
use crate::game::evaluator::{QualityValue, RuntimeQueries};
use crate::game::in_flight::InFlightSubject;
use crate::state::{ObjectReference, StackChoices};

fn of(engine: &MagicEngine, subject: InFlightSubject) -> Option<CostObjectRelation> {
    if !matches!(subject, InFlightSubject::ActivatedAbility(_)) {
        return None;
    }
    engine
        .ability_for_subject(subject)?
        .traits
        .iter()
        .find_map(|held| {
            if let AbilityTrait::ChosenCostObjects(relation) = held {
                Some(*relation)
            } else {
                None
            }
        })
}

fn values(
    engine: &MagicEngine,
    relation: CostObjectRelation,
    object: ObjectId,
) -> BTreeSet<QualityValue> {
    let quality = match relation {
        CostObjectRelation::ShareName | CostObjectRelation::DifferentNames => ObjectQuality::Name,
        CostObjectRelation::ShareColor => ObjectQuality::Color,
        CostObjectRelation::ShareCreatureType => ObjectQuality::CreatureType,
    };
    engine
        .rules_query()
        .object_qualities(&ObjectReference::Live(object), quality)
        .into_iter()
        .flatten()
        .collect()
}

fn live(choices: &StackChoices) -> impl Iterator<Item = ObjectId> + '_ {
    choices.ordered_objects.iter().filter_map(|reference| {
        if let ObjectReference::Live(object) = reference {
            Some(*object)
        } else {
            None
        }
    })
}

/// Whether the objects chosen so far can belong to one payment.
pub(super) fn holds(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> bool {
    let Some(relation) = of(engine, subject) else {
        return true;
    };
    let chosen = live(choices).map(|object| values(engine, relation, object));
    match relation {
        CostObjectRelation::ShareName
        | CostObjectRelation::ShareColor
        | CostObjectRelation::ShareCreatureType => chosen
            .reduce(|common, next| &common & &next)
            .is_none_or(|common| !common.is_empty()),
        // An object with no name differs from none (rule 201.2b).
        CostObjectRelation::DifferentNames => {
            let mut seen = BTreeSet::new();
            chosen
                .into_iter()
                .all(|names| !names.is_empty() && names.into_iter().all(|name| seen.insert(name)))
        }
    }
}

/// The offered objects that leave a payment of the whole printed number
/// possible after the objects that are chosen already.
pub(super) fn narrow(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
    offered: Vec<ObjectId>,
) -> Vec<ObjectId> {
    let Some(relation) = of(engine, subject) else {
        return offered;
    };
    let printed = engine
        .additional_costs_for_subject(subject, choices)
        .and_then(|costs| {
            super::additional_cost_object_choice_count(
                &costs,
                choices,
                engine.static_sacrifice_count(subject),
            )
        });
    let Some(printed) = printed else {
        return Vec::new();
    };
    if choices.ordered_objects.len() >= printed {
        return offered;
    }
    let held = live(choices).collect::<BTreeSet<_>>();
    let offered = offered
        .into_iter()
        .filter(|object| !held.contains(object))
        .collect::<Vec<_>>();
    let pool = offered
        .iter()
        .map(|object| (*object, values(engine, relation, *object)))
        .collect::<BTreeMap<_, _>>();
    let chosen = live(choices)
        .map(|object| values(engine, relation, object))
        .collect::<Vec<_>>();
    let open = printed - chosen.len();
    match relation {
        CostObjectRelation::ShareName
        | CostObjectRelation::ShareColor
        | CostObjectRelation::ShareCreatureType => {
            let common = chosen.into_iter().reduce(|common, next| &common & &next);
            let mut holders = BTreeMap::<&QualityValue, usize>::new();
            for value in pool.values().flatten() {
                *holders.entry(value).or_default() += 1;
            }
            offered
                .into_iter()
                .filter(|object| {
                    pool[object].iter().any(|value| {
                        common.as_ref().is_none_or(|common| common.contains(value))
                            && holders[value] >= open
                    })
                })
                .collect()
        }
        CostObjectRelation::DifferentNames => {
            let taken = chosen.into_iter().flatten().collect::<BTreeSet<_>>();
            let mut by_size = pool.values().collect::<Vec<_>>();
            by_size.sort_by_key(|names| names.len());
            offered
                .into_iter()
                .filter(|object| {
                    let own = &pool[object];
                    if own.is_empty() || !own.is_disjoint(&taken) {
                        return false;
                    }
                    let mut seen = &taken | own;
                    let mut further = 1;
                    for names in &by_size {
                        if further >= open {
                            break;
                        }
                        if !names.is_empty() && names.is_disjoint(&seen) {
                            seen.extend(names.iter().copied());
                            further += 1;
                        }
                    }
                    further >= open
                })
                .collect()
        }
    }
}
