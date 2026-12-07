use super::*;
use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn empty_hand_static_activation_and_trigger_compile_and_render() {
    empty_hand_activation_preserves_only_the_printed_ability_word();
    let ruleset = default_ruleset().unwrap();
    for text in [
        "Hellbent — This creature has shadow as long as you have no cards in hand.",
        "Hellbent — This creature has flying as long as you have no cards in hand.",
        "Hellbent — This creature gets +2/+1 as long as you have no cards in hand.",
        "Hellbent — This creature gets +5/+3 as long as you have no cards in hand.",
        "Hellbent — {T}, Sacrifice a creature or land: Draw a card. Activate only if you have no cards in hand.",
        "Hellbent — When this creature dies, if you have no cards in hand, target creature gets -3/-3 until end of turn.",
        "Hellbent — When this creature dies, if you have no cards in hand, target creature gets +2/+4 until end of turn.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000992", "name":"Generic Empty Hand Subject", "layout":"normal", "type_line":"Creature", "oracle_text":text, "keywords":["Hellbent"], "power":"2", "toughness":"4"});
        let compiled = compile_json_line(&source.to_string(), &ruleset).expect(text);
        assert_eq!(
            compiled.abilities.len(),
            1,
            "ability word adds no keyword ability"
        );
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &linked).expect(text);
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

pub(crate) fn empty_hand_condition_lowers_to_hand_query() {
    let source = Register::new(0, vizier_rules::ValueType::Object);
    let controller = Register::new(1, vizier_rules::ValueType::Player);
    let count = Register::new(2, vizier_rules::ValueType::Int);
    let zero = Register::new(3, vizier_rules::ValueType::Int);
    let holds = Register::new(4, vizier_rules::ValueType::Bool);
    let operations = guard_operations(controller, count, zero, holds);
    assert!(
        matches!(&operations[0], Operation::Query {kind: QueryKind::PlayerHandSize, inputs, ..} if inputs == &[controller])
    );
    assert!(
        !operations
            .iter()
            .any(|op| matches!(op, Operation::Query {inputs, ..} if inputs.contains(&source)))
    );
    assert_eq!(
        lower_condition(&EffectCondition::SourceControllerHandEmpty, false)
            .unwrap()
            .quantifier,
        crate::PermanentSetQuantifier::SourceControllerHandEmpty
    );
}

fn empty_hand_activation_preserves_only_the_printed_ability_word() {
    for (type_line, text) in [
        (
            "Artifact",
            "{2}, {T}: Draw a card. Activate only if you have no cards in hand.",
        ),
        (
            "Land",
            "{T}: Add {C}. ({C} represents colorless mana.)\n{2}{C}, {T}: Draw a card. Activate only if you have no cards in hand.",
        ),
        (
            "Creature",
            "{T}, Sacrifice a creature or land: Draw a card. Activate only if you have no cards in hand.",
        ),
        (
            "Creature",
            "Hellbent — {T}, Sacrifice a creature or land: Draw a card. Activate only if you have no cards in hand.",
        ),
        (
            "Artifact",
            "Hellbent — {2}, {T}: Draw a card. Activate only if you have no cards in hand.\n{1}, {T}: Draw a card. Activate only if you have no cards in hand.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000993",
            "name": "Generic Empty Hand Activation",
            "layout": "normal",
            "type_line": type_line,
            "oracle_text": text,
            "power": "2",
            "toughness": "4",
        });
        let source = source.to_string();
        let rules = default_ruleset().expect("rules");
        let compiled = compile_json_line(&source, &rules).expect(text);
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("loaded artifact");
        assert_eq!(
            crate::encode_cardpack(&loaded).expect("encoded artifact"),
            bytes
        );
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        let actual = report.plain_text(&loaded.catalog).expect("rendered text");
        assert_eq!(
            crate::normalize_oracle_for_comparison(&actual, &[]).unwrap(),
            crate::normalize_oracle_for_comparison(text, &[]).unwrap(),
        );
    }
}
