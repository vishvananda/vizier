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
    assert!(card.abilities.iter().any(|ability| {
        crate::decode_static_operation(&ability.program)
            == Ok(crate::StaticOperation::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent)
            && ability
                .static_selector
                .as_ref()
                .is_some_and(crate::StaticPermanentSelector::attached_to_source)
    }));
    assert!(card.abilities.iter().any(|ability| {
        crate::decode_static_operations(&ability.program).is_ok_and(|operations| {
            operations.iter().any(|operation| {
                matches!(
                    operation,
                    crate::StaticOperation::ModifyPowerToughness {
                        power: 2,
                        toughness: 2,
                        ..
                    }
                )
            })
        })
    }));
}
