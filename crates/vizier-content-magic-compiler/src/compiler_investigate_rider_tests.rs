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
    for (index, card) in compiled.iter().enumerate() {
        assert_eq!(card.abilities.len(), 1);
        assert_eq!(card.tokens.len(), if index == 0 { 2 } else { 1 });
    }
    let mut fake_clue = compiled[0].abilities[0].spec.clone();
    let Some(crate::EffectSpec::CreateToken { token, .. }) = fake_clue.effects.last_mut() else {
        panic!("Clue effect");
    };
    token.abilities.clear();
    assert!(super::primary_spec(&fake_clue).is_none());
    let evidence = crate::draft_evidence(&compiled).expect("evidence");
    let artifact = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&artifact).expect("cardpack");
    assert_renderer_refuses_wrong_token_binding(&pack.catalog);
    for (index, (_, expected)) in cards.iter().enumerate() {
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[index].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(
            report.blocks[0]
                .plain_text(&pack.catalog)
                .expect("rules text"),
            format!("{expected}{REMINDER}")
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
        let card = crate::compile_json_line(
            &source(&format!(
                "Tap up to two target creatures.{separator}Investigate."
            )),
            &ruleset,
        )
        .expect("same-line and adjacent composition");
        assert_eq!(card.abilities.len(), 1);
        assert_eq!(card.abilities[0].spec.effects.len(), 2);
    }
    let card = crate::compile_json_line(
        &source("Cycling {2}\nCreate a 0/3 blue Crab creature token.\nInvestigate."),
        &ruleset,
    )
    .expect("leading nonspell ability");
    assert_eq!(card.abilities.len(), 2);
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.spec.effects.len() == 2)
    );
    for text in [
        "Tap up to two target creatures. Investigate. Unexpected instruction.",
        "Unexpected instruction.\nTap up to two target creatures.\nInvestigate.",
        "Tap up to two target creatures.\nInvestigate twice.",
    ] {
        assert_eq!(
            crate::audit_oracle_fixtures(&source(text), &ruleset).cards[0].status,
            crate::CoverageStatus::Unsupported,
            "{text}"
        );
    }
}

fn assert_renderer_refuses_wrong_token_binding(catalog: &crate::DefinitionCatalog) {
    let mut catalog = catalog.clone();
    let card_id = catalog.cards[0].id;
    let ability = catalog
        .abilities
        .iter()
        .find(|ability| ability.token_definitions.len() == 2)
        .expect("two-token ability");
    let resolution = ability.programs.resolution.expect("resolution");
    let program =
        &mut catalog.programs[usize::try_from(resolution.index()).expect("program index")];
    let first_definition = program
        .parameters
        .iter()
        .find(|parameter| parameter.value_type == vizier_rules::ValueType::Definition)
        .copied()
        .expect("first definition");
    let last_create = program
        .operations
        .iter_mut()
        .rev()
        .find(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::CreateToken,
                    ..
                }
            )
        })
        .expect("Clue proposal");
    let vizier_rules::Operation::ProposeEvent { inputs, .. } = last_create else {
        unreachable!();
    };
    inputs[0] = first_definition;
    let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(card_id);
    assert!(
        !report.errors.is_empty(),
        "a Crab proposal cannot render as investigation"
    );
}
