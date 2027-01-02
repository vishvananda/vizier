//! Equipment spell subtypes and the equip ability trait decide spending legality.
use super::{
    AbilityActivation, MagicEngine,
    mana::{ManaSpendKind, SpendTraits},
};
use vizier_content_magic::{
    AbilityTrait, ActivationTracking, DefinitionCatalog, ManaSpendSubjectFact,
};
use vizier_core::ObjectId;

pub(super) fn spell_kind(
    catalog: &DefinitionCatalog,
    object: ObjectId,
    traits: SpendTraits,
) -> ManaSpendKind {
    let equipment = catalog
        .registries
        .subtypes
        .id_for("Equipment")
        .is_some_and(|subtype| traits.subtypes.contains(&subtype));
    if equipment {
        ManaSpendKind::EquipmentSpellWithObject(traits, object)
    } else {
        ManaSpendKind::SpellWithObject(traits, object)
    }
}

pub(super) fn activation_kind(
    engine: &MagicEngine,
    activation: AbilityActivation,
) -> ManaSpendKind {
    let catalog = engine.pack.catalog();
    let ability = engine
        .effective_activated_ability_definition(activation.source, activation.ability_ordinal);
    if ability.is_some_and(|ability| super::room::unlock_selection(catalog, ability.id).is_some()) {
        return ManaSpendKind::UnlockDoor;
    }
    if ability.is_some_and(|ability| {
        ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| super::program_action::turns_source_face_up(&program.operations))
    }) {
        return engine.turn_face_up_spend_kind(activation.source, false);
    }

    let mut traits = engine.mana_activation_source_traits(activation.source);
    let has_x = ability
        .and_then(|ability| ability.activation.as_ref())
        .and_then(|definition| definition.mana_cost)
        .is_some_and(|cost| engine.pack.cost_contains_x(cost))
        || ability
            .and_then(|ability| ability.activation.as_ref())
            .is_some_and(|definition| {
                // "{X}, where X is its mana value" is a cost with {X}.
                definition.dynamic_mana_cost
                    == Some(vizier_content_magic::ActivationManaCost::SourceObjectManaValue)
            })
        || ability
            .and_then(|ability| ability.activation.as_ref())
            .is_some_and(|definition| {
                definition.dynamic_mana_cost
                    == Some(vizier_content_magic::ActivationManaCost::SourceObjectManaCost)
            })
            && engine
                .card_definition(activation.source)
                .is_some_and(|card| engine.pack.has_variable_mana_cost(card));
    traits.subject.set(ManaSpendSubjectFact::CostHasX, has_x);
    traits.subject.set(
        ManaSpendSubjectFact::PowerUp,
        ability
            .and_then(|ability| ability.activation.as_ref())
            .is_some_and(|definition| definition.tracking == ActivationTracking::PowerUp),
    );
    let equip = ability.is_some_and(|ability| ability.traits.contains(&AbilityTrait::Equip));
    traits.subject.set(ManaSpendSubjectFact::Equip, equip);
    if equip {
        ManaSpendKind::EquipAbility(traits)
    } else {
        ManaSpendKind::ActivatedAbility(traits)
    }
}
