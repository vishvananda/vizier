use crate::{ReminderPolicy, RulesTextRenderer};

pub(crate) fn attached_opponent_combat_damage_may_draw_compiles_and_renders() {
    let text = "Enchant creature\nWhenever enchanted creature deals combat damage to an opponent, you may draw a card.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cd02",
        "name": "Generic Enchanted Combat Scholar",
        "layout": "normal",
        "mana_cost": "{U}{B}",
        "type_line": "Enchantment — Aura",
        "oracle_text": text,
        "keywords": ["Enchant"],
    })
    .to_string();
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("attached combat draw");
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    crate::catalog_ability_shapes(&catalog).expect("typed decoding");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).expect("text"), text);
}
