use super::source_damage::assert_artifact_text;

fn aura(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000992",
        "name": "Generic Granted Ability Aura",
        "layout": "normal",
        "mana_cost": "{1}{U}",
        "type_line": "Enchantment — Aura",
        "oracle_text": text,
        "keywords": ["Enchant"],
    })
    .to_string()
}

pub(super) fn aura_granted_self_references_round_trip() {
    for text in [
        "Enchant creature\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature doesn't untap during its controller's untap step.\nEnchanted creature has \"{6}: Untap this creature.\"",
        "Enchant creature\nEnchanted creature has \"{T}: This creature deals damage equal to its power to target creature. That creature deals damage equal to its power to this creature.\"",
        "Enchant creature\nEnchanted creature has \"{T}: Destroy target enchantment.\"",
        "Enchant creature you control\nEnchanted creature has \"{T}: This creature deals 1 damage to any target.\"\nSacrifice this Aura: It deals 1 damage to any target.",
    ] {
        assert_artifact_text(&aura(text), text);
    }
}
