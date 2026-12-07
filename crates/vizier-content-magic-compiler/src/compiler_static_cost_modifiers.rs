pub(super) fn static_spell_cost_increase_program(color: ManaColor, generic: u32) -> Program {
    crate::compiler_effects::constant_restriction_program(
        vec![i64::from(color.runtime_bit()), i64::from(generic)],
        RestrictionKind::SpellCostIncrease,
    )
}

pub(super) fn static_spell_cost_reduction_program(generic: u32) -> Program {
    crate::compiler_effects::constant_restriction_program(
        vec![i64::from(generic)],
        RestrictionKind::SpellCostReduction,
    )
}

pub(super) fn chosen_card_type_spell_cost_reduction_program(generic: u32) -> Program {
    crate::compiler_effects::constant_restriction_program(
        vec![i64::from(generic)],
        RestrictionKind::SpellCostReductionForChosenCardType,
    )
}

pub(super) fn static_activated_ability_cost_modifier_program(
    selector: crate::StaticActivatedAbilitySelector,
    modification: crate::StaticGenericCostModification,
) -> Program {
    let [
        color,
        permanent_type,
        relation,
        target_relation,
        ability_filter,
    ] = selector.runtime_operands();
    let [operation, amount, minimum] = modification.runtime_operands();
    let (operands, kind) = match (selector.target_relation, selector.ability_filter) {
        (
            crate::StaticActivatedAbilityTargetRelation::Any,
            crate::StaticActivatedAbilityFilter::Any,
        ) => (
            vec![color, permanent_type, relation, operation, amount, minimum],
            RestrictionKind::ActivatedAbilityCostModification,
        ),
        _ => (
            vec![
                color,
                permanent_type,
                relation,
                target_relation,
                ability_filter,
                operation,
                amount,
                minimum,
            ],
            RestrictionKind::TargetedActivatedAbilityCostModification,
        ),
    };
    crate::compiler_effects::constant_restriction_program(operands, kind)
}

pub(super) fn static_activated_ability_cost_increase_program(
    color: ManaColor,
    permanent_type: PermanentType,
    generic: u32,
) -> Program {
    static_activated_ability_cost_modifier_program(
        crate::StaticActivatedAbilitySelector {
            color: Some(color),
            permanent_type,
            object_relation: crate::StaticObjectRelation::Any,
            target_relation: crate::StaticActivatedAbilityTargetRelation::Any,
            ability_filter: crate::StaticActivatedAbilityFilter::Any,
        },
        crate::StaticGenericCostModification::Increase(generic),
    )
}
