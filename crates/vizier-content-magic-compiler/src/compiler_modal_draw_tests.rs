use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset,
    ruleset_for_cards,
};
use vizier_rules::{Operation, ProposalKind};

pub(crate) fn run() {
    modal_draw_composes_spell_activation_and_entry_without_identity();
    draw_token_modes_and_opponent_tap_roundtrip_typed_artifacts();
    modal_draw_rejects_changed_recipient_delays_and_incomplete_modes();
}

fn compile_and_render(name: &str, type_line: &str, text: &str) -> crate::CompiledCard {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000d041",
        "name": name, "layout": "normal", "type_line": type_line,
        "oracle_text": text, "power": "2", "toughness": "2",
    });
    let ruleset = default_ruleset().unwrap();
    let mut compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
    assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
    let original = compiled.clone();
    for ability in &mut compiled.abilities {
        ability.source.clear();
    }
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = build_catalog(vec![compiled.clone()], &linked).unwrap();
    crate::catalog_ability_shapes(&catalog).unwrap();
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    // Printed self references survive source removal through typed name traits.
    let expected = crate::compiler_reminder::strip(text)
        .unwrap()
        .trim()
        .to_owned();
    assert_eq!(rendered.plain_text(&catalog).unwrap(), expected);
    original
}

fn modal_draw_composes_spell_activation_and_entry_without_identity() {
    for name in ["Generic", "Unrelated Sage"] {
        for (type_line, header) in [
            ("Instant", "Choose one —".to_owned()),
            ("Instant", "Choose two —".to_owned()),
            ("Artifact", "{1}: Choose one —".to_owned()),
            (
                "Creature — Human",
                "When this creature enters, choose one —".to_owned(),
            ),
            (
                "Creature — Human",
                format!("When {name} enters, choose one —"),
            ),
        ] {
            let text =
                format!("{header}\n• Destroy target artifact or enchantment.\n• Draw a card.");
            let compiled = compile_and_render(name, type_line, &text);
            let ability = &compiled.abilities[0];
            let choice = ability.spec.mode_choice.as_ref().unwrap();
            assert_eq!(choice.modes[1].targets.len(), 0);
            let draw = &ability.modes[1].program;
            assert!(draw.operations.iter().any(|op| matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                }
            )));
            assert!(!draw.operations.iter().any(|op| matches!(
                op,
                Operation::NativeCall { .. } | Operation::ValidateTarget { .. }
            )));
        }
    }
    compile_and_render(
        "Generic, Sage",
        "Creature — Human",
        "When Generic enters, choose one —\n• Create a 1/1 colorless Robot Hero artifact creature token with flying.\n• Draw a card.",
    );
}

fn draw_token_modes_and_opponent_tap_roundtrip_typed_artifacts() {
    for text in [
        "Draw a card. Investigate. (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")",
        "Choose one —\n• Destroy target enchantment.\n• Draw a card. Create a Food token. (It's an artifact with \"{2}, {T}, Sacrifice this token: You gain 3 life.\")",
        "Choose one —\n• Destroy target enchantment.\n• Draw two cards. Create a Treasure token.",
        "Choose two —\n• Counter target spell.\n• Return target permanent to its owner's hand.\n• Tap all creatures your opponents control.\n• Draw a card.",
    ] {
        let compiled = compile_and_render("Generic", "Instant", text);
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000d041",
            "name": "Generic", "layout": "normal", "type_line": "Instant",
            "oracle_text": text, "power": "2", "toughness": "2",
        })
        .to_string();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        let expected = crate::compiler_reminder::strip(text)
            .unwrap()
            .trim()
            .to_owned();
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), expected);
        for mode in &compiled.abilities[0].modes {
            assert!(
                !mode
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(op, Operation::NativeCall { .. }))
            );
        }
    }
}

