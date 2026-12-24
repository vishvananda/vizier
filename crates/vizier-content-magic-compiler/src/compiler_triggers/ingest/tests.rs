use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer, TargetPredicate, TriggerSubject};

fn source(text: &str) -> String {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000001115",
        "name": "Generic Prefix Exiler", "layout": "normal", "type_line": "Creature",
        "power": "2", "toughness": "3", "oracle_text": text, "keywords": if text.contains("Flying") { vec!["Flying", "Ingest"] } else { vec!["Ingest"] },
    });
    source.to_string()
}

fn compile(text: &str) -> crate::CompiledCard {
    crate::compile_json_line(&source(text), &crate::default_ruleset().unwrap()).unwrap()
}

pub(crate) fn ingest_compiles_renders_and_roundtrips_independent_instances() {
    for (text, instances) in [
        ("Ingest", 1),
        (
            "Ingest (Whenever this creature deals combat damage to a player, that player exiles the top card of their library.)",
            1,
        ),
        ("Flying, ingest", 1),
        ("Ingest\nIngest", 2),
        ("Ingest, ingest", 2),
    ] {
        let card = compile(text);
        assert!(
            card.abilities
                .iter()
                .all(crate::catalog_builder::display::is_node_lowered)
        );
        assert_eq!(card.coverage.status, CoverageStatus::Parsed, "{text}");
        assert_eq!(card.abilities.len(), instances, "{text}");
        for ability in &card.abilities {
            assert_eq!(
                ability.program,
                vizier_content_magic::ingest_program::program()
            );
        }
        let rules = crate::default_ruleset().unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
        for ability in &catalog.abilities {
            let trigger = ability.trigger.as_ref().unwrap();
            assert_eq!(trigger.subject, TriggerSubject::SourceCombatDamage);
            assert_eq!(trigger.object_filter, Some(TargetPredicate::Player));
            assert!(trigger.captures.is_empty());
        }
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let report = RulesTextRenderer::new(&catalog, policy).render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let rendered = report.plain_text(&catalog).unwrap();
            assert_eq!(rendered.to_lowercase().matches("ingest").count(), instances);
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source(text), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}
