use crate::{EffectSpec, PermanentType, StaticPermanentEffect};

pub(crate) fn subtype_replacement(subtypes: Vec<String>) -> super::CompiledPart {
    let selector = crate::compiler_static::attached_creature_selector(Vec::new());
    let mut effects = Vec::with_capacity(subtypes.len());
    for (index, subtype) in subtypes.into_iter().enumerate() {
        effects.push(StaticPermanentEffect::ChangeCardTypes {
            card_types: (index == 0)
                .then_some(PermanentType::Creature)
                .into_iter()
                .collect(),
            subtype: Some(subtype),
            type_change: if index == 0 {
                crate::CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes
            } else {
                crate::CardTypeChangeMode::RetainExisting
            },
        });
    }
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects,
        }),
        "static.attached_base_characteristics",
        "continuous.attached_characteristics",
    )
}

#[cfg(test)]
pub(super) fn assert_contract() {
    use crate::AbilityAst;

    let compiled = crate::compiler_aura::compile_attached_fixture(
        "creature",
        "Enchanted creature is a Demon Spirit.",
    );
    assert!(matches!(
        &compiled.ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticSelectedPermanentEffects {
                effects,
                ..
            }] if effects == &[
                StaticPermanentEffect::ChangeCardTypes {
                    card_types: vec![PermanentType::Creature],
                    subtype: Some("Demon".to_owned()),
                    type_change: crate::CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
                },
                StaticPermanentEffect::ChangeCardTypes {
                    card_types: Vec::new(),
                    subtype: Some("Spirit".to_owned()),
                    type_change: crate::CardTypeChangeMode::RetainExisting,
                },
            ])
    ));
}
