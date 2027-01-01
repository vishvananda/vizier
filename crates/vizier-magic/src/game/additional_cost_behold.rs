//! One eligibility owner for Behold's payment, timing permission and public offers.
#[cfg(test)]
#[path = "additional_cost_behold_tests.rs"]
pub(in crate::game) mod tests;
use super::super::MagicEngine;
use super::super::in_flight::InFlightSubject;
use crate::state::{ObjectReference, ObjectRole, StackChoices, ZoneKind};
use vizier_content_magic::{AdditionalCostDefinition, BeholdQuality};
use vizier_core::{ObjectId, PlayerId};

impl MagicEngine {
    #[inline(never)]
    pub(in crate::game) fn lock_cast_reveals(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        choices: &mut StackChoices,
    ) -> Option<Vec<ObjectId>> {
        lock_reveals(self, player, subject, choices)
    }
}

pub(in crate::game) fn matches(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    quality: BeholdQuality,
    object: ObjectId,
) -> bool {
    if object == subject.object() || engine.selected_mana_activation_disposes(object) {
        return false;
    }
    let query = engine.rules_query();
    let Some(value) = query.object(object) else {
        return false;
    };
    // A reveal names a card from hand alone.
    let hand_only = engine.ability_for_subject(subject).is_some_and(|ability| {
        ability.additional_costs.iter().any(|cost| {
            // The printed optional part is still wrapped at candidate
            // enumeration, even when the payment list has expanded it.
            let cost = if let AdditionalCostDefinition::Counted { each, .. } = cost {
                each.as_ref()
            } else {
                cost
            };
            matches!(
                cost,
                AdditionalCostDefinition::Behold {
                    hand_only: true,
                    ..
                }
            )
        })
    });
    let controlled = !hand_only
        && matches!(&value.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        && query.current_controller(object) == Ok(Some(player));
    let card = value.representation.card_like().is_some();
    let elsewhere = card
        && match quality {
            BeholdQuality::Subtype(_) | BeholdQuality::Creature => {
                engine.object_in_player_region(object, ZoneKind::Hand, player)
            }
            BeholdQuality::CreatureOrWarped => {
                crate::game::warp::exiled_by_warp(engine, object, player).is_some()
            }
        };
    (controlled || elsewhere)
        && query
            .current_characteristics_shared(object)
            .is_ok_and(|current| match quality {
                BeholdQuality::Subtype(subtype) => current.type_line.subtypes.contains(&subtype),
                BeholdQuality::Creature | BeholdQuality::CreatureOrWarped => {
                    let types = &engine.pack.catalog().registries.card_types;
                    types
                        .id_for("Creature")
                        .is_some_and(|kind| current.type_line.card_types.contains(&kind))
                }
            })
}

pub(in crate::game) fn candidates(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    quality: BeholdQuality,
) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .chain(engine.objects_in(match quality {
            BeholdQuality::Subtype(_) | BeholdQuality::Creature => {
                engine.location(ZoneKind::Hand, Some(player))
            }
            BeholdQuality::CreatureOrWarped => engine.location(ZoneKind::Exile, None),
        }))
        .copied()
        .filter(|object| matches(engine, player, subject, quality, *object))
        .collect()
}

pub(in crate::game) fn can_offer_flash(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
) -> bool {
    let subject = InFlightSubject::Cast(object);
    engine.ability_for_subject(subject).is_some_and(|ability| {
        ability.additional_costs.iter().any(|cost| {
            matches!(cost, AdditionalCostDefinition::Behold { quality, grants_flash: true, .. }
                if !candidates(engine, player, subject, *quality).is_empty())
        })
    })
}

