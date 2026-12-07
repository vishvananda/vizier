//! Bind each static land sacrifice to its current subtype requirement.
use super::super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::{
    Color, ObjectReference, ObjectRole, StackChoices, TextWordSubstitution, ZoneKind,
};
use std::collections::BTreeSet;
use vizier_content_magic::{BasicLandType, ManaKind};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn words(substitutions: &[TextWordSubstitution]) -> (BasicLandType, ManaKind) {
    let land = crate::state::substitute_basic_land_type(BasicLandType::Swamp, substitutions);
    let mut color = Color::Black;
    for &substitution in substitutions {
        if let TextWordSubstitution::Color { from, to } = substitution
            && color == from
        {
            color = to;
        }
    }
    let kind = match color {
        Color::White => ManaKind::White,
        Color::Blue => ManaKind::Blue,
        Color::Black => ManaKind::Black,
        Color::Red => ManaKind::Red,
        Color::Green => ManaKind::Green,
    };
    (land, kind)
}

const LAND_TYPES: usize = BasicLandType::ALL.len();
const PRINTED_COST_BIT: u8 = 1 << LAND_TYPES;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::game) struct LandSacrifices([i64; LAND_TYPES]);

impl LandSacrifices {
    pub(in crate::game) fn add(&mut self, land: BasicLandType, count: i64) -> Option<()> {
        self.0
            .iter()
            .try_fold(count, |total, amount| total.checked_add(*amount))?;
        self.0[land.runtime_bit().trailing_zeros() as usize] += count;
        Some(())
    }

    pub(in crate::game) fn count(&self) -> usize {
        usize::try_from(self.0.iter().sum::<i64>()).unwrap_or(usize::MAX)
    }

    fn mask(&self, engine: &MagicEngine, player: PlayerId, object: ObjectId) -> u8 {
        let query = engine.rules_query();
        if !query.object(object).is_some_and(|state| {
            matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        }) || query.controller(object) != Some(player)
            || engine.selected_mana_activation_disposes(object)
        {
            return 0;
        }
        BasicLandType::ALL
            .into_iter()
            .zip(self.0)
            .fold(0, |mask, (land, count)| {
                if count > 0
                    && query
                        .object_has_basic_land_type(object, land)
                        .unwrap_or(false)
                {
                    mask | land.runtime_bit()
                } else {
                    mask
                }
            })
    }
}

struct Assignment {
    counts: LandSacrifices,
    selected: Vec<(ObjectId, u8)>,
    available: Vec<(ObjectId, u8)>,
}

impl Assignment {
    fn new(
        engine: &MagicEngine,
        player: PlayerId,
        subject: InFlightSubject,
        excluded: &[ObjectReference],
        selected: &[ObjectReference],
    ) -> Option<Self> {
        let counts = engine.static_land_sacrifices(subject);
        if selected.len() > counts.count() {
            return None;
        }
        let mut taken = BTreeSet::new();
        if counts.count() != 0 {
            taken.extend(excluded.iter().cloned());
        }
        let selected = selected
            .iter()
            .map(|reference| {
                let ObjectReference::Live(object) = reference else {
                    return None;
                };
                let mask = counts.mask(engine, player, *object);
                (mask != 0 && taken.insert(reference.clone())).then_some((*object, mask))
            })
            .collect::<Option<Vec<_>>>()?;
        let available = if counts.count() > selected.len() {
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .filter(|object| !taken.contains(&ObjectReference::Live(*object)))
                .filter_map(|object| {
                    let mask = counts.mask(engine, player, object);
                    (mask != 0).then_some((object, mask))
                })
                .collect()
        } else {
            Vec::new()
        };
        Some(Self {
            counts,
            selected,
            available,
        })
    }
}

