use vizier_content_magic::AbilityTrait;

use super::EngineFault;
use crate::CardPack;
use crate::state::{
    CharacteristicRules, MagicEventKind, MagicState, ObjectRole, RelationEndpoint, RelationKind,
    derive_characteristics_shared,
};

pub(super) fn legal_type_relationship(
    pack: &CardPack,
    equipment: &vizier_content_magic::TypeLine,
    host: &vizier_content_magic::TypeLine,
) -> bool {
    let Some(equipment_subtype) = pack.catalog().registries.subtypes.id_for("Equipment") else {
        return false;
    };
    let Some(creature_type) = pack.creature_type() else {
        return false;
    };
    equipment.subtypes.contains(&equipment_subtype)
        && !equipment.card_types.contains(&creature_type)
        && host.card_types.contains(&creature_type)
}

/// Detach Equipment whose type relationship or protection makes its host illegal.
pub(super) fn invalid_relations(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut invalid = Vec::new();
    let equipment_subtype = pack.catalog().registries.subtypes.id_for("Equipment");
    for (_, relation) in state.relations().iter() {
        let (
            RelationKind::Attachment,
            RelationEndpoint::Object(source),
            RelationEndpoint::Object(target),
        ) = (relation.kind, relation.from, relation.to)
        else {
            continue;
        };
        let Some(definition) = state
            .objects()
            .get(source)
            .and_then(|object| object.representation.card_like())
            .and_then(crate::state::CardLikeRepresentation::card_definition)
        else {
            continue;
        };
        let printed_equipment = pack.has_subtype(definition, "Equipment")
            || pack
                .abilities(definition)
                .into_iter()
                .any(|ability| ability.traits.contains(&AbilityTrait::Equip));
        let active = |object| {
            state.objects().get(object).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        })
        };
        if !active(source) || !active(target) {
            continue;
        }
        let equipment = derive_characteristics_shared(state, pack.catalog(), rules, source)
            .map_err(|_| EngineFault::Characteristics)?;
        if !printed_equipment
            && !equipment_subtype
                .is_some_and(|subtype| equipment.type_line.subtypes.contains(&subtype))
        {
            continue;
        }
        let creature = derive_characteristics_shared(state, pack.catalog(), rules, target)
            .map_err(|_| EngineFault::Characteristics)?;
        if !legal_type_relationship(pack, &equipment.type_line, &creature.type_line)
            || super::protection::protection_prevents_attachment(
                state, pack, rules, target, source,
            )?
        {
            invalid.push(MagicEventKind::RelationRemoved {
                relation: relation.id,
                before: relation.clone(),
            });
        }
    }
    Ok(invalid)
}

#[cfg(test)]
#[path = "equipment_attachment_tests.rs"]
pub(in crate::game) mod tests;
