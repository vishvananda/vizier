//! Equipment spell subtypes and the equip ability trait decide spending legality.
use super::{AbilityActivation, MagicEngine, mana::ManaSpendKind};
use vizier_content_magic::{AbilityTrait, DefinitionCatalog, TypeLine};
use vizier_core::ObjectId;

pub(super) fn spell_kind(
    catalog: &DefinitionCatalog,
    object: ObjectId,
    type_line: Option<&TypeLine>,
) -> ManaSpendKind {
    let types = type_line
        .map(|line| line.card_types.to_vec())
        .unwrap_or_default();
    let equipment = type_line.is_some_and(|line| {
        catalog
            .registries
            .subtypes
            .id_for("Equipment")
            .is_some_and(|subtype| line.subtypes.contains(&subtype))
    });
    if equipment {
        ManaSpendKind::EquipmentSpellWithObject(types, object)
    } else {
        ManaSpendKind::SpellWithObject(types, object)
    }
}

pub(super) fn activation_kind(
    engine: &MagicEngine,
    activation: AbilityActivation,
) -> ManaSpendKind {
    let catalog = engine.pack.catalog();
    let ability = engine
        .effective_activated_ability_definition(activation.source, activation.ability_ordinal);
    if ability.is_some_and(|ability| {
        super::room::unlock_selection(catalog, ability.id).is_some()
            || ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id))
                .is_some_and(|program| super::program_action::turns_face_up(&program.operations))
    }) {
        return ManaSpendKind::Other;
    }

    let types = engine.mana_activation_permanent_types(activation.source);
    if ability.is_some_and(|ability| ability.traits.contains(&AbilityTrait::Equip)) {
        ManaSpendKind::EquipAbility(types)
    } else {
        ManaSpendKind::ActivatedAbility(types)
    }
}
