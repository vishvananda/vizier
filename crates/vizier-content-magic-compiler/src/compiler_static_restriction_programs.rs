use crate::{BasicLandType, CharacteristicExpression};
use vizier_rules::{Program, RestrictionKind};

pub(crate) fn static_can_attack_as_though_haste_program(unless_entered_this_turn: bool) -> Program {
    restriction(
        Vec::new(),
        if unless_entered_this_turn {
            RestrictionKind::CanAttackAsThoughHasteUnlessEnteredThisTurn
        } else {
            RestrictionKind::CanAttackAsThoughHaste
        },
    )
}

pub(crate) fn static_define_power_toughness_program(
    power: Option<&CharacteristicExpression>,
    toughness: Option<&CharacteristicExpression>,
) -> Program {
    crate::characteristic_count::program(power, toughness)
}

pub(crate) fn static_attached_power_toughness_half_controller_basic_lands_program(
    land_type: BasicLandType,
) -> Program {
    crate::land_count_contribution::attached_half_count(land_type)
}

pub(crate) fn static_redirect_unblocked_combat_damage_to_self_program() -> Program {
    restriction(
        Vec::new(),
        RestrictionKind::RedirectUnblockedCombatDamageToSource,
    )
}

pub(crate) fn static_block_power_restriction_program(minimum_attacker_power: i64) -> Program {
    restriction(
        vec![minimum_attacker_power],
        RestrictionKind::CantBlockAttackerPowerAtLeast,
    )
}

pub(crate) fn static_cant_block_program() -> Program {
    restriction(
        vec![i64::MIN],
        RestrictionKind::CantBlockAttackerPowerAtLeast,
    )
}

pub(crate) fn static_additional_block_capacity_program(additional: u16) -> Program {
    restriction(
        vec![i64::from(additional)],
        RestrictionKind::AdditionalBlockCapacity,
    )
}

pub(crate) fn static_can_block_any_number_program() -> Program {
    restriction(Vec::new(), RestrictionKind::CanBlockAnyNumber)
}

pub(crate) fn static_attack_basic_land_requirement_program(land_type: BasicLandType) -> Program {
    restriction(
        vec![i64::from(land_type.runtime_bit())],
        RestrictionKind::CantAttackUnlessDefenderControlsBasicLand,
    )
}

pub(crate) fn static_block_power_restriction_unless_paid_program(
    minimum_attacker_power: i64,
    generic_cost: u32,
) -> Program {
    restriction(
        vec![minimum_attacker_power, i64::from(generic_cost)],
        RestrictionKind::CantBlockAttackerPowerAtLeastUnlessPaid,
    )
}

pub(crate) fn static_attacks_each_combat_program() -> Program {
    restriction(Vec::new(), RestrictionKind::AttacksEachCombatIfAble)
}

pub(crate) fn static_cant_be_blocked_program() -> Program {
    restriction(Vec::new(), RestrictionKind::CantBeBlocked)
}

pub(crate) fn static_cant_be_blocked_by_walls_program() -> Program {
    restriction(Vec::new(), RestrictionKind::CantBeBlockedByWalls)
}

pub(crate) fn static_mana_spend_as_program(
    actual: crate::ManaKind,
    allowed_as: crate::ManaKind,
) -> Program {
    restriction(
        vec![
            crate::mana_kind_program_tag(actual),
            crate::mana_kind_program_tag(allowed_as),
        ],
        RestrictionKind::ManaSpendAs,
    )
}

/// A permission for the abilities of the source: the named kind of mana, or
/// each kind, and the bits that limit it.
pub(crate) fn static_own_ability_mana_program(
    actual: Option<crate::ManaKind>,
    bits: i64,
) -> Program {
    restriction(
        vec![
            actual.map_or(
                vizier_content_magic::OWN_ABILITY_ANY_MANA,
                crate::mana_kind_program_tag,
            ),
            bits,
        ],
        RestrictionKind::ManaSpendForOwnAbilities,
    )
}

fn restriction(constants: Vec<i64>, kind: RestrictionKind) -> Program {
    crate::compiler_effects::constant_restriction_program(constants, kind)
}
