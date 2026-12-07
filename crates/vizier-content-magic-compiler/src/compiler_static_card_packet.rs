use super::land_selector;
use crate::{AbilityAst, EffectSpec, StaticPermanentEffect};

pub(crate) fn land_mana_production_replacement(
    kind: crate::ManaKind,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: land_selector(Vec::new(), false),
            effects: vec![StaticPermanentEffect::ReplaceLandManaWith(kind)],
        }),
        "static.land_mana_production_replacement",
        "mana.land_production_replacement",
    )
}