/// Reserve the first objects, then use remaining capacity in region order.
/// Residual paths can reassign a multitype land without unpaying an earlier pick.
fn allocation(
    counts: &LandSacrifices,
    selected: &[(ObjectId, u8)],
    available: &[(ObjectId, u8)],
    printed: usize,
) -> Option<Vec<ObjectId>> {
    let total = counts.count().checked_add(printed)?;
    if total == 0 {
        return Some(Vec::new());
    }
    if total > selected.len() + available.len() {
        return None;
    }
    let capacity = counts
        .0
        .into_iter()
        .chain([i64::try_from(printed).ok()?])
        .collect::<Vec<_>>();
    let eligible = selected
        .iter()
        .chain(available)
        .map(|&(_, mask)| {
            (0..capacity.len())
                .filter(|&index| mask & (1 << index) != 0)
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let n = eligible.len();
    let pay = vizier_engine::payment::allocate(
        &capacity,
        &vec![1; n],
        &eligible,
        &(0..n).collect::<Vec<_>>(),
        &vec![false; n],
    )?;
    if pay.unpaid[..selected.len()]
        .iter()
        .any(|&amount| amount != 0)
    {
        return None;
    }
    let paid = selected
        .iter()
        .chain(available)
        .zip(pay.unpaid)
        .filter_map(|(&(id, _), unpaid)| (unpaid == 0).then_some(id))
        .collect::<Vec<_>>();
    (paid.len() == total).then_some(paid)
}

impl MagicEngine {
    pub(super) fn static_sacrifices_match(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        excluded: &[ObjectReference],
        selected: &[ObjectReference],
    ) -> bool {
        Assignment::new(self, player, subject, excluded, selected).is_some_and(|assignment| {
            assignment.counts.count() == selected.len()
                && allocation(&assignment.counts, &assignment.selected, &[], 0).is_some()
        })
    }

    pub(super) fn complete_static_sacrifices(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        choices: &StackChoices,
        printed: usize,
    ) -> Option<Vec<ObjectId>> {
        let (excluded, selected) = choices.ordered_objects.split_at_checked(printed)?;
        let assignment = Assignment::new(self, player, subject, excluded, selected)?;
        let mut paid = allocation(
            &assignment.counts,
            &assignment.selected,
            &assignment.available,
            0,
        )?;
        paid.drain(..selected.len());
        Some(paid)
    }

    pub(super) fn static_sacrifice_options(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        excluded: &[ObjectReference],
        selected: &[ObjectReference],
    ) -> Vec<ObjectId> {
        let Some(mut assignment) = Assignment::new(self, player, subject, excluded, selected)
        else {
            return Vec::new();
        };
        let mut by_mask = [None; 1 << LAND_TYPES];
        assignment
            .available
            .iter()
            .enumerate()
            .filter_map(|(index, &(object, mask))| {
                let valid = *by_mask[usize::from(mask)].get_or_insert_with(|| {
                    assignment.selected.push((object, mask));
                    let mut available = assignment.available.clone();
                    available.remove(index);
                    let valid = allocation(&assignment.counts, &assignment.selected, &available, 0)
                        .is_some();
                    assignment.selected.pop();
                    valid
                });
                valid.then_some(object)
            })
            .collect()
    }

    pub(super) fn static_and_printed_costs_have_completion(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        choices: &StackChoices,
        pending: &[ObjectId],
        printed: usize,
    ) -> bool {
        let Some(mut assignment) =
            Assignment::new(self, player, subject, &choices.ordered_objects, &[])
        else {
            return false;
        };
        let mut otherwise_printed = pending
            .iter()
            .copied()
            .filter(|object| {
                !choices
                    .ordered_objects
                    .contains(&ObjectReference::Live(*object))
            })
            .collect::<BTreeSet<_>>();
        for (object, mask) in &mut assignment.available {
            if otherwise_printed.remove(object) {
                *mask |= PRINTED_COST_BIT;
            }
        }
        assignment.available.extend(
            otherwise_printed
                .into_iter()
                .map(|object| (object, PRINTED_COST_BIT)),
        );
        allocation(&assignment.counts, &[], &assignment.available, printed).is_some()
    }
}
