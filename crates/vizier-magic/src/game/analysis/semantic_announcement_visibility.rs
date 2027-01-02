//! Public committed object-cost selections. Permission comes from the pinned
//! cost form, not from the mere existence of a visible selected object.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::MagicCost;

#[path = "semantic_bargain_selection.rs"]
mod bargain;
#[path = "semantic_behold_selection.rs"]
mod behold;
#[path = "semantic_cascade_selection.rs"]
mod cascade;
#[path = "semantic_casualty_selection.rs"]
mod casualty;
#[path = "semantic_chosen_attacking_selection.rs"]
mod chosen_attacking;
#[path = "semantic_chosen_movement_selection.rs"]
mod chosen_movement;
#[path = "semantic_conspire_selection.rs"]
mod conspire;
#[path = "semantic_emerge_selection.rs"]
mod emerge;
#[path = "semantic_escape_selection.rs"]
mod escape;
#[path = "semantic_kicker_selection.rs"]
mod kicker;
#[path = "semantic_meld_selection.rs"]
mod meld;
#[path = "semantic_squad_selection.rs"]
mod squad;
#[path = "semantic_teamwork_selection.rs"]
mod teamwork;
#[path = "semantic_web_slinging_selection.rs"]
mod web_slinging;
pub(super) fn public_trigger_selection(
    engine: &crate::MagicEngine,
    ability: &crate::state::StackAbilityState,
) -> bool {
    if crate::game::cipher::casting::public_selection(engine, ability)
        || cascade::public_trigger_selection(engine, ability)
        || public_exile_play_selection(engine, ability)
        || chosen_attacking::public_selection(engine, ability)
        || chosen_movement::public_selection(engine, ability)
        || meld::public_selection(engine, ability)
    {
        return true;
    }
    let [crate::state::TypedValue::Object(source)] = ability.captured.as_slice() else {
        return false;
    };
    ability.source == *source
        && engine
            .pack
            .catalog()
            .ability(ability.definition)
            .is_some_and(|definition| {
                definition.trigger.as_ref().is_some_and(|trigger| {
                    trigger.event == vizier_content_magic::TriggerEventKind::MiracleRevealed
                }) && crate::game::trigger_capture_schema::valid(
                    definition,
                    engine.pack.catalog(),
                    &ability.captured,
                )
            })
}
pub(super) fn public_object_selection(
    engine: &crate::MagicEngine,
    object: vizier_core::ObjectId,
) -> bool {
    // Optional-resolution prompts choose only their public stack occurrence (or
    // decline). They disclose no hand/library candidates, so both recipients
    // must retain that continuation even when only one can answer it.
    crate::game::optional_resolution::public_draw_choice(engine, object)
        || crate::game::optional_resolution::public_combat_damage_choice(engine, object).is_some()
        || crate::game::optional_resolution::public_token_choice(engine, object).is_some()
        || crate::game::optional_resolution::exile::choice(engine, object).is_some()
        || crate::game::optional_resolution::public_spell_copy_choice(engine, object).is_some()
        || crate::game::soulbond::public_choice(engine, object)
        || crate::game::aura_reattachment::current_choice(engine, object).is_some()
        || crate::game::resolution_evaluation::cloak_subset::pending(engine)
        || crate::game::resolution_evaluation::draw_cast::current_candidates(engine, object)
            .is_some()
        || crate::game::resolution_evaluation::cipher::pending(engine, object)
        || crate::game::cipher::casting::source(engine, object).is_some()
        || cascade::public_object_selection(engine, object)
        || crate::game::miracle::current_candidates(engine, object).is_some()
}

use crate::MagicEngine;
use crate::state::{
    LockedCost, ObjectReference, StackAbilityState, StackChoices, VisibilityPolicy, VisibilityScope,
};
use vizier_content_magic::AbilityDefinition;
use vizier_core::PlayerId;

