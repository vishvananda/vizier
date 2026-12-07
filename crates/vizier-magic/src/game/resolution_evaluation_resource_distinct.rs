//! Each chosen permanent fills one distinct type slot. Choose a maximum
//! matching before proposing any of the sacrifices.

use crate::game::in_flight::{ObjectGroupChoiceSpec, ObjectGroupSelection};
use crate::game::{EngineFault, MagicEngine, ObjectGroupChoiceKind, query};
use crate::state::ZoneKind;
use vizier_content_magic::PermanentType;
use vizier_core::{ObjectId, PlayerId};

pub(super) struct Selection {
    pub(super) offer: ObjectGroupChoiceSpec,
    pub(super) chosen: Vec<ObjectId>,
    pub(super) total: usize,
}

const TYPES: [PermanentType; 3] = [
    PermanentType::Artifact,
    PermanentType::Creature,
    PermanentType::Land,
];
const MASKS: usize = 1 << TYPES.len();

pub(super) fn selection(
    view: &MagicEngine,
    source: ObjectId,
    player: PlayerId,
    prior: &[ObjectGroupSelection],
) -> Result<Selection, EngineFault> {
    let invalid = EngineFault::InvalidInFlightChoices;
    if prior.len() >= TYPES.len() {
        return Err(invalid);
    }
    let query = view.rules_query();
    let types = TYPES.map(|kind| view.pack.permanent_type_id(kind));
    let mut items = query
        .rules_objects_in(view.location(ZoneKind::Battlefield, None))
        .filter(|object| query.controller(*object) == Some(player))
        .filter_map(|object| {
            let mask = types.iter().enumerate().fold(0, |mask, (index, kind)| {
                mask | (usize::from(query::object_has_type(query, object, *kind)) << index)
            });
            (mask != 0).then_some((object, mask))
        })
        .collect::<Vec<_>>();
    items.sort_unstable_by_key(|&(object, _)| object);
    let mut counts = [0; MASKS];
    for &(_, mask) in &items {
        counts[mask] += 1;
    }
    // Bit i records a reachable assignment to exactly the slots in mask i.
    let mut reached = 1;
    let total = maximum(reached, &counts);
    let mut chosen = Vec::with_capacity(prior.len() + 1);
    for step in prior {
        let offer = offer(source, &items, &chosen, reached, &counts, total);
        let &[object] = step.objects.as_slice() else {
            return Err(invalid);
        };
        if !offer.same_selection_domain(&step.choice) || !offer.candidates.contains(&object) {
            return Err(invalid);
        }
        let index = items
            .binary_search_by_key(&object, |&(id, _)| id)
            .map_err(|_| invalid)?;
        let mask = items[index].1;
        reached = assign_one(reached, mask);
        counts[mask] -= 1;
        chosen.push(object);
    }
    if !prior.is_empty() && chosen.len() >= total {
        return Err(invalid);
    }
    Ok(Selection {
        offer: offer(source, &items, &chosen, reached, &counts, total),
        chosen,
        total,
    })
}

fn offer(
    source: ObjectId,
    items: &[(ObjectId, usize)],
    chosen: &[ObjectId],
    reached: u8,
    counts: &[usize; MASKS],
    total: usize,
) -> ObjectGroupChoiceSpec {
    // All eligible permanents with the same type mask have the same effect
    // on feasibility. Check the mask once even on a large battlefield.
    let eligible: [bool; MASKS] = std::array::from_fn(|mask| {
        if counts[mask] == 0 || chosen.len() == total {
            return false;
        }
        let mut remaining = *counts;
        remaining[mask] -= 1;
        let mandatory = assign_one(reached, mask);
        mandatory != 0 && maximum(mandatory, &remaining) == total
    });
    let candidates = items
        .iter()
        .filter_map(|&(object, mask)| {
            (eligible[mask] && !chosen.contains(&object)).then_some(object)
        })
        .collect::<Vec<_>>();
    let size = u32::from(!candidates.is_empty());
    ObjectGroupChoiceSpec {
        source: Some(source),
        kind: ObjectGroupChoiceKind::SacrificePermanents,
        minimum: size,
        maximum: size,
        ordered: false,
        candidates,
    }
}

fn assign_one(reached: u8, allowed: usize) -> u8 {
    let mut result = 0;
    for used in 0..MASKS {
        if reached & (1 << used) != 0 {
            for index in 0..TYPES.len() {
                let bit = 1 << index;
                if allowed & !used & bit != 0 {
                    result |= 1 << (used | bit);
                }
            }
        }
    }
    result
}

fn maximum(mut reached: u8, counts: &[usize; MASKS]) -> usize {
    for (mask, count) in counts.iter().copied().enumerate().skip(1) {
        for _ in 0..count.min(TYPES.len()) {
            reached |= assign_one(reached, mask);
        }
    }
    (0..MASKS)
        .filter(|mask| reached & (1 << mask) != 0)
        .map(|mask| mask.count_ones() as usize)
        .max()
        .unwrap_or(0)
}
