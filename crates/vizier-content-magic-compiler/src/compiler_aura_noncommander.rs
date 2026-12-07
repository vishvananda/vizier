use crate::TargetSpecPredicate;

#[cfg(test)]
pub(crate) fn noncommander_aura_target_builds_and_renders_from_typed_oracle() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000545",
        "name": "Generic Noncommander Aura",
        "layout": "normal",
        "mana_cost": "{1}{U}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant noncommander creature",
        "keywords": ["Enchant"],
    });
    let card = crate::compile_json_line(&source.to_string(), &crate::default_ruleset().unwrap())
        .expect("typed noncommander Aura");
    assert!(card.abilities.iter().any(|ability| {
        ability
            .spec
            .targets
            .iter()
            .any(|target| target.predicate == TargetSpecPredicate::NonCommanderCreature)
    }));
}