/// `viewer` is the recipient of the export. `None` asks what every player can
/// name.
pub(super) fn public_activation_selection(
    engine: &MagicEngine,
    viewer: Option<PlayerId>,
    ability: &StackAbilityState,
) -> bool {
    if ability.kind != crate::state::StackAbilityKind::Activated {
        return false;
    }
    if cascade::public_activation_selection(engine, ability)
        || public_exile_play_selection(engine, ability)
        || meld::public_selection(engine, ability)
    {
        return true;
    }
    let Some(definition) = engine.card_pack().catalog().ability(ability.definition) else {
        return false;
    };
    if let Some(public) = random_discard_selection(
        engine,
        definition,
        ability.owner,
        &ability.choices,
        ability.activation_cost.as_ref(),
    ) {
        return public;
    }
    if let Some(original) = engine
        .active_flow()
        .stack
        .live_resolving()
        .filter(|object| {
            engine
                .stack_ability(*object)
                .is_some_and(|resolving| resolving.instance == ability.instance)
        })
        .and_then(|object| {
            crate::game::resolution_evaluation::public_coordinated_tap_receipt(
                engine,
                object,
                ability.program,
            )
        })
    {
        return original.ordered_objects.is_empty()
            || public_cost_selection(
                engine,
                viewer,
                definition,
                &original,
                ability.activation_cost.as_ref(),
            );
    }
    ability.activation_cost.is_some()
        && public_cost_selection(
            engine,
            viewer,
            definition,
            &ability.choices,
            ability.activation_cost.as_ref(),
        )
}

/// An unrevealed destination supplies no card. A public result supplies
/// exactly the card of the payer, in a public destination of the discard.
pub(super) fn random_discard_selection(
    engine: &MagicEngine,
    definition: &AbilityDefinition,
    owner: PlayerId,
    choices: &StackChoices,
    cost: Option<&LockedCost>,
) -> Option<bool> {
    use crate::game::random_discard::payment;
    if !payment::reads_result(engine.card_pack().catalog(), definition) {
        return None;
    }
    Some(
        cost.is_some_and(MagicCost::has_single_additional_object_cost)
            && match choices.ordered_objects.as_slice() {
                [] => true,
                [card] => payment::public_card(engine.rules_query(), owner, card),
                [_, _, ..] => false,
            },
    )
}

fn public_exile_play_selection(engine: &MagicEngine, ability: &StackAbilityState) -> bool {
    engine
        .active_flow()
        .stack
        .live_resolving()
        .is_some_and(|object| {
            engine
                .stack_ability(object)
                .is_some_and(|source| source.instance == ability.instance)
                && crate::game::resolution_evaluation::exile_play::public_receipt(
                    engine,
                    object,
                    ability.program,
                    &ability.choices,
                )
        })
}

pub(super) fn public_spell_selection(
    engine: &MagicEngine,
    viewer: Option<PlayerId>,
    object: &crate::state::ObjectState,
    choices: &StackChoices,
) -> bool {
    if let crate::state::ObjectRole::Spell(spell) = &object.role
        && crate::game::resolution_evaluation::exile_play::public_receipt(
            engine,
            object.id,
            spell.program,
            choices,
        )
    {
        return true;
    }
    if let crate::state::ObjectRole::Spell(spell) = &object.role
        && let Some(original) = crate::game::resolution_evaluation::public_coordinated_tap_receipt(
            engine,
            object.id,
            spell.program,
        )
    {
        return original.ordered_objects.is_empty()
            || engine.spell_ability(object.id).is_some_and(|definition| {
                public_cost_selection(engine, viewer, definition, &original, Some(&spell.cost))
            });
    }
    if let crate::state::ObjectRole::Spell(spell) = &object.role
        && let Some(original) =
            crate::game::each_player_put_permanent::public_entry_receipt(engine, object.id, choices)
    {
        return original.ordered_objects.is_empty()
            || engine.spell_ability(object.id).is_some_and(|definition| {
                public_cost_selection(engine, viewer, definition, &original, Some(&spell.cost))
            });
    }
    if public_object_selection(engine, object.id)
        || bargain::public_selection(engine, object, choices)
        || teamwork::public_selection(engine, object, choices)
        || casualty::public_selection(engine, object, choices)
        || conspire::public_selection(engine, object, choices)
        || emerge::public_selection(engine, object, choices)
        || kicker::public_selection(engine, object, choices)
        || web_slinging::public_selection(engine, object, choices)
    {
        return true;
    }
    if copied_public_selection(engine, object, choices) {
        return true;
    }
    if squad::public_selection(engine, object, choices)
        || crate::game::graveyard_cast_discard_recipient::public_selection(engine, object, choices)
        || escape::public_selection(engine, object, choices)
        || super::super::sneak_recipient::public_selection(engine, object, choices)
        || public_evoke_selection(engine, object, choices)
        || public_alternative_selection(engine, viewer, object, choices)
        || crate::game::blitz_recipient::public_selection(engine, object, choices)
        || public_added_cost_selection(engine, object, choices)
    {
        return true;
    }
    engine
        .spell_ability(object.id)
        .or_else(|| {
            // A retained public spell carries its own pinned face. It is no
            // longer a live object, so no current-object lookup may supply it.
            let card = object.representation.card_like()?;
            engine
                .pack
                .spell_ability_definition_for_face(card.face.face)
        })
        .is_some_and(|definition| {
            let cost = match &object.role {
                crate::state::ObjectRole::Spell(spell) => Some(&spell.cost),
                crate::state::ObjectRole::ZoneCard
                | crate::state::ObjectRole::Permanent(_)
                | crate::state::ObjectRole::StackAbility(_)
                | crate::state::ObjectRole::InherentAbility(_)
                | crate::state::ObjectRole::Emblem { .. } => None,
            };
            public_cost_selection(engine, viewer, definition, choices, cost)
                || crate::game::destruction_life_payment::valid_payment_choices(engine, object.id, choices)
                || matches!(&object.role, crate::state::ObjectRole::Spell(spell)
                    if crate::game::amass::public_spell_selection(engine, definition, choices, spell.controller))
        })
}

