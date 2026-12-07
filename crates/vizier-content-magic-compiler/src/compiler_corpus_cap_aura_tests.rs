use crate::{compile_json_line, default_ruleset};

pub(crate) fn assert_contracts() {
    assigned_aura_shapes_compile_from_oracle_text();
    crate::compiler_hand_size_condition::tests::guards_at_least_the_requested_hand_size();
    crate::compiler_source_counter_draw::tests::source_counter_draw_queries_its_source_and_proposes_that_many_cards();
    crate::compiler_source_power_condition::tests::guards_against_the_current_source_power();
    crate::compiler_trigger_died_condition::tests::builds_a_fail_fast_creature_death_count_guard();
    crate::compiler_triggers::attached_counter_draw::tests::attached_creature_death_draws_for_the_source_aura_counter_count();
    crate::compiler_triggers::entry_attached_counter::tests::aura_entry_places_the_counter_on_its_attached_creature();
    crate::compiler_triggers::source_attack_double_counter::tests::counter_doubling_checks_the_resulting_power_threshold();
    crate::compiler_triggers::source_attack_hand_size::tests::attaches_the_intervening_hand_size_condition_to_the_attack_trigger();
}

pub(crate) fn assigned_aura_shapes_compile_from_oracle_text() {
    let cards = [
        (
            "Generic Untap Reward Aura",
            "{1}{G}",
            "Enchant creature\nEnchanted creature has \"Whenever this creature becomes untapped, put two +1/+1 counters on it, then you gain 2 life and draw a card. This ability triggers only once each turn.\"",
        ),
        (
            "Generic Page Research Aura",
            "{U}",
            "Enchant creature\nAt the beginning of your upkeep, you may put a page counter on this Aura.\nWhen enchanted creature dies, draw a card for each page counter on this Aura.",
        ),
        (
            "Generic Hand Size Aura",
            "{2}{U}",
            "Enchant creature\nWhen this Aura enters, draw two cards.\nEnchanted creature has \"You have no maximum hand size\" and \"Whenever this creature attacks, if you have ten or more cards in hand, it gets +10/+10 until end of turn.\"",
        ),
        (
            "Generic Counter Growth Aura",
            "{1}{G}",
            "Enchant creature\nWhen this Aura enters, put a +1/+1 counter on enchanted creature.\nEnchanted creature has \"Whenever this creature attacks, double the number of +1/+1 counters on it. Then if it has power 10 or greater, draw a card.\"",
        ),
    ];
    let ruleset = default_ruleset().expect("ruleset");
    let errors = cards
        .into_iter()
        .enumerate()
        .filter_map(|(index, (name, mana_cost, oracle_text))| {
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{index:012x}"),
                "name": name,
                "layout": "normal",
                "mana_cost": mana_cost,
                "type_line": "Enchantment — Aura",
                "oracle_text": oracle_text,
                "keywords": ["Enchant"],
            })
            .to_string();
            let compiled = match compile_json_line(&source, &ruleset) {
                Ok(compiled) => compiled,
                Err(error) => return Some(format!("{name}: {error:#?}")),
            };
            if name == "Generic Counter Growth Aura" {
                crate::compiler_trigger_counter_double_power_draw::tests::doubles_counter_total_before_testing_power_and_drawing(&compiled);
            }
            let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
            let encoded = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
            let pack = crate::load_cardpack(&encoded).expect("decode artifact");
            assert_eq!(
                crate::encode_cardpack(&pack).expect("encode artifact"),
                encoded
            );
            let catalog = pack.catalog;
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            if !rendered.is_complete() {
                return Some(format!("{name}: {:?}", rendered.errors));
            }
            let text = rendered.plain_text(&catalog).expect("rules text");
            (text != oracle_text).then(|| format!("{name}: {text:?} != {oracle_text:?}"))
        })
        .collect::<Vec<_>>();

    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
