use crate::{AbilityAst, BasicLandType, EffectSpec, PermanentType, StaticPermanentEffect};

pub(crate) fn colorless_land(
    selector: crate::StaticPermanentSelector,
    land_type: BasicLandType,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects: vec![
                StaticPermanentEffect::ChangeCardTypes {
                    card_types: vec![PermanentType::Land],
                    subtype: Some(land_type.oracle_name().to_owned()),
                    type_change: crate::CardTypeChangeMode::Replace,
                },
                StaticPermanentEffect::SetColors(Vec::new()),
            ],
        }),
        "static.selected_permanent_effects",
        "continuous.selected_permanent_effects",
    )
}
