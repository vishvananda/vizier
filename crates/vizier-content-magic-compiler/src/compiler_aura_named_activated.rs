use crate::{AbilityAst, EffectSpec, PermanentType, StaticPermanentEffect};

type CompiledPart = (AbilityAst, &'static str, &'static str);

pub(crate) fn compound(
    selector: crate::StaticPermanentSelector,
    power: i64,
    toughness: i64,
    subtype: &str,
    name: &str,
    grant: CompiledPart,
) -> Vec<CompiledPart> {
    let characteristics =
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: selector.clone(),
            effects: vec![
                StaticPermanentEffect::ChangeCardTypes {
                    card_types: vec![PermanentType::Creature],
                    subtype: Some(subtype.to_owned()),
                    type_change: crate::CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
                },
                StaticPermanentEffect::SetBasePowerToughness { power, toughness },
                StaticPermanentEffect::SetCardName(name.to_owned()),
            ],
        });
    let remove_abilities =
        crate::ability_spec::static_effect_ast(EffectSpec::StaticRemoveAllAbilities {
            selector,
            continues_until_end_of_turn_after_source_leaves: false,
        });

    vec![
        (
            characteristics,
            "static.attached_named_creature_characteristics",
            "continuous.attached_characteristics",
        ),
        (
            remove_abilities,
            "static.attached_remove_all_abilities",
            "continuous.remove_all_abilities",
        ),
        grant,
    ]
}

#[cfg(test)]
#[path = "compiler_aura_named_activated_tests.rs"]
pub(crate) mod tests;
