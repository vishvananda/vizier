use crate::{
    PermanentType, ReminderPolicy, RulesTextRenderer, StaticControllerScope, StaticObjectRelation,
};

pub(crate) fn compiles_and_renders_other_controlled_modifier() {
    let oracle = "Other creatures you control get +0/+1.";
    let source = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000000812","name":"Generic Captain","layout":"normal","mana_cost":"{{2}}{{W}}","type_line":"Creature — Human Soldier","oracle_text":"{oracle}","power":"2","toughness":"2"}}"#
    );
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(&source, &ruleset).expect("compile");
    let ability = &compiled.abilities[0];
    let selector = ability.static_selector.as_ref().expect("typed selector");
    assert_eq!(selector.permanent_types, [PermanentType::Creature]);
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    assert_eq!(
        selector.object_relation,
        StaticObjectRelation::OtherThanSource
    );
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(crate::StaticOperation::ModifyPowerToughness {
            power: 0,
            toughness: 1,
            keyword: None
        })
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::Standard).render_card(catalog.cards[0].id);
    assert_eq!(rendered.plain_text(&catalog).expect("render"), oracle);
}
