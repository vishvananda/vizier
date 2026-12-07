//! Attached stat bonuses and an additional creature class share ordinary layers.
use crate::{AbilityAst, CardTypeChangeMode, EffectSpec, StaticPermanentEffect};

type ParsedClause = (AbilityAst, &'static str, &'static str);

pub(crate) fn pump_and_add_subtype(
    power: i64,
    toughness: i64,
    subtype: &str,
) -> Option<Vec<ParsedClause>> {
    crate::rules_text::characteristic_subtype_tag(subtype)?;
    let selector = super::attached_creature_selector(Vec::new());
    Some(vec![
        (
            crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
                selector: selector.clone(),
                effects: vec![StaticPermanentEffect::ChangeCardTypes {
                    card_types: Vec::new(),
                    subtype: Some(subtype.to_owned()),
                    type_change: CardTypeChangeMode::RetainExisting,
                }],
            }),
            "static.selected_permanent_effects",
            "continuous.selected_permanent_effects",
        ),
        (
            crate::ability_spec::static_effect_ast(EffectSpec::StaticPowerToughness {
                power,
                toughness,
                selector,
                keyword: None,
            }),
            "static.attached_creature_characteristics",
            "continuous.attached_characteristics",
        ),
    ])
}
