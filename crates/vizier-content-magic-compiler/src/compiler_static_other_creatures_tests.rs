use crate::{
    AbilityAst, EffectSpec, PermanentType, ReminderPolicy, RulesTextRenderer,
    StaticControllerScope, StaticObjectRelation, StaticPermanentSelector,
};

pub(crate) fn other_creatures_modifier_compiles_renders_and_excludes_its_source() {
    let oracle = "Other creatures get -1/-1.";
    let source = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000000848","name":"Generic Other Creature Modifier","layout":"normal","mana_cost":"{{2}}{{B}}{{B}}","type_line":"Creature — Human Warlock","oracle_text":"{oracle}","power":"3","toughness":"2"}}"#
    );
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(&source, &ruleset).expect("compile");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticPowerToughness {
                power: -1,
                toughness: -1,
                selector: StaticPermanentSelector {
                    permanent_types,
                    controller: StaticControllerScope::Any,
                    object_relation: StaticObjectRelation::OtherThanSource,
                    ..
                },
                keyword: None,
            }] if permanent_types.as_slice() == [PermanentType::Creature])
    ));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("render");
    assert_eq!(rendered, oracle);
}
