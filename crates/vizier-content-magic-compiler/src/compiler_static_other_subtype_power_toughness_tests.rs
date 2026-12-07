use crate::{AbilityAst, EffectSpec, StaticControllerScope, StaticObjectRelation};
use crate::{ReminderPolicy, RulesTextRenderer};

pub(super) fn assert_other_subtype_lord_compiles_each_plain_modifier() {
    assert_tribal_plural_subjects_round_trip();
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000701","name":"Generic Bird Soldier Lord","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Bird Soldier","oracle_text":"Flying\nOther Bird creatures get +1/+1.\nOther Soldier creatures get +1/+1.","keywords":["Flying"],"power":"3","toughness":"5"}"#;
    let ruleset = crate::default_ruleset().expect("default ruleset");
    let compiled =
        crate::compile_json_line(source, &ruleset).expect("plain subtype lord modifiers compile");

    assert_eq!(compiled.abilities.len(), 2);
    assert_subtype_modifier(&compiled.abilities[0].ast, "Bird");
    assert_subtype_modifier(&compiled.abilities[1].ast, "Soldier");

    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("lord ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("lord catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        rendered.plain_text(&catalog).expect("lord rules text"),
        "Flying\nOther Bird creatures get +1/+1.\nOther Soldier creatures get +1/+1."
    );
}

fn assert_subtype_modifier(ast: &AbilityAst, expected_subtype: &str) {
    let AbilityAst::StaticEffects { effects, .. } = ast else {
        panic!("expected a static effect ability, got {ast:#?}");
    };
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::StaticPowerToughness {
            power: 1,
            toughness: 1,
            selector,
            keyword: None,
        }] if selector.subtypes == [expected_subtype]
            && selector.controller == StaticControllerScope::Any
            && selector.object_relation == StaticObjectRelation::OtherThanSource
    ));
}

fn assert_tribal_plural_subjects_round_trip() {
    let ruleset = crate::default_ruleset().expect("default ruleset");
    for (subtype, subject) in [
        ("Elf", "Other Elves"),
        ("Dwarf", "Other Dwarves"),
        ("Mouse", "Other Mice"),
        ("Goblin", "Other Goblins"),
        ("Elf", "Other Elf creatures"),
    ] {
        let text = format!("{subject} you control get +1/+1.");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000702",
            "name": "Generic Tribal Lord",
            "layout": "normal",
            "type_line": format!("Creature — {subtype}"),
            "oracle_text": text,
            "power": "2",
            "toughness": "2"
        });
        let compiled =
            crate::compile_json_line(&source.to_string(), &ruleset).expect("tribal lord compiles");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("tribal lord ruleset");
        let catalog =
            crate::build_catalog(vec![compiled.clone()], &linked).expect("tribal lord catalog");
        let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("tribal lord rules text");
        assert_eq!(rendered, text, "subtype {subtype}");
    }
}