pub(in crate::game) fn surcharge(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> u16 {
    if choices.ordered_objects.len() > engine.static_sacrifice_count(subject) {
        return 0;
    }
    engine
        .ability_for_subject(subject)
        .and_then(|ability| {
            ability.additional_costs.iter().find_map(|cost| {
                if let AdditionalCostDefinition::Behold { or_pay, .. } = cost {
                    *or_pay
                } else {
                    None
                }
            })
        })
        .unwrap_or(0)
}

/// Announcement admission asks whether either route can complete; commitment
/// quotes the actual election and never substitutes this prospective witness.
pub(in crate::game) fn preflight_choices(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> StackChoices {
    let mut prospective = choices.clone();
    if prospective.ordered_objects.is_empty()
        && let Some(ability) = engine.ability_for_subject(subject)
        && let [AdditionalCostDefinition::Behold { quality, .. }] =
            ability.additional_costs.as_slice()
        && let Some(witness) = candidates(engine, player, subject, *quality).first()
        && let Some(sacrifices) = engine.complete_static_sacrifices(player, subject, choices, 0)
    {
        prospective
            .ordered_objects
            .push(ObjectReference::Live(*witness));
        prospective
            .ordered_objects
            .extend(sacrifices.into_iter().map(ObjectReference::Live));
    }
    prospective
}

/// A committed optional reveal has the same witness as the mandatory
/// cost. Keep selection and later public history on the same predicate.
pub(in crate::game) fn paid_witness(
    costs: &[AdditionalCostDefinition],
    choices: &StackChoices,
) -> bool {
    let mut paid = std::borrow::Cow::Borrowed(costs);
    if costs
        .iter()
        .any(|cost| matches!(cost, AdditionalCostDefinition::Counted { .. }))
        && super::counted::expand(paid.to_mut(), choices).is_none()
    {
        return false;
    }
    matches!(
        paid.as_ref(),
        [AdditionalCostDefinition::Behold { exiled: false, .. }]
    )
}

fn hand_reveal(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<ObjectId> {
    // The chosen form of a branching spell can be what beholds.
    let printed = engine
        .ability_for_subject(subject)?
        .additional_costs
        .as_slice();
    let costs = super::super::casting_branch::selected_cost(engine, subject, choices)
        .filter(|_| printed.is_empty())
        .map_or(printed, |cost| cost.additional_costs.as_slice());
    if !paid_witness(costs, choices) {
        return None;
    }
    if choices.ordered_objects.len() <= engine.static_sacrifice_count(subject) {
        return None;
    }
    let ObjectReference::Live(object) = choices.ordered_objects.first()? else {
        return None;
    };
    engine
        .object_in_player_region(*object, ZoneKind::Hand, player)
        .then_some(*object)
}

pub(in crate::game) fn lock_reveals(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &mut StackChoices,
) -> Option<Vec<ObjectId>> {
    let mut reveals = if engine.pack.has_splice() && choices.extras.is_some() {
        super::super::splice::lock(engine, subject, choices)?
    } else {
        Vec::new()
    };
    reveals.extend(hand_reveal(engine, player, subject, choices));
    Some(reveals)
}

pub(super) fn lock_reused_witness(
    costs: &[AdditionalCostDefinition],
    choices: &StackChoices,
    locked: &mut StackChoices,
    printed_count: usize,
) {
    if printed_count == 0
        || !matches!(
            costs,
            [AdditionalCostDefinition::Behold { exiled: false, .. }]
        )
    {
        return;
    }
    if let Some(index) = choices.ordered_objects[1..]
        .iter()
        .position(|reference| *reference == choices.ordered_objects[0])
    {
        locked.ordered_objects[0] = locked.ordered_objects[index + 1].clone();
    }
}

/// Witnesses precede runtime sacrifices. A witness consumes no resource, so
/// that same permanent may also be sacrificed to another cost.
pub(in crate::game) fn pending_objects(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    quality: BeholdQuality,
    choices: &StackChoices,
) -> Vec<ObjectId> {
    let first_is_witness = choices.ordered_objects.first().is_some_and(|reference| {
        matches!(reference, ObjectReference::Live(object) if matches(engine, player, subject, quality, *object))
    });
    let mut objects = engine.static_sacrifice_options(
        player,
        subject,
        &[],
        &choices.ordered_objects[usize::from(first_is_witness)..],
    );
    if choices.ordered_objects.is_empty() {
        objects.extend(candidates(engine, player, subject, quality));
    }
    // Preserve region order across recipient-root allocator rebinding.
    let mut seen = std::collections::BTreeSet::new();
    objects.retain(|object| seen.insert(*object));
    objects
}

pub(in crate::game) fn has_completion(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    quality: BeholdQuality,
    choices: &StackChoices,
) -> bool {
    let mut routes = vec![choices.clone()];
    if choices.ordered_objects.is_empty() {
        routes.extend(
            candidates(engine, player, subject, quality)
                .into_iter()
                .map(|witness| {
                    let mut route = choices.clone();
                    route.ordered_objects.push(ObjectReference::Live(witness));
                    route
                }),
        );
    }
    routes.into_iter().any(|mut route| {
        let first_is_witness = route.ordered_objects.first().is_some_and(|reference| {
            matches!(reference, ObjectReference::Live(object) if matches(engine, player, subject, quality, *object))
        });
        let mut static_choices = route.clone();
        if first_is_witness { static_choices.ordered_objects.remove(0); }
        let Some(available) = engine.complete_static_sacrifices(player, subject, &static_choices, 0) else {
            return false;
        };
        route.ordered_objects.extend(available.into_iter().map(ObjectReference::Live));
        engine.additional_costs_satisfied(player, subject, &route)
    })
}
