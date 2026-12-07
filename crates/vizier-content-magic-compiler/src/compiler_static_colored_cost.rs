use vizier_rules::{Program, RestrictionKind};

use crate::ManaColor;

pub(super) fn lower_effect(effect: &crate::EffectSpec) -> Option<Program> {
    if let Some((amount, basis)) = crate::self_spell_cost_reduction::parts(effect) {
        return Some(crate::self_spell_cost_reduction::program(amount, basis));
    }
    Some(match effect {
        crate::EffectSpec::InstantSorcerySpellCostReduction { amount } => {
            crate::compiler_effects::constant_restriction_program(
                vec![i64::from(*amount)],
                RestrictionKind::InstantSorcerySpellCostReduction,
            )
        }
        crate::EffectSpec::ChosenCardTypeSpellCostReduction { amount } => {
            super::chosen_card_type_spell_cost_reduction_program(*amount)
        }
        crate::EffectSpec::Affinity { quality } => crate::compiler_affinity::program(quality),
        crate::EffectSpec::MorphCostIncrease { generic } => {
            crate::compiler_effects::constant_restriction_program(
                vec![i64::from(*generic)],
                RestrictionKind::MorphCostIncrease,
            )
        }
        crate::EffectSpec::AdditionalSacrificeSwampPerBlackManaSymbol {
            subject: crate::CostModificationSubject::Spell,
        } => crate::compiler_effects::constant_restriction_program(
            Vec::new(),
            RestrictionKind::SpellSacrificeSwampPerBlackManaSymbol,
        ),
        crate::EffectSpec::StaticSpellCostIncrease {
            color: Some(color),
            modification: crate::StaticGenericCostModification::Increase(generic),
        } => super::static_spell_cost_increase_program(*color, *generic),
        crate::EffectSpec::StaticSpellCostIncrease {
            color: Some(spell_color),
            modification: crate::StaticGenericCostModification::IncreaseColored { color, amount },
        } => static_spell_colored_cost_increase_program(*spell_color, *color, *amount),
        crate::EffectSpec::StaticSpellCostIncrease {
            color: None,
            modification:
                crate::StaticGenericCostModification::Reduce {
                    amount,
                    minimum_total_mana: 0,
                },
        } => super::static_spell_cost_reduction_program(*amount),
        crate::EffectSpec::Conditional {
            condition: crate::EffectCondition::OpponentCountersAtLeast(condition),
            effect,
            otherwise: None,
        } => {
            let crate::EffectSpec::StaticSpellCostIncrease {
                color: None,
                modification:
                    crate::StaticGenericCostModification::Reduce {
                        amount,
                        minimum_total_mana: 0,
                    },
            } = effect.as_ref()
            else {
                return None;
            };
            crate::compiler_effects::constant_restriction_program(
                vec![
                    i64::from(*amount),
                    condition.counter.runtime_tag(),
                    i64::from(condition.count),
                ],
                RestrictionKind::SelfSpellCostReductionIfOpponentCounters,
            )
        }
        crate::EffectSpec::AdditionalSacrificeSwampPerBlackManaSymbol {
            subject: crate::CostModificationSubject::ActivatedAbility,
        } => crate::compiler_effects::constant_restriction_program(
            Vec::new(),
            RestrictionKind::ActivatedAbilitySacrificeSwampPerBlackManaSymbol,
        ),
        crate::EffectSpec::StaticActivatedAbilityCostModification {
            selector: crate::ActivatedCostScope::ControllerNonmana,
            modification:
                crate::StaticGenericCostModification::Reduce {
                    amount,
                    minimum_total_mana: 1,
                },
        } if *amount > 0 => crate::compiler_effects::constant_restriction_program(
            vec![i64::from(*amount)],
            RestrictionKind::NonmanaActivationCostReduction,
        ),
        crate::EffectSpec::StaticActivatedAbilityCostModification {
            selector: crate::ActivatedCostScope::Permanent(selector),
            modification,
        } => super::static_activated_ability_cost_modifier_program(*selector, *modification),
        _ => return None,
    })
}

pub(super) fn static_spell_colored_cost_increase_program(
    spell_color: ManaColor,
    color: ManaColor,
    amount: u32,
) -> Program {
    crate::compiler_effects::constant_restriction_program(
        vec![
            i64::from(spell_color.runtime_bit()),
            i64::from(color.runtime_bit()),
            i64::from(amount),
        ],
        RestrictionKind::SpellColoredCostIncrease,
    )
}

#[cfg(test)]
mod activated_scope_tests {
    use super::*;
    use crate::{ActivatedCostScope, EffectSpec, StaticGenericCostModification};

    #[test]
    fn controller_nonmana_scope_retains_exact_program_and_refuses_other_floors() {
        let effect = |minimum_total_mana| EffectSpec::StaticActivatedAbilityCostModification {
            selector: ActivatedCostScope::ControllerNonmana,
            modification: StaticGenericCostModification::Reduce {
                amount: 2,
                minimum_total_mana,
            },
        };
        assert_eq!(
            lower_effect(&effect(1)),
            Some(crate::compiler_effects::constant_restriction_program(
                vec![2],
                RestrictionKind::NonmanaActivationCostReduction,
            ))
        );
        assert!(lower_effect(&effect(0)).is_none());
        assert!(lower_effect(&effect(2)).is_none());
        let increase = EffectSpec::StaticActivatedAbilityCostModification {
            selector: ActivatedCostScope::ControllerNonmana,
            modification: StaticGenericCostModification::Increase(2),
        };
        assert!(lower_effect(&increase).is_none());
    }
}