/// A copy of a spell has the objects that paid the costs of the original
/// (rule 707.10) and paid nothing itself, so no cost of its own names them.
/// Each object that every player can name stays named.
fn copied_public_selection(
    engine: &MagicEngine,
    object: &crate::state::ObjectState,
    choices: &StackChoices,
) -> bool {
    let crate::state::ObjectRole::Spell(spell) = &object.role else {
        return false;
    };
    spell.cast_via == crate::state::CastMethod::Copy
        && spell.choices == *choices
        && !choices.ordered_objects.is_empty()
        && choices.ordered_objects.len() <= crate::MAX_ENUMERATED_OBJECT_POSITIONS
        && choices
            .ordered_objects
            .iter()
            .all(|reference| public_cost_object(engine, reference))
}

fn public_evoke_selection(
    engine: &MagicEngine,
    object: &crate::state::ObjectState,
    choices: &StackChoices,
) -> bool {
    let crate::state::ObjectRole::Spell(spell) = &object.role else {
        return false;
    };
    let [ObjectReference::LastKnown(id)] = choices.ordered_objects.as_slice() else {
        return false;
    };
    choices.evoked
        && spell.choices == *choices
        && spell.cost.has_single_additional_object_cost()
        && object
            .representation
            .card_like()
            .and_then(crate::state::CardLikeRepresentation::card_definition)
            .and_then(|card| engine.pack.default_face(card))
            .is_some_and(|face| {
                face.evoke_cost.is_some()
                    && matches!(
                        face.evoke_additional_costs.as_slice(),
                        [vizier_content_magic::AdditionalCostDefinition::ExileCardFromHand { .. }]
                    )
            })
        && engine.public_hand_exile_cost_snapshot(*id)
}

/// The objects that paid a printed alternative cost (CR 118.9). A permanent
/// spell has no spell ability, so the list comes from the card's alternative.
fn public_alternative_selection(
    engine: &MagicEngine,
    viewer: Option<PlayerId>,
    object: &crate::state::ObjectState,
    choices: &StackChoices,
) -> bool {
    let crate::state::ObjectRole::Spell(spell) = &object.role else {
        return false;
    };
    if spell.choices != *choices {
        return false;
    }
    let Some(card) = object.representation.card_like() else {
        return false;
    };
    let printed = engine
        .pack
        .spell_ability_definition_for_face(card.face.face);
    let (mut definition, parts) = if spell.choices.surged.is_paid() {
        let Some(alternative) = card
            .card_definition()
            .and_then(|definition| crate::game::surge::ability_of(&engine.pack, definition))
        else {
            return false;
        };
        (alternative.clone(), alternative.additional_costs.as_slice())
    } else {
        let parts = crate::game::flashback::paid_parts(&engine.pack, spell, card.face.face);
        let Some(printed) = printed.filter(|_| !parts.is_empty()) else {
            return false;
        };
        (printed.clone(), parts)
    };
    definition.additional_costs = printed
        .map(|printed| printed.additional_costs.clone())
        .unwrap_or_default();
    definition.additional_costs.extend_from_slice(parts);
    public_cost_selection(engine, viewer, &definition, choices, Some(&spell.cost))
}

