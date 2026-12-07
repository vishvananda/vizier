use crate::*;
use vizier_rules::{Operation, ProposalKind, QueryKind};

fn source(text: &str, card_type: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009901",
        "name": "Generic Returning Subject", "layout": "normal",
        "mana_cost": "{3}{U}", "type_line": card_type,
        "oracle_text": text, "power": "3", "toughness": "2",
    })
    .to_string()
}

pub(crate) fn assert_source_return_discard_cost() {
    let ruleset = default_ruleset().expect("ruleset");
    for (card_type, subject) in [
        ("Creature — Griffin", "creature"),
        ("Artifact", "artifact"),
        ("Enchantment", "enchantment"),
        ("Land", "land"),
    ] {
        let oracle =
            format!("{{1}}{{U}}, Discard a card: Return this {subject} to its owner's hand.");
        let text = source(&oracle, card_type);
        let compiled = compile_json_line(&text, &ruleset).expect("source-return activation");
        let ability = &compiled.abilities[0];
        assert_eq!(
            ability.spec.additional_costs,
            vec![AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::DiscardChosenCard
            )]
        );
        assert_eq!(
            ability.spec.effects,
            vec![EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(
                crate::SourceMovement {
                    object: vizier_content_text::effect::SourceMovementObject::Source,
                    optional: false,
                    followup: None,
                    destination: ZoneMoveDestination::OwnerHand
                }
            ))]
        );
        assert!(ability.spec.targets.is_empty());
        assert!(ability.spec.duration.is_none());
        let activation = ability.spec.activation.as_ref().expect("activation");
        assert_eq!(
            activation.mana_cost.as_ref().expect("mana cost").symbols,
            vec![ManaSymbol::Generic(1), ManaSymbol::Kind(ManaKind::Blue)]
        );
        assert!(!activation.taps_source);
        assert_eq!(
            activation.source_disposition,
            ActivationSourceDisposition::None
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::Query {
                kind: QueryKind::Owner,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            }
        )));
        let evidence = draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = compile_cardpack_artifact(&text, &evidence).expect("artifact");
        let loaded = load_cardpack(&bytes).expect("loaded");
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), bytes);
        assert_eq!(
            loaded.catalog.abilities[0].additional_costs,
            vec![vizier_content_magic::AdditionalCostDefinition::DiscardChosenCard]
        );
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let rendered_text = rendered.plain_text(&loaded.catalog).expect("rules text");
        assert_eq!(rendered_text, oracle);
    }
    for oracle in [
        "{1}{U}, Discard two cards: Return this creature to its owner's hand.",
        "{1}{U}, Discard a card: Return this creature to its owner's library.",
    ] {
        assert!(
            compile_json_line(&source(oracle, "Creature"), &ruleset).is_err(),
            "{oracle}"
        );
    }
}
