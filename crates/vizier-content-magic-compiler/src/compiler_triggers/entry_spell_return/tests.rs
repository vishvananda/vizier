use crate::{AbilityZone, EffectPrimitive, EffectSpec, TargetSpecPredicate, ZoneMoveDestination};
use vizier_rules::{ActionKind, Operation, ProgramKind, QueryKind, RegionKind};

fn source(oracle: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000008937",
        "name": "Generic Spell Recoverer", "layout": "normal",
        "mana_cost": "{2}{U}", "type_line": "Creature — Wizard",
        "power": "1", "toughness": "4", "oracle_text": oracle
    })
    .to_string()
}

fn entry_recovery_compiles_types_scope_and_announced_target_movement() {
    let ruleset = crate::default_ruleset().unwrap();
    for (noun, types) in [
        ("instant", vec!["Instant"]),
        ("sorcery", vec!["Sorcery"]),
        ("instant or sorcery", vec!["Instant", "Sorcery"]),
        ("sorcery or instant", vec!["Instant", "Sorcery"]),
    ] {
        for entry in ["enters", "enters the battlefield"] {
            let oracle = format!(
                "When this creature {entry}, return target {noun} card from your graveyard to your hand."
            );
            let compiled = crate::compile_oracle_fixture(&source(&oracle), &ruleset).unwrap();
            let ability = &compiled.abilities[0];
            assert_eq!(
                ability.spec.targets,
                vec![crate::ability_spec::one(
                    TargetSpecPredicate::SourceControllerZoneCardTypes {
                        zone: AbilityZone::Graveyard,
                        card_types: types.iter().map(|name| (*name).to_owned()).collect(),
                    }
                )]
            );
            assert_eq!(
                ability.spec.effects,
                vec![EffectSpec::Primitive(EffectPrimitive::MoveTarget(
                    ZoneMoveDestination::OwnerHand.into()
                ))]
            );
            assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
            assert!(
                ability.program.captures.is_empty(),
                "announced target, not the entering creature"
            );
            assert!(matches!(ability.program.operations.as_slice(), [
                Operation::ValidateTarget { target, target_spec: 1 },
                Operation::Query { kind: QueryKind::Owner, inputs, out: owner },
                Operation::ResolveRegion { kind: RegionKind::Hand, owner: Some(hand_owner), .. },
                Operation::ConstInt { value: 0, .. },
                Operation::ConstBool { value: false, .. },
                Operation::ConstBool { value: false, .. },
                Operation::ApplyAction { kind: ActionKind::RelocateObject, .. },
                Operation::Return,
            ] if inputs == &[*target] && owner == hand_owner));
        }
    }
}

fn entry_recovery_roundtrips_and_renders_from_typed_catalog() {
    let ruleset = crate::default_ruleset().unwrap();
    for noun in ["instant", "sorcery", "instant or sorcery"] {
        let oracle = format!(
            "When this creature enters, return target {noun} card from your graveyard to your hand."
        );
        let json = source(&oracle);
        let compiled = crate::compile_oracle_fixture(&json, &ruleset).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&json, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let ability = &loaded.catalog.abilities[0];
        let crate::TargetPredicate::SourceControllerZoneCards { zone, card_types } =
            &ability.targets[0].predicate
        else {
            panic!("zone-card target");
        };
        assert_eq!(*zone, AbilityZone::Graveyard);
        assert_eq!(card_types.len(), if noun.contains(" or ") { 2 } else { 1 });
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{report:?}");
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), oracle);
    }
}

fn entry_recovery_renderer_refuses_changed_program_operands() {
    let ruleset = crate::default_ruleset().unwrap();
    let json = source(
        "When this creature enters, return target instant or sorcery card from your graveyard to your hand.",
    );
    let compiled = crate::compile_oracle_fixture(&json, &ruleset).unwrap();
    let original = crate::compile_catalog(
        &ruleset,
        vec![compiled],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap()
    .catalog;
    for mutation in 0..3 {
        let mut catalog = original.clone();
        let id = catalog.abilities[0].programs.resolution.unwrap();
        let operations = &mut catalog.programs[id.index() as usize].operations;
        match mutation {
            0 => {
                let Operation::Query { inputs, .. } = &mut operations[1] else {
                    panic!("owner");
                };
                inputs.clear();
            }
            1 => {
                let Operation::ResolveRegion { kind, .. } = &mut operations[2] else {
                    panic!("hand");
                };
                *kind = RegionKind::Exile;
            }
            2 => {
                catalog.abilities[0].targets[0].minimum = 0;
            }
            _ => unreachable!(),
        }
        assert!(
            !crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .is_complete(),
            "mutation {mutation}"
        );
    }
}

pub(crate) fn assert_entry_spell_return_contract() {
    entry_recovery_compiles_types_scope_and_announced_target_movement();
    entry_recovery_roundtrips_and_renders_from_typed_catalog();
    entry_recovery_renderer_refuses_changed_program_operands();
}