/// The buyback components of the face that owns this spell ability
/// (rule 702.27a).
fn buyback_costs<'a>(
    engine: &'a MagicEngine,
    definition: &AbilityDefinition,
) -> &'a [vizier_content_magic::AdditionalCostDefinition] {
    let face = match definition.owner {
        vizier_content_magic::AbilityOwner::Face(face) => engine.pack.catalog().face(face),
        vizier_content_magic::AbilityOwner::Token(_) => None,
    };
    face.and_then(|face| face.buyback.as_ref())
        .map_or(&[], |buyback| buyback.additional_costs.as_slice())
}

/// A permanent spell without a spell ability has only the costs that a
/// permission or a rule added to its cast. Each chosen object is then a paid
/// cost object, and a public one can be named (rule 601.2h).
fn public_added_cost_selection(
    engine: &MagicEngine,
    object: &crate::state::ObjectState,
    choices: &StackChoices,
) -> bool {
    let crate::state::ObjectRole::Spell(spell) = &object.role else {
        return false;
    };
    let selected = &choices.ordered_objects;
    // The card's own permission to cast it from a graveyard names its costs,
    // also those that take no object, such as a payment of life.
    let permitted = object.representation.card_like().is_some_and(|card| {
        let costs =
            crate::game::play_permission::own_graveyard_costs(engine, spell, card.face.face);
        !costs.is_empty()
            && crate::game::additional_cost::additional_cost_object_choice_count(costs, choices, 0)
                == Some(selected.len())
            && spell.cost.additional_object_cost_group_count(
                vizier_content_magic::ActivationSourceDisposition::None,
            ) == Some(costs.len())
    });
    // A cost that the print does not name was added to the cast.
    object.representation.card_like().is_some_and(|card| {
        engine
            .pack
            .spell_ability_definition_for_face(card.face.face)
            .is_none_or(|printed| printed.additional_costs.len() < selected.len())
    }) && spell.choices == *choices
        && !selected.is_empty()
        && selected.len() <= crate::MAX_ENUMERATED_OBJECT_POSITIONS
        // One cost can name several objects: "exile four other cards".
        && (permitted
            || spell
                .cost
                .additional_object_cost_group_count(
                    vizier_content_magic::ActivationSourceDisposition::None,
                )
                .is_some_and(|groups| groups <= selected.len()))
        && selected.iter().enumerate().all(|(index, reference)| {
            !selected[..index].contains(reference) && public_cost_object(engine, reference)
        })
}

