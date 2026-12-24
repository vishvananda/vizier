use vizier_rules::{ActionKind, Operation, QueryKind, RegionKind};

use crate::{EffectSpec, TargetSpecPredicate, ZoneMoveDestination};

const RETURN: &str = "Return target permanent to its owner's hand.";

fn source(text: &str, card_type: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000988",
        "name": "Generic Permanent Return",
        "layout": "normal",
        "mana_cost": "{U}",
        "type_line": card_type,
        "oracle_text": text,
        "keywords": [],
    })
    .to_string()
}

fn permanent_return_lowers_to_unrestricted_permanent_and_owner_hand() {
    let ruleset = crate::default_ruleset().unwrap();
    for card_type in ["Instant", "Sorcery — Arcane"] {
        let compiled = crate::compile_json_line(&source(RETURN, card_type), &ruleset).unwrap();
        let ability = &compiled.abilities[0];
        assert_eq!(ability.spec.targets.len(), 1);
        assert_eq!(
            ability.spec.targets[0].predicate,
            TargetSpecPredicate::Permanent
        );
        if crate::catalog_builder::display::is_node_lowered(ability) {
            // Node lowering proposes the move directly.
            assert!(matches!(
                ability.program.operations.as_slice(),
                [
                    Operation::ValidateTarget { .. },
                    Operation::Query { kind: QueryKind::Owner, inputs, out: owner },
                    Operation::ResolveRegion { kind: RegionKind::Hand, owner: Some(hand_owner), .. },
                    Operation::ProposeEvent { kind: vizier_rules::ProposalKind::ZoneMove, .. },
                    Operation::Return,
                ] if inputs.len() == 1 && owner == hand_owner
            ));
            continue;
        }
        assert_eq!(
            ability.spec.effects,
            vec![EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
                ZoneMoveDestination::OwnerHand.into()
            ))]
        );
        assert!(matches!(
            ability.program.operations.as_slice(),
            [
                Operation::ValidateTarget { .. },
                Operation::Query { kind: QueryKind::Owner, inputs, out: owner },
                Operation::ResolveRegion { kind: RegionKind::Hand, owner: Some(hand_owner), .. },
                Operation::ConstInt { value: 0, .. },
                Operation::ConstBool { value: false, .. },
                Operation::ConstBool { value: false, .. },
                Operation::ApplyAction { kind: ActionKind::RelocateObject, .. },
                Operation::Return,
            ] if inputs.len() == 1 && owner == hand_owner
        ));
    }
}

fn permanent_return_composes_and_renders_from_typed_catalog() {
    let ruleset = crate::default_ruleset().unwrap();
    for (text, card_type) in [
        (RETURN.to_owned(), "Instant"),
        (RETURN.to_owned(), "Sorcery — Arcane"),
        (format!("{{U}}: {RETURN}"), "Artifact"),
        (format!("{RETURN} Surveil 1."), "Sorcery"),
        (format!("Cascade\n{RETURN}"), "Sorcery"),
    ] {
        let compiled = crate::compile_json_line(&source(&text, card_type), &ruleset).unwrap();
        let catalog = crate::compile_catalog(
            &ruleset,
            vec![compiled],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap()
        .catalog;
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {report:?}");
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

fn permanent_return_preserves_the_unenchanted_target_filter() {
    let compiled = crate::compile_json_line(
        &source(
            "Return target permanent that isn't enchanted to its owner's hand.",
            "Instant",
        ),
        &crate::default_ruleset().unwrap(),
    )
    .expect("unenchanted permanent return");
    assert_eq!(
        compiled.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::PermanentNotEnchanted
    );
}

pub(crate) fn assert_permanent_return_contract() {
    permanent_return_lowers_to_unrestricted_permanent_and_owner_hand();
    permanent_return_composes_and_renders_from_typed_catalog();
    permanent_return_preserves_the_unenchanted_target_filter();
}

#[test]
fn graveyard_permanent_card_return_renders_exact_type_filter() {
    let ruleset = crate::default_ruleset().unwrap();
    for type_phrase in ["permanent", "artifact", "creature", "enchantment", "land"] {
        let text = format!("Return target {type_phrase} card from your graveyard to your hand.");
        let source = source(&text, "Sorcery");
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        #[cfg(feature = "oracle-grammar")]
        if type_phrase == "permanent" {
            let oracle = crate::OracleGrammarCompiler::load()
                .expect("pinned grammar")
                .compile_json_line(&source, &ruleset)
                .expect("typed permanent card return");
            assert_eq!(
                oracle.abilities[0].spec.targets,
                compiled.abilities[0].spec.targets,
            );
        }
        let catalog = crate::compile_catalog(
            &ruleset,
            vec![compiled],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap()
        .catalog;
        if type_phrase == "permanent" {
            let [target] = catalog.abilities[0].targets.as_slice() else {
                panic!("one graveyard target");
            };
            let vizier_content_magic::TargetPredicate::SourceControllerZoneCards {
                card_types, ..
            } = &target.predicate
            else {
                panic!("controller's graveyard card filter");
            };
            assert_eq!(
                card_types.len(),
                vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES.len()
            );
            for kind in vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES {
                let id = catalog.registries.card_types.id_for(kind).expect(kind);
                assert!(card_types.contains(&id), "missing {kind}");
            }
        }
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {report:?}");
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}
