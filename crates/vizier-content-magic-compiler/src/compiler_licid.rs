//! Oracle recognition of the reversible Aura form, independent of card identity.
use crate::{AbilityAst, ActivationSpec, AdditionalCostSpec, EffectSpec, ManaKind, PermanentType};

pub(crate) fn form(
    activation: ActivationSpec,
    additional_costs: Vec<AdditionalCostSpec>,
    end_cost: ManaKind,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            mode_choice: None,
            targets: vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            )],
            effects: vec![EffectSpec::ReversibleAuraForm {
                end_cost,
                enchant_ability_ordinal: 0,
            }],
            duration: None,
        },
        "activated.become_aura_until_paid",
        "attachment.become_aura_until_paid",
    )
}

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    let [
        EffectSpec::ReversibleAuraForm {
            end_cost,
            enchant_ability_ordinal,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(vizier_content_magic::licid::resolution_program(
        *end_cost,
        *enchant_ability_ordinal,
    ))
}

pub(crate) fn prepare(
    ast: &mut AbilityAst,
    index: usize,
) -> Option<(u32, AbilityAst, &'static str, &'static str)> {
    let AbilityAst::ActivatedEffects { effects, .. } = ast else {
        return None;
    };
    let [
        EffectSpec::ReversibleAuraForm {
            enchant_ability_ordinal,
            ..
        },
    ] = effects.as_mut_slice()
    else {
        return None;
    };
    *enchant_ability_ordinal = u32::MAX.checked_sub(u32::try_from(index).ok()?)?;
    let enchant = crate::ability_spec::spell_effects(
        vec![crate::ability_spec::one(
            crate::TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        )],
        vec![EffectSpec::AuraAttachment],
        None,
    );
    Some((
        *enchant_ability_ordinal,
        enchant,
        "keyword.enchant_creature",
        "attachment.aura",
    ))
}