fn public_cost_selection(
    engine: &MagicEngine,
    viewer: Option<PlayerId>,
    definition: &AbilityDefinition,
    choices: &StackChoices,
    cost: Option<&LockedCost>,
) -> bool {
    let selected = &choices.ordered_objects;
    let mut additional_costs = definition.additional_costs.clone();
    if let Some(cost) = definition
        .mode_choice
        .as_ref()
        .and_then(|choice| crate::game::entwine::selected_mode_cost(choice, choices))
    {
        additional_costs.extend_from_slice(&cost.additional_costs);
    }
    if let Some(cost) = definition
        .mode_choice
        .as_ref()
        .and_then(|choice| crate::game::casting_branch::selected_mode_cost(choice, choices))
    {
        additional_costs.extend_from_slice(&cost.additional_costs);
    }
    if let Some(choice) = &definition.mode_choice {
        crate::game::escalate::append_costs(choice, choices, &mut additional_costs);
    }
    if choices.buyback_paid {
        additional_costs.extend_from_slice(buyback_costs(engine, definition));
    }
    if crate::game::replicate::append_parts(engine, choices, &mut additional_costs).is_none() {
        return false;
    }
    if crate::game::splice::append_additional_costs(engine, choices, &mut additional_costs)
        .is_none()
    {
        return false;
    }
    // The payment took the announced number of a counted cost.
    if crate::game::additional_cost::discard_x::expand(&mut additional_costs, choices).is_none() {
        return false;
    }
    if crate::game::additional_cost::counted::expand(&mut additional_costs, choices).is_none() {
        return false;
    }
    let printed = crate::game::additional_cost::additional_cost_object_choice_count(
        &additional_costs,
        choices,
        0,
    );
    let fixed = printed == Some(selected.len());
    let source_disposition = definition.activation.as_ref().map_or(
        vizier_content_magic::ActivationSourceDisposition::None,
        |activation| activation.source_disposition,
    );
    let runtime = cost
        .and_then(|cost| cost.additional_object_cost_group_count(source_disposition))
        .and_then(|groups| groups.checked_sub(additional_costs.len()));
    // Native Additional stages count printed cost groups plus runtime-added
    // individual sacrifices, independently of source disposition. A variable
    // printed group need not contain exactly one selected object.
    let recorded_objects = no_resolution_selection(definition)
        && runtime.is_some_and(|extra| {
            if matches!(
                additional_costs.as_slice(),
                [vizier_content_magic::AdditionalCostDefinition::SacrificeAnyNumber(_)]
            ) {
                extra <= selected.len()
            } else {
                extra > 0
                    && crate::game::additional_cost::additional_cost_object_choice_count(
                        &additional_costs,
                        choices,
                        extra,
                    )
                    .and_then(|count| count.checked_add(extra))
                        == Some(selected.len())
            }
        });
    // Crew stores a variable number of public cost objects. Their power and
    // controller were checked when paid; those facts may change while the
    // ability remains on the stack. Do not revalidate its historical payment
    // against current characteristics or grant later resolution selections.
    let crew = matches!(additional_costs.as_slice(),
        [vizier_content_magic::AdditionalCostDefinition::TapCreaturesTotalPower { minimum_power, .. }]
            if *minimum_power > 0)
        && no_resolution_selection(definition);
    let behold = matches!(
        additional_costs.as_slice(),
        [vizier_content_magic::AdditionalCostDefinition::Behold { .. }]
    );
    // A revealed card stays in its hand. Every player saw it, and a root that
    // a recipient graph rebuilt knows that of its viewer alone (rule 701.20a).
    let reveals = matches!(
        additional_costs.as_slice(),
        [vizier_content_magic::AdditionalCostDefinition::RevealCardsFromHand { .. }]
    );
    // Each occurrence pays one counter, so a public permanent may occur more
    // than once. The exact announced count remains checked above.
    let repeated_counters = matches!(
        additional_costs.as_slice(),
        [
            vizier_content_magic::AdditionalCostDefinition::RemoveCounters { .. }
                | vizier_content_magic::AdditionalCostDefinition::RemoveCountersExact { .. }
        ]
    );
    let implicit_attachment = matches!(
        additional_costs.as_slice(),
        [vizier_content_magic::AdditionalCostDefinition::TapAttachedPermanent]
    ) && selected.len() == 1
        && no_resolution_selection(definition);
    (fixed || crew || recorded_objects || implicit_attachment)
        && !selected.is_empty()
        && selected.len() <= crate::MAX_ENUMERATED_OBJECT_POSITIONS
        && selected.iter().enumerate().all(|(index, reference)| {
            (!selected[..index].contains(reference)
                || repeated_counters
                || (behold && index > 0 && !selected[1..index].contains(reference)))
                && (public_cost_object(engine, reference)
                    || ((reveals || behold && index == 0)
                        && behold::public_revealed_witness(engine, viewer, reference)))
        })
}

fn no_resolution_selection(definition: &AbilityDefinition) -> bool {
    definition.resolution_object_choice.is_none()
        && definition.resolution_sacrifice.is_none()
        && definition.resolution_payment.is_none()
        && definition.resolution_number_choice.is_none()
        && definition.resolution_subgame.is_none()
        && definition.resolution_objects.is_empty()
}

fn public_cost_object(engine: &MagicEngine, reference: &ObjectReference) -> bool {
    let query = engine.rules_query();
    let mut reference = reference.clone();
    if query.resume_information_reference(&mut reference).is_none() {
        return false;
    }
    match reference {
        ObjectReference::LastKnown(id) => {
            query
                .last_known(id)
                .is_some_and(|snapshot| snapshot.visibility == VisibilityScope::Public)
                || engine.public_discard_cost_snapshot(id)
                || engine.public_printed_hand_cost_snapshot(id)
                || engine.public_beheld_hand_snapshot(id)
        }
        ObjectReference::Live(id) => query.object(id).is_some_and(|object| {
            object.location.container.is_none()
                && query
                    .active_game()
                    .regions
                    .get(object.location.region)
                    .is_some_and(|region| region.visibility == VisibilityPolicy::Public)
        }),
    }
}

#[cfg(test)]
#[path = "semantic_announcement_visibility_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "semantic_announcement_recorded_cost_tests.rs"]
mod recorded_costs;
