use crate::{
    AbilityAst, CardTypeChangeMode, EffectSpec, ManaColor, PermanentType, StaticPermanentEffect,
};

pub(crate) fn override_characteristics(
    subtype: Option<(&str, CardTypeChangeMode)>,
    color: Option<ManaColor>,
    (power, toughness): (i64, i64),
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut effects = vec![StaticPermanentEffect::RemoveAllAbilities];
    let mut implicit_creature = false;
    if let Some((subtype, type_change)) = subtype {
        crate::rules_text::characteristic_subtype_tag(subtype)?;
        implicit_creature =
            type_change == CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes;
        effects.push(StaticPermanentEffect::ChangeCardTypes {
            card_types: vec![PermanentType::Creature],
            subtype: Some(subtype.to_owned()),
            type_change,
        });
    }
    if let Some(color) = color {
        effects.push(StaticPermanentEffect::SetColors(vec![color]));
    }
    effects.push(StaticPermanentEffect::SetBasePowerToughness { power, toughness });
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: crate::compiler_static::attached_creature_selector(Vec::new()),
            effects,
        }),
        "static.attached_characteristic_override",
        if implicit_creature {
            "continuous.attached_characteristic_override_implicit_creature"
        } else {
            "continuous.attached_characteristic_override"
        },
    ))
}
