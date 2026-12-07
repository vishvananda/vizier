use crate::{ReminderPolicy, RulesTextRenderer, StaticRestriction};

pub(super) fn unlimited_blocking_compiles_decodes_and_renders() {
    let oracle_text = "This creature can block any number of creatures.";
    let source = r#"{"oracle_id":"5c92f375-ae6a-4be5-a499-ab87d6bdc49b","name":"Palace Guard","layout":"normal","mana_cost":"{2}{W}","type_line":"Creature — Human Soldier","oracle_text":"This creature can block any number of creatures.","power":"1","toughness":"4"}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("unlimited block capacity");
    let ability = compiled.abilities.last().expect("static ability");
    assert_eq!(ability.spec.effects, [crate::EffectSpec::CanBlockAnyNumber]);
    assert_eq!(
        crate::decode_static_restriction(&ability.program),
        Ok(StaticRestriction::CanBlockAnyNumber)
    );

    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        oracle_text
    );
}
