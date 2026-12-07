use crate::{AbilityAst, EffectSpec, StaticPermanentEffect};

type CompiledPart = (AbilityAst, &'static str, &'static str);

pub(crate) fn evasion(
    selector: crate::StaticPermanentSelector,
    stats: Option<(i64, i64)>,
) -> CompiledPart {
    let mut effects = Vec::new();
    if let Some((power, toughness)) = stats {
        effects.push(StaticPermanentEffect::ModifyPowerToughness { power, toughness });
    }
    effects.push(StaticPermanentEffect::RestrictBlockersUnlessAttackingOwnerOrOwnersPermanent);
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects,
        }),
        "static.attached_owner_bound_evasion",
        "combat.owner_bound_blocking_restriction",
    )
}

#[cfg(test)]
pub(crate) fn attached_power_and_owner_bound_evasion_compile_as_typed_effects() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000546",
        "name": "Generic Owner Bound Aura",
        "layout": "normal",
        "mana_cost": "{1}{U}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant noncommander creature\nYou control enchanted creature.\nEnchanted creature gets +2/+2 and can't be blocked unless it's attacking its owner or a permanent its owner controls.",
        "keywords": ["Enchant"],
    });
    let card = crate::compile_json_line(&source.to_string(), &crate::default_ruleset().unwrap())
        .expect("owner-bound Aura compiles");
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
            if selector.attached_to_source()
                && effects == &[
                    StaticPermanentEffect::ModifyPowerToughness { power: 2, toughness: 2 },
                    StaticPermanentEffect::RestrictBlockersUnlessAttackingOwnerOrOwnersPermanent,
                ]
    )));
}
