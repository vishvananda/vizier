use crate::{ReminderPolicy, RulesTextRenderer};

// Recipient impact: new count queries and an X-dependent graveyard cost use
// shared typed proposals and the existing payment planner. Native foundation
// draw_life.devotion/creatures/subtype/exile_x and their zero/foreign variants
// cover the semantic boundaries. PlayerView support remains unverified on this
// pinned lane; this packet claims no unified-base recipient report.
// Scope ruling: the pre-existing payment planner cannot exile a mana artifact
// sacrificed during the same spell's payment. That shared graveyard-exile cost
// gap is outside this family; its reproducer is excluded from this packet.
pub(crate) fn generic_bindings_compile_render_and_roundtrip() {
    let ruleset = crate::default_ruleset().unwrap();
    let mut forms = vec![
        ("Sorcery", "{2}{B}", "Converge — You draw X cards and you lose X life, where X is the number of colors of mana spent to cast this spell.".to_owned()),
        ("Sorcery", "{3}", "You draw X cards and you lose X life, where X is the number of colors of mana spent to cast this spell.".to_owned()),
        ("Creature — Elf", "{1}{G}", "When this creature enters, you draw X cards and you lose X life, where X is the number of Elves you control.".to_owned()),
        ("Sorcery", "{2}{B}{B}", "You draw X cards and you lose X life, where X is the number of creatures you control.".to_owned()),
        ("Creature — Vampire Knight", "{3}{B}{B}", "When this creature enters, you draw X cards and you lose X life, where X is the number of Vampires you control.".to_owned()),
        ("Creature — Wizard", "{1}{U}", "When this creature enters, you draw X cards and you lose X life, where X is the number of Wizards you control.".to_owned()),
        ("Instant", "{X}{B}", "As an additional cost to cast this spell, exile X cards from your graveyard.\nYou draw X cards and you lose X life.".to_owned()),
    ];
    for color in ["white", "blue", "black", "red", "green"] {
        forms.push((
            "Sorcery",
            "{4}{B}",
            format!("You draw X cards and you lose X life, where X is your devotion to {color}."),
        ));
    }
    for (type_line, mana_cost, text) in forms {
        let mut source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d1f1", "name":"Generic Bound Quantity", "layout":"normal", "type_line":type_line, "mana_cost":mana_cost, "power":"2", "toughness":"3", "oracle_text":text});
        if !type_line.starts_with("Creature") {
            source.as_object_mut().unwrap().remove("power");
            source.as_object_mut().unwrap().remove("toughness");
        }
        let source = source.to_string();
        let card = crate::compile_oracle_fixture(&source, &ruleset)
            .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let evidence = crate::draft_evidence(&[card]).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence)
            .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&loaded.catalog).unwrap(), text);
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let program = loaded
            .catalog
            .program(loaded.catalog.abilities[0].programs.resolution.unwrap())
            .unwrap();
        assert!(
            matches!(program.operations.as_slice(), [.., vizier_rules::Operation::ProposeEvent { kind: vizier_rules::ProposalKind::Draw, inputs: draw }, vizier_rules::Operation::CheckedNegate { input, .. }, vizier_rules::Operation::ProposeEvent { kind: vizier_rules::ProposalKind::LifeChange, .. }, vizier_rules::Operation::Return] if draw[1] == *input)
        );
    }
}
