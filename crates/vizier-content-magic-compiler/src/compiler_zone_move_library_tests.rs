use crate::{EffectPrimitive, EffectSpec, PermanentType, TargetSpecPredicate, ZoneMoveDestination};
use vizier_rules::{ActionKind, Operation, QueryKind, RegionKind};

const TEXT: &str = "Put target creature on top of its owner's library.";

fn source(text: &str, card_type: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000b803",
        "name": "Generic Library Relocation",
        "layout": "normal",
        "mana_cost": "{U}",
        "type_line": card_type,
        "oracle_text": text,
    })
    .to_string()
}

fn topdeck_uses_shared_target_movement_and_owner_query() {
    let ruleset = crate::default_ruleset().unwrap();
    for card_type in ["Instant", "Sorcery"] {
        let card = crate::compile_json_line(&source(TEXT, card_type), &ruleset).unwrap();
        let ability = &card.abilities[0];
        assert_eq!(ability.spec.targets.len(), 1);
        assert_eq!(
            ability.spec.targets[0].predicate,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        );
        if crate::catalog_builder::display::is_node_lowered(ability) {
            // Node lowering proposes the move directly.
            assert!(matches!(ability.program.operations.as_slice(), [
                Operation::ValidateTarget { target, target_spec: 1 },
                Operation::Query { out: owner, kind: QueryKind::Owner, inputs },
                Operation::ResolveRegion { kind: RegionKind::Library, owner: Some(library_owner), .. },
                Operation::ProposeEvent { kind: vizier_rules::ProposalKind::ZoneMove, .. },
                Operation::Return,
            ] if inputs == &[*target] && owner == library_owner));
            continue;
        }
        assert_eq!(
            ability.spec.effects,
            vec![EffectSpec::Primitive(EffectPrimitive::MoveTarget(
                ZoneMoveDestination::OwnerRegion {
                    region: RegionKind::Library,
                    placement: crate::ZoneMovePlacement::Top,
                }
                .into()
            ))]
        );
        assert!(matches!(ability.program.operations.as_slice(), [
            Operation::ValidateTarget { target, target_spec: 1 },
            Operation::Query { out: owner, kind: QueryKind::Owner, inputs },
            Operation::ResolveRegion { kind: RegionKind::Library, owner: Some(library_owner), .. },
            Operation::ConstInt { value: 0, .. },
            Operation::ConstBool { value: false, .. },
            Operation::ConstBool { value: false, .. },
            Operation::ApplyAction { kind: ActionKind::RelocateObject, .. },
            Operation::Return,
        ] if inputs == &[*target] && owner == library_owner));
    }
}

fn topdeck_roundtrips_spells_and_activated_abilities() {
    let ruleset = crate::default_ruleset().unwrap();
    for (text, card_type) in [
        (TEXT.to_owned(), "Instant"),
        (TEXT.to_owned(), "Sorcery"),
        (format!("{{U}}: {TEXT}"), "Artifact"),
    ] {
        let input = source(&text, card_type);
        let card = crate::compile_json_line(&input, &ruleset).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&input, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        let rendered = report.plain_text(&loaded.catalog).unwrap();
        assert_eq!(rendered, text);
    }
}

fn topdeck_renderer_refuses_changed_operands() {
    let ruleset = crate::default_ruleset().unwrap();
    // A node-lowered ability prints its template; a structured ability
    // still renders by decoding its program.
    let ast = crate::ability_spec::spell_effects(
        vec![crate::ability_spec::one(
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        )],
        vec![EffectSpec::Primitive(EffectPrimitive::MoveTarget(
            ZoneMoveDestination::OwnerRegion {
                region: RegionKind::Library,
                placement: crate::ZoneMovePlacement::Top,
            }
            .into(),
        ))],
        None,
    );
    let card = crate::compile_structured_card(
        serde_json::from_str(&source("", "Instant")).unwrap(),
        &[crate::StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast,
        }],
        &ruleset,
    )
    .unwrap();
    let catalog = crate::compile_catalog(
        &ruleset,
        vec![card],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap()
    .catalog;
    for mutation in 0..4 {
        let mut changed = catalog.clone();
        for program in &mut changed.programs {
            for operation in &mut program.operations {
                match operation {
                    Operation::Query { kind, .. } if mutation == 0 && *kind == QueryKind::Owner => {
                        *kind = QueryKind::Controller;
                    }
                    Operation::ResolveRegion { kind, .. } if mutation == 1 => {
                        *kind = RegionKind::Hand;
                    }
                    Operation::ResolveRegion { owner, .. } if mutation == 2 => {
                        *owner = None;
                    }
                    Operation::ConstBool { value, .. } if mutation == 3 => *value = true,
                    _ => {}
                }
            }
        }
        // A changed operand is refused or rendered as what it now does,
        // never as the original instruction.
        let report = crate::RulesTextRenderer::new(&changed, crate::ReminderPolicy::None)
            .render_card(changed.cards[0].id);
        assert!(
            !report.is_complete() || report.plain_text(&changed).unwrap() != TEXT,
            "mutation {mutation} rendered: {report:?}"
        );
    }
}

pub(crate) fn assert_owner_library_top_contract() {
    topdeck_uses_shared_target_movement_and_owner_query();
    topdeck_roundtrips_spells_and_activated_abilities();
    topdeck_renderer_refuses_changed_operands();
}
