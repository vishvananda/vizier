use vizier_content_magic::AbilityTrait;

use super::EngineFault;
use crate::CardPack;
use crate::state::{
    CharacteristicRules, MagicEventKind, MagicState, ObjectRole, RelationEndpoint, RelationKind,
    derive_characteristics_shared,
};

/// An Equipment may be attached to a creature and a Fortification to a land
/// (rules 301.5 and 301.6). Neither can be a creature itself (rule 301.5c).
pub(super) fn legal_type_relationship(
    pack: &CardPack,
    equipment: &vizier_content_magic::TypeLine,
    host: &vizier_content_magic::TypeLine,
) -> bool {
    let subtypes = &pack.catalog().registries.subtypes;
    let has = |name| {
        subtypes
            .id_for(name)
            .is_some_and(|subtype| equipment.subtypes.contains(&subtype))
    };
    let Some(creature_type) = pack.creature_type() else {
        return false;
    };
    let land_type = pack.catalog().registries.card_types.id_for("Land");
    !equipment.card_types.contains(&creature_type)
        && (has("Equipment") && host.card_types.contains(&creature_type)
            || has("Fortification")
                && land_type.is_some_and(|land| host.card_types.contains(&land)))
}

/// Detach Equipment whose type relationship or protection makes its host illegal.
pub(super) fn invalid_relations(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if state.relations().is_empty() {
        return Ok(Vec::new());
    }
    let mut invalid = Vec::new();
    let subtypes = &pack.catalog().registries.subtypes;
    let attaching = [
        subtypes.id_for("Equipment"),
        subtypes.id_for("Fortification"),
    ];
    for (_, relation) in state.relations().iter() {
        let (
            RelationKind::Attachment,
            RelationEndpoint::Object(source),
            RelationEndpoint::Object(target),
        ) = (relation.kind, relation.from, relation.to)
        else {
            continue;
        };
        // A token has no card; its current types say what it is (rule 707.2).
        let printed_equipment = state
            .objects()
            .get(source)
            .and_then(|object| object.representation.card_like())
            .and_then(crate::state::CardLikeRepresentation::card_definition)
            .is_some_and(|definition| {
                pack.has_subtype(definition, "Equipment")
                    || pack.has_subtype(definition, "Fortification")
                    || pack
                        .abilities(definition)
                        .into_iter()
                        .any(|ability| ability.traits.contains(&AbilityTrait::Equip))
            });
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
            && !attaching
                .iter()
                .flatten()
                .any(|subtype| equipment.type_line.subtypes.contains(subtype))
        {
            continue;
        }
        let creature = derive_characteristics_shared(state, pack.catalog(), rules, target)
            .map_err(|_| EngineFault::Characteristics)?;
        // "This creature can't be equipped" (rule 301.5c).
        let equips_no_longer =
            crate::state::combat_participation_restrictions(state, pack.catalog(), rules, target)
                .map_err(|_| EngineFault::Characteristics)?
                .iter()
                .any(|restriction| {
                    matches!(
                        restriction,
                        vizier_content_magic::StaticRestriction::Prohibition {
                            act: vizier_rules::ProhibitedAct::Change(
                                vizier_rules::ObjectChange::BecomeEquipped
                            ),
                            ..
                        }
                    )
                });
        if equips_no_longer
            || !legal_type_relationship(pack, &equipment.type_line, &creature.type_line)
            || !super::object_change::can_attach_to(
                super::query::RulesQuery::new(state, pack, rules),
                source,
                target,
            )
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
