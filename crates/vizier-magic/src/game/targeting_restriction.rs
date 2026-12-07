use vizier_content_magic::{AbilityKind, ManaColor, PermanentType, StaticTargetingOrigin};
use vizier_core::ObjectId;

use super::EngineFault;
use crate::CardPack;
use crate::state::{
    BLOCKED_THIS_TURN_DESIGNATION, CharacteristicRules, CurrentCharacteristics, MagicState,
    ObjectReference, ObjectRole, Representation,
};

pub(super) fn prevents_targeting(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    target: ObjectId,
    source: &ObjectReference,
    ability_kind: AbilityKind,
) -> Result<bool, EngineFault> {
    if state
        .objects()
        .get(target)
        .is_some_and(|object| matches!(object.role, ObjectRole::StackAbility(_)))
    {
        return Ok(false);
    }
    if ability_kind == AbilityKind::Spell
        && crate::state::targeting_requires_combat_history(state, pack.catalog(), rules, target)
            .map_err(|_| EngineFault::Characteristics)?
        && !target_attacked_or_blocked_this_turn(state, target)?
    {
        return Ok(true);
    }
    let restrictions = crate::state::targeting_restrictions(state, pack.catalog(), rules, target)
        .map_err(|_| EngineFault::Characteristics)?;
    for (origin, restriction) in restrictions {
        if origin_matches(origin, ability_kind) {
            let prevents = match restriction {
                crate::state::TargetingRestriction::PermanentTypes(permanent_types) => {
                    reference_has_permanent_types(state, pack, rules, source, &permanent_types)?
                }
                crate::state::TargetingRestriction::SourceColor(color) => {
                    reference_has_color(state, pack, rules, source, color)?
                }
            };
            if prevents {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn target_attacked_or_blocked_this_turn(
    state: &MagicState,
    target: ObjectId,
) -> Result<bool, EngineFault> {
    let object = state
        .objects()
        .get(target)
        .ok_or(EngineFault::Characteristics)?;
    let ObjectRole::Permanent(permanent) = &object.role else {
        return Ok(false);
    };
    let active_turn = state
        .active_flow_context()
        .map_err(|_| EngineFault::Characteristics)?
        .flow()
        .turn
        .turn;
    if permanent.last_declared_attacker_turn == Some(active_turn) {
        return Ok(true);
    }
    Ok(object.designations.iter().any(|designation| {
        designation.kind == BLOCKED_THIS_TURN_DESIGNATION
            && crate::state::duration_active(state, &designation.duration)
    }))
}

fn reference_has_color(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    source: &ObjectReference,
    color: ManaColor,
) -> Result<bool, EngineFault> {
    match source {
        ObjectReference::LastKnown(last_known) => state
            .last_known
            .get(*last_known)
            .map(|known| known.characteristics.colors.contains(color))
            .ok_or(EngineFault::Characteristics),
        ObjectReference::Live(object) => {
            let object_state = state
                .objects()
                .get(*object)
                .ok_or(EngineFault::Characteristics)?;
            if let Representation::Ability { source, .. } = &object_state.representation {
                return reference_has_color(state, pack, rules, source, color);
            }
            let characteristics =
                crate::state::derive_characteristics(state, pack.catalog(), rules, *object)
                    .map_err(|_| EngineFault::Characteristics)?;
            Ok(characteristics.colors.contains(color))
        }
    }
}

const fn origin_matches(origin: StaticTargetingOrigin, ability_kind: AbilityKind) -> bool {
    match origin {
        StaticTargetingOrigin::Spell => matches!(ability_kind, AbilityKind::Spell),
        StaticTargetingOrigin::Ability => {
            matches!(
                ability_kind,
                AbilityKind::Activated | AbilityKind::Triggered
            )
        }
        StaticTargetingOrigin::SpellOrAbility => matches!(
            ability_kind,
            AbilityKind::Spell | AbilityKind::Activated | AbilityKind::Triggered
        ),
    }
}

pub(super) fn reference_has_permanent_types(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    source: &ObjectReference,
    permanent_types: &[PermanentType],
) -> Result<bool, EngineFault> {
    match source {
        ObjectReference::LastKnown(last_known) => state
            .last_known
            .get(*last_known)
            .map(|known| {
                characteristics_have_permanent_types(pack, &known.characteristics, permanent_types)
            })
            .ok_or(EngineFault::Characteristics),
        ObjectReference::Live(object) => {
            let object_state = state
                .objects()
                .get(*object)
                .ok_or(EngineFault::Characteristics)?;
            if let Representation::Ability { source, .. } = &object_state.representation {
                return reference_has_permanent_types(state, pack, rules, source, permanent_types);
            }
            let characteristics =
                crate::state::derive_characteristics(state, pack.catalog(), rules, *object)
                    .map_err(|_| EngineFault::Characteristics)?;
            Ok(characteristics_have_permanent_types(
                pack,
                &characteristics,
                permanent_types,
            ))
        }
    }
}

fn characteristics_have_permanent_types(
    pack: &CardPack,
    characteristics: &CurrentCharacteristics,
    permanent_types: &[PermanentType],
) -> bool {
    permanent_types.iter().all(|permanent_type| {
        pack.catalog()
            .registries
            .card_types
            .id_for(permanent_type.oracle_name())
            .is_some_and(|card_type| characteristics.type_line.card_types.contains(&card_type))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targeting_origins_keep_spells_and_abilities_independent() {
        assert!(origin_matches(
            StaticTargetingOrigin::Spell,
            AbilityKind::Spell
        ));
        assert!(!origin_matches(
            StaticTargetingOrigin::Ability,
            AbilityKind::Spell
        ));
        assert!(origin_matches(
            StaticTargetingOrigin::Ability,
            AbilityKind::Activated
        ));
        assert!(origin_matches(
            StaticTargetingOrigin::Ability,
            AbilityKind::Triggered
        ));
        assert!(!origin_matches(
            StaticTargetingOrigin::Spell,
            AbilityKind::Activated
        ));
        assert!(origin_matches(
            StaticTargetingOrigin::SpellOrAbility,
            AbilityKind::Spell
        ));
        assert!(origin_matches(
            StaticTargetingOrigin::SpellOrAbility,
            AbilityKind::Activated
        ));
        assert!(origin_matches(
            StaticTargetingOrigin::SpellOrAbility,
            AbilityKind::Triggered
        ));
        assert!(!origin_matches(
            StaticTargetingOrigin::SpellOrAbility,
            AbilityKind::Static
        ));
    }
}
