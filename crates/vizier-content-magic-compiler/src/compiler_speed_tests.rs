use crate::{ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset};

const TRIGGER: &str =
    "At the beginning of your end step, you draw X cards and lose X life, where X is your speed.";

pub(crate) fn oracle_speed_keyword_and_query_lower_and_render_without_metadata() {
    let ruleset = default_ruleset().unwrap();
    for (index, text) in [
        "Start your engines!".to_owned(),
        "Start your engines! (If you have no speed, it starts at 1. It increases once on each of your turns when an opponent loses life. Max speed is 4.)".to_owned(),
        format!("Start your engines!\n{TRIGGER}"),
        TRIGGER.to_owned(),
    ].into_iter().enumerate() {
        let source = serde_json::json!({"oracle_id":format!("00000000-0000-0000-0000-00000000908{index}"), "name":"Generic Speed Subject", "layout":"normal", "mana_cost":"{1}", "type_line":"Artifact", "oracle_text":text});
        let card = compile_json_line(&source.to_string(), &ruleset).unwrap();
        if text.contains("where X") {
            assert_eq!(card.abilities[0].program, vizier_content_magic::speed_program::draw_and_lose_life());
        }
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        if text.contains("Start your engines!") { linked.verify(&vizier_content_magic::speed_program::increase()).unwrap(); }
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id).plain_text(&catalog).unwrap();
        assert_eq!(rendered, crate::compiler_reminder::strip(&text).unwrap().trim());
    }
}

pub(crate) fn unprinted_keyword_does_not_claim_speed() {
    let ruleset = default_ruleset().unwrap();
    let source = serde_json::json!({"oracle_id":"00000000-0000-0000-0000-000000009089", "name":"Generic Near Miss", "layout":"normal", "mana_cost":"{1}", "type_line":"Creature", "power":"1", "toughness":"1", "oracle_text":"", "keywords":["Start your engines!"]});
    let card = compile_json_line(&source.to_string(), &ruleset).unwrap();
    assert!(
        !card
            .card
            .keywords
            .iter()
            .any(|keyword| keyword == "Start your engines!")
    );
}

pub(crate) fn assert_speed_contracts() {
    crate::compiler_max_speed_tests::max_speed_compiles_and_renders_typed_conditional_abilities();

    oracle_speed_keyword_and_query_lower_and_render_without_metadata();
    unprinted_keyword_does_not_claim_speed();
}
