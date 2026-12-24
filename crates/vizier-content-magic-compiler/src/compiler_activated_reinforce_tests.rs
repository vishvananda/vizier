use crate::{
    AbilityZone, ActivationSourceDisposition, ActivationTiming, CounterKind, CoverageStatus,
    PermanentType, ReminderPolicy, RulesTextRenderer, TargetSpecPredicate, audit_oracle_fixtures,
    compile_cardpack_artifact, compile_json_line, default_ruleset, draft_evidence, encode_cardpack,
    load_cardpack,
};

fn source(kind: &str, text: &str) -> String {
    serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000007277", "name":"Generic Reinforcer",
        "layout":"normal", "type_line":kind, "power":"3", "toughness":"2",
        "oracle_text":text, "keywords":["Reinforce"]
    })
    .to_string()
}

fn oracle_codec_and_rendering() {
    let base = default_ruleset().unwrap();
    for (kind, amount, cost, word) in [
        ("Creature", 1, "{1}{W}", "a"),
        ("Instant", 2, "{2}{G}", "two"),
        ("Land", 3, "{1}{W}", "three"),
        ("Sorcery", 5, "{B/G}", "five"),
    ] {
        let keyword_text = format!("Reinforce {amount}—{cost}");
        let reminder = format!(
            "{keyword_text} ({cost}, Discard this card: Put {word} +1/+1 counter{} on target creature.)",
            if amount == 1 { "" } else { "s" }
        );
        for text in [&keyword_text, &reminder] {
            let source = source(kind, text);
            let compiled = compile_json_line(&source, &base).unwrap();
            let ability = &compiled.abilities[0];
            assert!(matches!(
                ability.program.operations.as_slice(),
                [vizier_rules::Operation::ValidateTarget { target, target_spec: 1 },
                vizier_rules::Operation::ConstInt { out: counter, value: kind },
                vizier_rules::Operation::ConstInt { out: count, value },
                vizier_rules::Operation::ProposeEvent { kind: vizier_rules::ProposalKind::CounterChange, inputs },
                vizier_rules::Operation::Return]
                if *kind == CounterKind::PlusOnePlusOne.runtime_tag()
                    && *value == amount && inputs == &[*target, *counter, *count]
            ));
            let activation = ability.spec.activation.as_ref().unwrap();
            assert_eq!(ability.spec.active_zones, [AbilityZone::Hand]);
            assert_eq!(activation.timing, ActivationTiming::Any);
            assert_eq!(
                activation.source_disposition,
                ActivationSourceDisposition::Discard
            );
            assert!(!activation.taps_source);
            assert_eq!(ability.spec.targets.len(), 1);
            assert_eq!(
                ability.spec.targets[0].predicate,
                TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
            );
            let evidence = draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = load_cardpack(&bytes).unwrap();
            assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
            for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
                let report = RulesTextRenderer::new(&loaded.catalog, policy)
                    .render_card(loaded.catalog.cards[0].id);
                assert!(report.is_complete(), "{:?}", report.errors);
                let rendered = report.plain_text(&loaded.catalog).unwrap();
                assert_eq!(
                    crate::normalize_oracle_for_comparison(&rendered, &["Reinforce".into()])
                        .unwrap(),
                    keyword_text
                );
            }
        }
    }
    for text in ["Reinforce 2", "Reinforce 2—{W}: Draw a card."] {
        assert_eq!(
            audit_oracle_fixtures(&source("Creature", text), &base).cards[0].status,
            CoverageStatus::Unsupported
        );
    }
}

// Run beside the accepted keyword-family test so the canonical test inventory stays fixed.
pub(crate) fn assert_reinforce_contract() {
    oracle_codec_and_rendering();
}