#[test]
fn modal_token_binding_preserves_both_surrounding_draws() {
    let text = "Choose one —\n• Destroy target artifact.\n• Draw a card. Create a Food token. Draw a card.";
    let card = crate::compiler_modal::compile_test_modal(text, &[]).unwrap();
    let ability = &card.abilities[0];
    let tokens = &ability.spec.mode_choice.as_ref().unwrap().extension.tokens;
    assert_eq!(tokens.iter().map(Vec::len).collect::<Vec<_>>(), [0, 1]);
    let events: Vec<_> = ability.modes[1]
        .program
        .operations
        .iter()
        .filter_map(|op| {
            if let Operation::ProposeEvent { kind, .. } = op {
                Some(*kind)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        events,
        [
            ProposalKind::Draw,
            ProposalKind::CreateToken,
            ProposalKind::Draw
        ]
    );
}

fn modal_draw_rejects_changed_recipient_delays_and_incomplete_modes() {
    for instruction in [
        "Draw a card instead.",
        "Draw a card. Create an unknown token.",
    ] {
        let text = format!("Choose one —\n• Destroy target artifact.\n• {instruction}");
        assert!(
            crate::compiler_modal::compile_test_modal(&text, &[]).is_err(),
            "{text}"
        );
    }
    // The controller of a triggered ability chooses its mode as the ability
    // goes on the stack (rule 603.3c). A mode reads the permanent of the
    // event, and the catalog checks the captured entrant on such a mode.
    let compile = |header: &str, first: &str, second: &str| {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000d041",
            "name": "Generic", "layout": "normal", "type_line": "Creature — Human",
            "oracle_text": format!("{header}, choose one —\n• {first}\n• {second}"),
            "power": "2", "toughness": "2",
        })
        .to_string();
        crate::compile_oracle_fixture(&source, &default_ruleset().unwrap())
    };
    for header in ["When another creature enters", "When this creature dies"] {
        assert!(
            compile(header, "Destroy target artifact.", "Draw a card.").is_ok(),
            "{header}"
        );
    }
    let entered = compile(
        "When another creature enters",
        "Destroy that creature.",
        "Draw a card.",
    )
    .unwrap();
    let ruleset = default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&entered)).unwrap();
    let catalog = crate::build_catalog(vec![entered], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let modes = &catalog.abilities[0].mode_choice.as_ref().unwrap().modes;
    assert_eq!(modes.len(), 2);
    assert!(modes[0].targets.is_empty());
    let program = catalog.program(modes[0].program).unwrap();
    let objects = program
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == vizier_rules::ValueType::Object)
        .copied()
        .collect::<Vec<_>>();
    let [creature] = objects.as_slice() else {
        panic!("the entering creature: {program:?}");
    };
    // The destruction takes the creature as its target value and allows
    // regeneration (rule 701.19).
    let [
        ..,
        Operation::AsTarget { out: target, input },
        Operation::ConstBool {
            out: allowed,
            value: true,
        },
        Operation::ApplyAction {
            kind: vizier_rules::ActionKind::DestroyObject,
            inputs,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("the destruction: {program:?}");
    };
    assert_eq!(input, creature);
    assert_eq!(inputs, &[*target, *allowed]);
    // A later mode reads it too: the ability holds the program of that mode.
    let later = compile(
        "When another creature enters",
        "Draw a card.",
        "Destroy that creature.",
    )
    .unwrap();
    assert_eq!(
        later.abilities[0].program,
        later.abilities[0].modes[1].program
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&later)).unwrap();
    let catalog = crate::build_catalog(vec![later], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn printed_ransom_note_compiles_all_modes_and_renders() {
    let source = r#"{"oracle_id":"49c0aac5-d650-4ada-a194-3bf77f104bc1","name":"Ransom Note","scryfall_uri":"https://scryfall.com/card/mkc/45/ransom-note?utm_source=api","layout":"normal","mana_cost":"{1}","type_line":"Artifact — Clue","oracle_text":"When this artifact enters, surveil 1.\n{2}, Sacrifice this artifact: Choose one —\n• Cloak the top card of your library.\n• Goad target creature.\n• Draw a card.","colors":[],"color_identity":[],"keywords":["Surveil","Goad","Cloak"],"all_parts":[{"id":"05f9437a-50c2-415f-afa9-39f64f3aa3da","component":"combo_piece","name":"Ransom Note","type_line":"Artifact — Clue","uri":"https://api.scryfall.com/cards/05f9437a-50c2-415f-afa9-39f64f3aa3da"},{"id":"241b3b6d-a25f-4a43-b5d6-1d1079e7e498","component":"combo_piece","name":"A Mysterious Creature","type_line":"Creature","uri":"https://api.scryfall.com/cards/241b3b6d-a25f-4a43-b5d6-1d1079e7e498"}],"games":["paper","mtgo"],"set":"mkc","collector_number":"45"}"#;
    let card = crate::compile_oracle_fixture(source, &default_ruleset().unwrap())
        .expect("printed Ransom Note");
    let mut activations = card.abilities.iter().filter_map(|ability| {
        (ability.spec.kind == crate::AbilityKind::Activated)
            .then_some(ability.spec.mode_choice.as_ref())
            .flatten()
    });
    let modes = &activations.next().expect("printed activated modes").modes;
    assert!(activations.next().is_none());
    assert_eq!(modes.len(), 3);
    assert!(modes[0].targets.is_empty());
    assert_eq!(modes[1].targets.len(), 1);
    assert!(modes[2].targets.is_empty());
    let evidence = crate::draft_evidence(&[card]).expect("evidence");
    let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&artifact).expect("pack");
    let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&loaded.catalog).unwrap(),
        "When this artifact enters, surveil 1.\n{2}, Sacrifice this artifact: Choose one —\n• Cloak the top card of your library.\n• Goad target creature.\n• Draw a card."
    );
}
