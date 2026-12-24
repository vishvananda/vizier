use crate::{ReminderPolicy, RulesTextRenderer};

const REMINDER: &str =
    " (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")";

pub(crate) fn assert_composed_investigate_spells_lower_and_render_the_primary_instruction() {
    assert_mixed_subtype_targets_render_without_registry_order_leaking();
    assert_adjacent_investigation_keeps_leading_abilities_and_refuses_extra_text();
    let cards = [
        (
            "Sorcery",
            "Create a 0/3 blue Crab creature token.\nInvestigate.",
        ),
        (
            "Sorcery",
            "Destroy target artifact or enchantment.\nInvestigate.",
        ),
        (
            "Instant",
            "Target creature gets +1/+0 and gains indestructible until end of turn.\nInvestigate.",
        ),
        (
            "Instant",
            "Target creature gets -4/-0 until end of turn.\nInvestigate.",
        ),
        ("Instant", "Tap up to two target creatures.\nInvestigate."),
        (
            "Instant",
            "Tap up to two target creatures.\nInvestigate twice.",
        ),
        ("Instant", "Tap target creature.\nInvestigate."),
    ];
    let source = cards
        .iter()
        .enumerate()
        .map(|(index, (type_line, oracle_text))| {
            serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012}", index + 800),
                "name": format!("Generic Investigate Rider {index}"),
                "layout": "normal",
                "type_line": type_line,
                "oracle_text": format!("{oracle_text}{REMINDER}"),
                "keywords": ["Investigate"],
                "power": null,
                "toughness": null,
            })
            .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n");
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = source
        .lines()
        .map(|line| crate::compile_json_line(line, &ruleset).expect("supported spell rider"))
        .collect::<Vec<_>>();
    for card in &compiled {
        assert_eq!(card.abilities.len(), 1);
    }
    let evidence = crate::draft_evidence(&compiled).expect("evidence");
    let artifact = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&artifact).expect("cardpack");
    for (index, (_, expected)) in cards.iter().enumerate() {
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[index].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(
            report.blocks[0]
                .plain_text(&pack.catalog)
                .expect("rules text"),
            *expected
        );
    }
}

fn assert_mixed_subtype_targets_render_without_registry_order_leaking() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (index, target) in ["Treefolk or Forest", "Elf or Island"].iter().enumerate() {
        let text = format!("{{2}}{{B}}, Sacrifice this creature: Destroy target {target}.");
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012}", index + 8200),
            "name": "Generic Mixed Subtype Removal", "layout": "normal",
            "type_line": "Creature", "power": "2", "toughness": "2",
            "oracle_text": text, "keywords": [],
        })
        .to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).expect("mixed subtype removal");
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let artifact = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("cardpack");
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(
            report.blocks[0]
                .plain_text(&pack.catalog)
                .expect("rules text"),
            text
        );
    }
}

fn assert_adjacent_investigation_keeps_leading_abilities_and_refuses_extra_text() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = |text: &str| {
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000008100",
            "name": "Generic Adjacent Investigator", "layout": "normal", "type_line": "Instant",
            "oracle_text": text, "keywords": [],
        })
        .to_string()
    };
    for separator in [" ", "\n"] {
        let card = crate::compiler::compile_oracle_fixture(
            &source(&format!(
                "Tap up to two target creatures.{separator}Investigate."
            )),
            &ruleset,
        )
        .expect("same-line and adjacent composition");
        assert_eq!(card.abilities.len(), 1);
    }
    let card = crate::compile_json_line(
        &source("Cycling {2}\nCreate a 0/3 blue Crab creature token.\nInvestigate."),
        &ruleset,
    )
    .expect("leading nonspell ability");
    assert_eq!(card.abilities.len(), 2);
    for text in [
        "Tap up to two target creatures. Investigate. Unexpected instruction.",
        "Unexpected instruction.\nTap up to two target creatures.\nInvestigate.",
    ] {
        assert_eq!(
            crate::audit_oracle_fixtures(&source(text), &ruleset).cards[0].status,
            crate::CoverageStatus::Unsupported,
            "{text}"
        );
    }
}
