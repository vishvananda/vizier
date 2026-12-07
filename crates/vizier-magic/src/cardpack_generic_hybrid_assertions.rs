use std::collections::BTreeMap;

use crate::state::{Color, ManaRequirement};

pub(crate) fn generic_hybrid_cost_has_colored_and_generic_interpretations() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000152","name":"Generic Hybrid Token Spell","layout":"normal","mana_cost":"{2/W}{2/W}{2/W}","type_line":"Sorcery","oracle_text":"Create three 1/1 white Spirit creature tokens."}"#;
    let pack = crate::CardPack::from_json_lines(source).expect("generic-hybrid card pack");
    let card = pack
        .id_for_name("Generic Hybrid Token Spell")
        .expect("generic-hybrid spell");

    assert_eq!(
        pack.locked_mana_cost_with_variables(card, &BTreeMap::new()),
        Some(vec![
            ManaRequirement::Colored(Color::White, 1_i64.into()),
            ManaRequirement::Colored(Color::White, 1_i64.into()),
            ManaRequirement::Colored(Color::White, 1_i64.into()),
        ])
    );
    let options = pack
        .locked_mana_cost_options_with_variables(card, &BTreeMap::new())
        .expect("hybrid choices");
    assert_eq!(options.len(), 8);
    assert_eq!(
        options[3],
        vec![
            ManaRequirement::Colored(Color::White, 1_i64.into()),
            ManaRequirement::Generic(2_i64.into()),
            ManaRequirement::Generic(2_i64.into()),
        ]
    );
    assert_eq!(options[7], vec![ManaRequirement::Generic(2_i64.into()); 3]);
}
