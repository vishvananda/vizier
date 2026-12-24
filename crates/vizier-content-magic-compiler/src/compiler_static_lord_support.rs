use crate::{ReminderPolicy, RulesTextRenderer};
use crate::{StaticObjectRelation, StaticOperation};

pub(super) fn assert_tribal_lord_compiles(
    oracle_id: &str,
    name: &str,
    type_line: &str,
    oracle_text: &str,
    subtype: &str,
    keyword: crate::GrantedKeyword,
) {
    let source = format!(
        r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{1}}","type_line":"{type_line}","oracle_text":"{oracle_text}","power":"2","toughness":"2"}}"#
    );
    let compiled =
        crate::compile_oracle_fixture(&source, &crate::default_ruleset().expect("ruleset"))
            .expect("subtype lord compiles");
    assert_eq!(compiled.abilities.len(), 1);
    let ability = &compiled.abilities[0];
    let selector = ability.static_selector.as_ref().expect("lord selector");
    assert_eq!(selector.subtypes, [subtype]);
    assert_eq!(
        selector.object_relation,
        StaticObjectRelation::OtherThanSource
    );
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(StaticOperation::ModifyPowerToughness {
            power: 1,
            toughness: 1,
            keyword: Some(keyword),
        })
    );
    let compiled_for_text = compiled.abilities[0].clone();
    let linked = crate::ruleset_for_cards(
        &crate::default_ruleset().expect("ruleset"),
        std::slice::from_ref(&compiled),
    )
    .expect("lord ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("lord catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::Standard).render_card(catalog.cards[0].id);
    // A node-lowered ability prints its Oracle text without reminder text.
    assert!(crate::catalog_builder::display::is_node_lowered(
        &compiled_for_text
    ));
    assert_eq!(
        rendered.plain_text(&catalog).expect("lord rules text"),
        crate::compiler_reminder::strip(oracle_text)
            .expect("reminder text")
            .trim()
    );
}
