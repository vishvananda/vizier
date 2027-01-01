//! Explicit definition-bearing fields; new canonical fields require review.
use super::DefinitionRow;
use crate::{CardDefinition, FaceDefinition, TokenDefinition};

pub(super) fn card(value: &CardDefinition, add: &mut impl FnMut(DefinitionRow)) {
    let CardDefinition {
        id: _,
        oracle_id: _,
        local_id: _,
        original_set_codes: _,
        name: _,
        layout: _,
        faces,
        default_face,
        color_identity: _,
        color_identity_is_explicit: _,
        produced_mana: _,
        components,
        printing,
        keywords: _,
        deck_restrictions: _,
        casting_restrictions: _,
    } = value;
    for &face in faces {
        add(DefinitionRow::Face(face));
    }
    add(DefinitionRow::Face(*default_face));
    for &component in components {
        add(DefinitionRow::Component(component));
    }
    add(DefinitionRow::Printing(*printing));
}

pub(super) fn face(value: &FaceDefinition, add: &mut impl FnMut(DefinitionRow)) {
    let FaceDefinition {
        id: _,
        card,
        oracle_id: _,
        name: _,
        mana_cost,
        kicker_cost,
        kicker_additional_costs: _,
        gift: _,
        bestow_cost,
        buyback,
        evoke_cost,
        evoke_additional_costs: _,
        sneak_cost,
        flashback_cost,
        // Cost parts hold no catalog rows.
        flashback_additional_costs: _,
        harmonize_cost,
        mayhem,
        freerunning_cost,
        freerunning_additional_costs: _,
        spectacle_cost,
        prowl_cost,
        prowl_ordinal: _,
        freerunning_ordinal: _,
        spectacle_ordinal: _,
        disturb_cost,
        converted_cast_cost,
        converted_cast_ordinal: _,
        escape,
        suspend,
        madness_cost,
        miracle_cost,
        graveyard_discard_permission: _,
        mutate,
        splice,
        colors: _,
        colors_are_explicit: _,
        color_indicator: _,
        produced_mana: _,
        type_line: _,
        power: _,
        toughness: _,
        loyalty: _,
        defense: _,
        abilities,
        keywords: _,
        keyword_ordinals: _,
    } = value;
    add(DefinitionRow::Card(*card));
    add(DefinitionRow::Cost(*mana_cost));
    for cost in [
        *bestow_cost,
        *evoke_cost,
        *sneak_cost,
        *flashback_cost,
        *harmonize_cost,
        *freerunning_cost,
        *spectacle_cost,
        *prowl_cost,
        *disturb_cost,
        *converted_cast_cost,
        *madness_cost,
        *miracle_cost,
        kicker_cost.as_ref().map(|c| c.mana_cost),
        kicker_cost.as_ref().and_then(|c| c.second),
        buyback.as_ref().map(|c| c.mana_cost),
        mayhem.as_ref().and_then(|c| c.cost),
        escape.as_ref().map(|c| c.cost),
        suspend.as_ref().map(|c| c.cost),
        mutate.as_ref().map(|c| c.cost),
    ]
    .into_iter()
    .flatten()
    {
        add(DefinitionRow::Cost(cost));
    }
    for entry in splice {
        add(DefinitionRow::Cost(entry.cost));
    }
    for &ability in abilities {
        add(DefinitionRow::Ability(ability));
    }
}

pub(super) fn token(value: &TokenDefinition, add: &mut impl FnMut(DefinitionRow)) {
    let TokenDefinition {
        transform_into,
        id: _,
        name: _,
        mana_cost,
        colors: _,
        printed_colors: _,
        type_line: _,
        power: _,
        toughness: _,
        loyalty: _,
        abilities,
        keywords: _,
        abilities_as_sentence: _,
        self_reference_is_creature: _,
        copy_changes: _,
    } = value;
    add(DefinitionRow::Cost(*mana_cost));
    if let Some(back) = transform_into {
        add(DefinitionRow::Token(*back));
    }
    for &ability in abilities {
        add(DefinitionRow::Ability(ability));
    }
}
