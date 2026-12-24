use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer, TriggerCapture};

fn fixture(text: &str, keywords: &[&str]) -> String {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000aff1",
        "name": "Generic Afflict Subject", "layout": "normal", "type_line": "Creature",
        "power": "2", "toughness": "3", "oracle_text": text, "keywords": keywords,
    });
    source.to_string()
}
fn compile(text: &str, keywords: &[&str]) -> crate::CompiledCard {
    crate::compile_json_line(&fixture(text, keywords), &crate::default_ruleset().unwrap()).unwrap()
}

pub(crate) fn afflict_compiles_renders_and_roundtrips_numeric_and_independent_instances() {
    for (text, keywords, amounts) in [
        ("Afflict 0", vec![], vec![0]),
        ("Afflict 1", vec![], vec![1]),
        ("Afflict 12", vec!["Afflict"], vec![12]),
        (
            "Afflict 2 (Whenever this creature becomes blocked, defending player loses 2 life.)",
            vec!["Afflict"],
            vec![2],
        ),
        ("Flying, afflict 3", vec!["Flying", "Afflict"], vec![3]),
        ("Afflict 1\nAfflict 2", vec!["Afflict"], vec![1, 2]),
        ("Afflict 1, afflict 2", vec!["Afflict"], vec![1, 2]),
    ] {
        let card = compile(text, &keywords);
        assert_eq!(card.coverage.status, CoverageStatus::Parsed, "{text}");
        assert_eq!(card.abilities.len(), amounts.len(), "{text}");
        for (ability, amount) in card.abilities.iter().zip(&amounts) {
            let trigger = ability.spec.trigger.as_ref().unwrap();
            assert_eq!(trigger.event, crate::TriggerEventKind::BecomesBlocked);
            assert_eq!(trigger.subject, crate::TriggerSubject::Source);
            assert_eq!(
                ability.program,
                crate::compiler_effects::player_effect_trigger(
                    -i64::from(*amount),
                    false,
                    vizier_rules::ProposalKind::LifeChange,
                )
            );
        }
        let rules = crate::default_ruleset().unwrap();
        let source = fixture(text, &keywords);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
        for ability in &catalog.abilities {
            assert_eq!(
                ability.trigger.as_ref().unwrap().captures,
                [TriggerCapture::DefendingPlayer]
            );
        }
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let report = RulesTextRenderer::new(&catalog, policy).render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let rendered = report.plain_text(&catalog).unwrap();
            let keywords = keywords
                .iter()
                .map(std::string::ToString::to_string)
                .collect::<Vec<_>>();
            let clauses = |text: &str| {
                crate::normalize_oracle_for_comparison(text, &keywords)
                    .unwrap()
                    .replace(", ", " ")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_ascii_lowercase()
            };
            assert_eq!(clauses(text), clauses(&rendered));
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}
