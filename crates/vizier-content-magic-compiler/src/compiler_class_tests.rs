use crate::CardCoverage;

fn compile(text: &str) -> Result<crate::CompiledCard, Box<CardCoverage>> {
    crate::compile_json_line(&serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000716", "name": "Generic Class", "layout": "class",
        "type_line": "Enchantment — Class", "mana_cost": "{U}", "oracle_text": text,
        "keywords": [], "set": "TST", "collector_number": "1"
    }).to_string(), &crate::default_ruleset().unwrap())
}

pub(crate) fn level_frames_lower_with_typed_gates() {
    crate::compiler_saga::tests::chapters_and_read_ahead_lower_to_typed_effects();
    crate::compiler_saga::tests::malformed_symbols_and_missing_chapters_are_refused();
    crate::compiler_saga::roundtrip_tests::chapter_frames_render_and_decode();
    let card = compile("You have no maximum hand size.\n{2}{U}: Level 2\nWhen this Class becomes level 2, draw two cards.\n{4}{U}: Level 3\nWhenever you draw a card, put a +1/+1 counter on target creature you control.").unwrap();
    assert_eq!(
        card.abilities
            .iter()
            .map(|a| a.class_level)
            .collect::<Vec<_>>(),
        vec![None, None, Some(2), None, Some(3)]
    );
    assert_eq!(
        card.abilities[1].spec.activation.as_ref().unwrap().timing,
        crate::ActivationTiming::Sorcery
    );
    assert_eq!(
        card.abilities[2].spec.trigger.as_ref().unwrap().event,
        crate::TriggerEventKind::ClassLevel(2)
    );
    assert_eq!(
        card.abilities[4].spec.trigger.as_ref().unwrap().event,
        crate::TriggerEventKind::DrawCard
    );
}

pub(crate) fn skips_and_lookalike_level_headers_are_rejected() {
    assert!(compile("You have no maximum hand size.\n{U}: Level 3\nDraw a card.").is_err());
    assert!(compile("You have no maximum hand size.\n{U}: Level 2 extra\nDraw a card.").is_err());
    let card = compile("You have no maximum hand size.\n{U}: Level 2\nYou have no maximum hand size.\n{U}: Level 3\nYou have no maximum hand size.").unwrap();
    assert_eq!(card.abilities.last().unwrap().class_level, Some(3));
}
