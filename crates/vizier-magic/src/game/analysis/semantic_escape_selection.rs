//! Escape's public payment references are pinned to its actual cast provenance.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::MagicEngine;
use crate::state::MagicCost as _;
use crate::state::{
    CastMethod, ObjectReference, ObjectRole, ObjectState, StackChoices, VisibilityScope, ZoneKind,
};

pub(super) fn public_selection(
    engine: &MagicEngine,
    object: &ObjectState,
    choices: &StackChoices,
) -> bool {
    let spell = match &object.role {
        ObjectRole::Spell(spell) => spell,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return false,
    };
    if spell.cast_via != CastMethod::Alternative(crate::game::escape::ESCAPE_CAST)
        || spell.choices != *choices
    {
        return false;
    }
    let face = object
        .representation
        .card_like()
        .and_then(crate::state::CardLikeRepresentation::card_definition)
        .and_then(|card| engine.pack.default_face(card));
    // The spell no longer carries the graveyard grant. The announced
    // ability, when present, determines the number of public exiles.
    if let Some(id) = choices.offered
        && let Some(price) = face
            .and_then(|face| crate::game::casting_abilities::named_escape(&engine.pack, face, id))
    {
        return public_exile_selection(engine, object, choices, usize::from(price.exile_count));
    }
    let count = match face.and_then(|face| face.escape.as_ref()) {
        Some(escape) => usize::from(escape.exile_count),
        // A granted escape stays with the card, not with its spell, so the
        // selection states how many cards it exiled.
        None if engine.pack.rules_graveyard_cards() => {
            let Some(groups) = spell.cost.additional_object_cost_group_count(
                vizier_content_magic::ActivationSourceDisposition::None,
            ) else {
                return false;
            };
            (choices.ordered_objects.len() + 1).saturating_sub(groups)
        }
        None => return false,
    };
    public_exile_selection(engine, object, choices, count)
}

pub(super) fn public_exile_selection(
    engine: &MagicEngine,
    object: &ObjectState,
    choices: &StackChoices,
    count: usize,
) -> bool {
    let spell = match &object.role {
        ObjectRole::Spell(spell) => spell,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return false,
    };
    if spell.choices != *choices {
        return false;
    }
    let Some(groups) = spell.cost.additional_object_cost_group_count(
        vizier_content_magic::ActivationSourceDisposition::None,
    ) else {
        return false;
    };
    if count == 0
        || groups == 0
        || count.checked_add(groups).and_then(|n| n.checked_sub(1))
            != Some(choices.ordered_objects.len())
    {
        return false;
    }
    choices
        .ordered_objects
        .iter()
        .enumerate()
        .all(|(index, reference)| {
            if choices.ordered_objects[..index].contains(reference)
                || !super::public_cost_object(engine, reference)
            {
                return false;
            }
            if index >= count {
                return true;
            } // Public runtime-added sacrifice tax.
            let id = match reference {
                ObjectReference::LastKnown(id) => *id,
                ObjectReference::Live(_) => return false,
            };
            engine.rules_query().last_known(id).is_some_and(|snapshot| {
                snapshot.visibility == VisibilityScope::Public
                    && snapshot.effective_owner == spell.controller
                    && snapshot
                        .object
                        .representation
                        .card_like()
                        .zip(object.representation.card_like())
                        .is_some_and(|(paid, source)| {
                            !paid.components().is_empty()
                                && !source.components().is_empty()
                                && paid
                                    .components()
                                    .iter()
                                    .all(|component| !source.components().contains(component))
                        })
                    && snapshot.object.location
                        == engine.location(ZoneKind::Graveyard, Some(spell.controller))
            })
        })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::game::escape::tests::{FILLER, SPELL, fixture};
    use crate::game::test_support::{Driver, object_in};
    use crate::{MagicCommand, MagicOutcome, ManaPaymentChoice, PaymentSelection};
    use vizier_core::PlayerId;

    pub(crate) fn escape_public_payment_requires_exact_cast_cost_and_other_card_snapshot() {
        let mut engine = fixture();
        let player = PlayerId(1);
        let source = object_in(&engine, Some(player), ZoneKind::Graveyard, SPELL);
        let own = object_in(&engine, Some(player), ZoneKind::Graveyard, FILLER);
        let mut driver = Driver::new();
        let MagicOutcome::SuspendedPayment(pending) = driver.submit(
            &mut engine,
            player,
            MagicCommand::CastSpell { object: source },
            String::new(),
        ) else {
            panic!("payment")
        };
        driver.commit(
            &mut engine,
            player,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: ManaPaymentChoice::Pay(PaymentSelection {
                    sacrifices: vec![own],
                    ..Default::default()
                }),
            },
        );
        let object = engine
            .state
            .active_object(engine.stack_objects()[0])
            .unwrap()
            .clone();
        let ObjectRole::Spell(spell) = &object.role else {
            panic!("spell")
        };
        assert!(public_selection(&engine, &object, &spell.choices));
        let choices = spell.choices.clone();
        for modification in 0..4 {
            let mut changed = object.clone();
            let ObjectRole::Spell(spell) = &mut changed.role else {
                panic!("spell")
            };
            match modification {
                0 => spell.cast_via = CastMethod::Normal,
                1 => spell.cost.calculation_order.clear(),
                2 => spell.controller = PlayerId(2),
                _ => spell.choices.ordered_objects.clear(),
            }
            let selected = spell.choices.clone();
            assert!(!public_selection(&engine, &changed, &selected));
        }
        let source_snapshot = engine
            .state
            .last_known
            .iter()
            .find(|(_, row)| row.object.id == source)
            .unwrap()
            .0;
        let mut changed = object.clone();
        let ObjectRole::Spell(spell) = &mut changed.role else {
            panic!("spell")
        };
        spell.choices.ordered_objects = vec![ObjectReference::LastKnown(source_snapshot)];
        let selected = spell.choices.clone();
        assert!(!public_selection(&engine, &changed, &selected));
        assert!(!public_selection(
            &engine,
            &object,
            &StackChoices::default()
        ));
        assert!(public_selection(&engine, &object, &choices));
    }
}
