use crate::{ReminderPolicy, RulesTextRenderer};

pub(crate) fn bestow_and_intrinsic_keywords_follow_oracle_order() {
    crate::compiler_bestow_flying_tests::bestow_aura_preserves_its_attached_flying_grant_with_intrinsic_flying();
    let cases = [
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-000000007201","name":"Generic Double Gift","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment Creature — Spirit","oracle_text":"Bestow {5}{W} (If you cast this card for its bestow cost, it's an Aura spell with enchant creature. It becomes a creature again if it's not attached.)\nDouble strike (This creature deals both first-strike and regular combat damage.)\nEnchanted creature gets +1/+1 and has double strike.","power":"1","toughness":"1","keywords":["Bestow","Double strike"]}"#,
            "Bestow {5}{W}\nDouble strike\nEnchanted creature gets +1/+1 and has double strike.",
        ),
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-000000007202","name":"Generic Flash Gift","layout":"normal","mana_cost":"{1}{G}","type_line":"Enchantment Creature — Satyr","oracle_text":"Flash\nBestow {3}{G}{G} (If you cast this card for its bestow cost, it's an Aura spell with enchant creature. It becomes a creature again if it's not attached.)\nEnchanted creature gets +1/+2.","power":"2","toughness":"2","keywords":["Bestow","Flash"]}"#,
            "Flash\nBestow {3}{G}{G}\nEnchanted creature gets +1/+2.",
        ),
    ];
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (source, expected) in cases {
        let compiled = crate::compile_json_line(source, &ruleset).expect("Bestow compiles");
        assert!(
            !compiled
                .card
                .keywords
                .iter()
                .any(|keyword| keyword == "Bestow")
        );
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("cardpack");
        let pack = crate::load_cardpack(&bytes).expect("loaded cardpack");
        let card = &pack.catalog.cards[0];
        let actual = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(card.id)
            .plain_text(&pack.catalog)
            .expect("rendered rules text");
        assert_eq!(actual, expected, "{}", card.oracle_id);
    }
}
