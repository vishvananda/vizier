use std::collections::BTreeMap;

use crate::CardPack;
use crate::state::{Color, ManaRequirement};

pub(crate) fn oracle_hybrid_order_lowers_to_canonical_payment_order() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000153","name":"Generic Reversed Hybrid Creature","layout":"normal","mana_cost":"{G/U}{R/G}","type_line":"Creature — Merfolk","oracle_text":"","power":"1","toughness":"1"}"#;
    let pack = CardPack::from_json_lines(source).expect("hybrid card pack");
    let card = pack
        .id_for_name("Generic Reversed Hybrid Creature")
        .expect("hybrid creature");
    assert_eq!(
        pack.locked_mana_cost_with_variables(card, &BTreeMap::new()),
        Some(vec![
            ManaRequirement::Hybrid(Color::Blue, Color::Green, 1_i64.into()),
            ManaRequirement::Hybrid(Color::Red, Color::Green, 1_i64.into()),
        ])
    );
}
