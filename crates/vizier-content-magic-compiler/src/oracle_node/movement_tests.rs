use super::super::bindings::{Bindings, Extent, Resolution};
use super::*;

#[test]
fn discard_then_ante_top_compiles_with_ordered_program() {
    use crate::oracle_node::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-000000000136","name":"Any Contract","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"Discard your hand, ante the top card of your library, then draw seven cards."}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let ops = &card.abilities[0].program.operations;
    assert!(matches!(ops.as_slice(), [
        Operation::ApplyAction { kind: ActionKind::DiscardHand, .. },
        Operation::ResolveRegion { kind: RegionKind::Ante, owner: None, .. },
        Operation::ResolveRegion { kind: RegionKind::Library, owner: Some(_), .. },
        Operation::ConstInt { value: 1, .. },
        Operation::Select { selector: vizier_rules::SelectorKind::TopObjectsInRegion, maximum: 1, .. },
        Operation::ForEach { maximum: 1, operations, .. },
        Operation::ConstInt { value: 7, .. },
        Operation::ProposeEvent { kind: ProposalKind::Draw, .. },
        Operation::Return,
    ] if matches!(operations.as_slice(), [Operation::AsTarget { .. }, Operation::ProposeEvent { kind: ProposalKind::ZoneMove, .. }])));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let decoded = catalog
        .program(catalog.abilities[0].programs.resolution.unwrap())
        .unwrap();
    assert!(decoded.operations.iter().any(|operation| matches!(
        operation,
        Operation::ResolveRegion {
            kind: RegionKind::Ante,
            ..
        }
    )));
}

#[test]
fn ante_top_requires_one_card_and_matching_discard() {
    let set: ir::ObjectSet = serde_json::from_value(serde_json::json!({"kind":"Take","args":{
        "objects":{"kind":"Zone","args":{"scope":{"Players":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"zone":"Library"}},"kind":"Card","filter":{"kind":"Any"}}},
        "count":{"kind":"Constant","args":2},"from":"Top"
    }})).unwrap();
    let destination: ir::MovementDestination =
        serde_json::from_value(serde_json::json!({"Ante":{"counters":[],"states":[]}})).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Spell,
        ..Scope::default()
    };
    let player = scope.controller();
    scope.discarded_hand = Some(player);
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::DiscardHand,
        inputs: vec![player],
        continuation_slot: None,
        item_bound: 1,
    });
    assert!(
        ante_top_after_discard(&mut Lowering::default(), &mut scope, &set, &destination)
            .unwrap()
            .is_err()
    );
}

#[test]
fn ante_deck_restriction_and_ordered_spell_compile_together() {
    use crate::oracle_node::CompilePath;
    let source = super::super::tests::probe_source(
        "Sorcery",
        "Remove this card from your deck before playing if you're not playing for ante.\nDiscard your hand, ante the top card of your library, then draw seven cards.",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    assert!(
        card.abilities.iter().any(
            |ability| ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::ResolveRegion {
                    kind: RegionKind::Ante,
                    ..
                }
            ))
        )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn library(position: &serde_json::Value) -> ir::MovementDestination {
    serde_json::from_value(serde_json::json!({"Library": {
        "position": position, "order": "DestinationDefault",
        "arrival": {"counters": [], "states": []}
    }}))
    .unwrap()
}

#[test]
fn owned_graveyard_transfer_and_shuffle_compile_through_nodes() {
    use crate::oracle_node::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-000000000850","name":"Generic Memory Cane","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}, Exile this artifact: Shuffle your graveyard into your library."}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        crate::OracleGrammarCompiler::shared()
            .unwrap()
            .audit_nodes(&source)
    );
    let card = card.unwrap();
    let ability = &card.abilities[0];
    let activation = ability.spec.activation.as_ref().unwrap();
    assert!(activation.taps_source);
    assert_eq!(
        activation.source_disposition,
        crate::ActivationSourceDisposition::Exile
    );
    assert!(
        ability
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::Simultaneous { .. }))
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn graveyard_transfer_requires_its_owners_immediate_final_shuffle() {
    let body: ir::Program = serde_json::from_value(serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"Move","args":{
            "objects":{"kind":"Union","args":[{"kind":"Zone","args":{"scope":{"Players":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"zone":"Graveyard"}},"kind":"Card","filter":{"kind":"Any"}}}]},
            "destination":{"Library":{"arrival":{"counters":[],"states":[]},"order":"DestinationDefault","position":"Top"}},"qualifiers":[]}}}},
        {"kind":"Effect","args":{"result":1,"operation":{"kind":"Shuffle","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"excluding":null}}}}
    ]})).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Activated,
        ..Scope::default()
    };
    super::super::body::lower_program(&mut Lowering::default(), &mut scope, &body).unwrap();
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    let original = serde_json::to_value(&body).unwrap();
    let mut excluding = original.clone();
    excluding["instructions"][1]["args"]["operation"]["args"]["excluding"] =
        serde_json::json!({"kind":"One","args":{"kind":"Source"}});
    let mut other_owner = original.clone();
    other_owner["instructions"][1]["args"]["operation"]["args"]["players"]["args"] =
        serde_json::json!({"kind":"Active"});
    let mut missing = original;
    missing["instructions"].as_array_mut().unwrap().pop();
    for bad in [excluding, other_owner, missing] {
        let bad: ir::Program = serde_json::from_value(bad).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Activated,
            ..Scope::default()
        };
        assert!(
            super::super::body::lower_program(&mut Lowering::default(), &mut scope, &bad).is_err()
        );
    }
}

fn attached() -> ir::ObjectSet {
    serde_json::from_value(serde_json::json!({"kind":"One", "args":{
        "kind":"AttachedToCurrentOrLastKnown", "args":{"kind":"Source"}
    }}))
    .unwrap()
}

#[test]
fn optional_target_hand_move_binds_one_unbatched_target() {
    let destination: ir::MovementDestination = serde_json::from_value(serde_json::json!({
        "OwnersHand":{"counters":[],"states":[]}
    }))
    .unwrap();
    let mut scope = Scope {
        optional_payment_context: true,
        subject_role: super::super::event_subject::Role::AttachedCombatDealer,
        ..Scope::default()
    };
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, false);
    lower_move(
        &mut Lowering::default(),
        &mut scope,
        target,
        &destination,
        false,
    )
    .unwrap();
    assert!(scope.optional_target_hand_move);

    let mut scope = Scope {
        optional_payment_context: true,
        subject_role: super::super::event_subject::Role::AttachedCombatDealer,
        ..Scope::default()
    };
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, false);
    let _ = lower_move(
        &mut Lowering::default(),
        &mut scope,
        target,
        &destination,
        true,
    );
    assert!(!scope.optional_target_hand_move);
}

#[test]
fn countered_entry_requires_one_object_and_clamps_the_amount() {
    let destination = |count: i64| -> ir::MovementDestination {
        serde_json::from_value(serde_json::json!({"Battlefield":{
            "controller":{"Player":{"kind":"AbilityController"}},
            "arrival":{"controller":null,"tapped":false,"states":[],
                "counters":[[{"PowerToughness":[1,1]},{"kind":"Constant","args":count}]]}
        }}))
        .unwrap()
    };
    for (count, batch, accepted) in [(1, false, true), (-1, false, true), (1, true, false)] {
        let mut scope = Scope::default();
        let target = scope.emitter.parameter(ValueType::Target);
        let owner = scope.emitter.parameter(ValueType::Player);
        scope.graveyard_successor = EventBinding::Read { target, owner };
        let lowered = lower_move(
            &mut Lowering::default(),
            &mut scope,
            target,
            &destination(count),
            batch,
        );
        assert_eq!(lowered.is_ok(), accepted, "{count} {batch}");
    }
}

#[test]
fn attached_library_position_is_one_atomic_owner_move() {
    let position = library(&serde_json::json!({"FromTop": {"kind":"Constant", "args":3}}));
    let mut scope = Scope {
        resolution: Resolution::Activated,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let subject = super::super::objects::source_attachment(&attached()).unwrap();
    attached_position(&mut Lowering::default(), &mut scope, subject, &position)
        .unwrap()
        .unwrap();
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert!(matches!(
        program.operations.as_slice(),
        [
            Operation::ConstInt { value: 3, .. },
            Operation::ApplyAction {
                kind: ActionKind::PositionAttachedObjectInLibrary,
                ..
            },
            Operation::Return
        ]
    ));
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    for extent in [Extent::Step, Extent::Branch] {
        let mut scope = Scope {
            resolution: Resolution::Activated,
            extent,
            ..Scope::default()
        };
        let subject = super::super::objects::source_attachment(&attached()).unwrap();
        assert!(
            attached_position(&mut Lowering::default(), &mut scope, subject, &position)
                .unwrap()
                .is_err()
        );
    }
    for bad in [
        library(&serde_json::json!({"FromTop": {"kind":"Constant", "args":0}})),
        library(&serde_json::json!({"FromTop": {"kind":"AnnouncedX"}})),
    ] {
        let mut scope = Scope {
            resolution: Resolution::Activated,
            ..Scope::default()
        };
        let subject = super::super::objects::source_attachment(&attached()).unwrap();
        assert!(
            attached_position(&mut Lowering::default(), &mut scope, subject, &bad)
                .unwrap()
                .is_err()
        );
    }
}

#[test]
fn library_top_and_bottom_resolve_the_moved_objects_owner() {
    for (position, bottom) in [("Top", false), ("Bottom", true)] {
        let mut scope = Scope::default();
        let object = scope.emitter.parameter(ValueType::Target);
        lower_move(
            &mut Lowering::default(),
            &mut scope,
            object,
            &library(&serde_json::json!(position)),
            false,
        )
        .unwrap();
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        let owner = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::Query {
                    out,
                    kind: QueryKind::Owner,
                    inputs,
                } = op
                    && inputs.as_slice() == [object]
                {
                    Some(*out)
                } else {
                    None
                }
            })
            .unwrap();
        assert!(
            program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ResolveRegion {
            kind: RegionKind::Library, owner: Some(player), ..
        } if *player == owner))
        );
        assert_eq!(
            program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::PlaceTargetAtLibraryBottom,
                    ..
                }
            )),
            bottom
        );
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    }
}

#[test]
fn shuffle_and_unordered_library_batches_are_refused() {
    for (destination, batch) in [
        (library(&serde_json::json!("Shuffled")), false),
        (library(&serde_json::json!("Top")), true),
    ] {
        let mut scope = Scope::default();
        let object = scope.emitter.parameter(ValueType::Target);
        assert!(
            lower_move(
                &mut Lowering::default(),
                &mut scope,
                object,
                &destination,
                batch
            )
            .is_err()
        );
    }
}

#[test]
fn attached_shuffle_emits_owner_move_then_shuffle() {
    let destination = library(&serde_json::json!("Shuffled"));
    let mut scope = Scope {
        resolution: Resolution::Activated,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let subject = super::super::objects::source_attachment(&attached()).unwrap();
    attached_position(&mut Lowering::default(), &mut scope, subject, &destination)
        .unwrap()
        .unwrap();
    assert!(scope.uses_attached_object);
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert_eq!(
        program,
        crate::compiler_ordered_zones::attached_library::lower_program()
    );
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
}

#[test]
fn attached_shuffle_normal_path_uses_attached_object() {
    use super::super::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"677b9c19-4886-4e06-88f8-9afa94e58aa8","name":"Dramatic Accusation","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature doesn't untap during its controller's untap step.\n{U}{U}: Shuffle enchanted creature into its owner's library."}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert!(matches!(path, CompilePath::Node), "{path:?}: {result:?}");
    let card = result.unwrap();
    let activation = card
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
        .unwrap();
    assert!(activation.uses_attached_object);
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn waterbend_attached_shuffle_uses_owner_program() {
    use super::super::CompilePath;
    let mut source = super::super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant creature\nEnchanted creature doesn't untap during its controller's untap step.\nWaterbend {5}: Enchanted creature's owner shuffles it into their library. (While paying a waterbend cost, you can tap your artifacts and creatures to help. Each one pays for {1}.)",
    );
    source.keywords = vec!["Enchant".into(), "Waterbend".into()];
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|a| a.spec.kind == crate::AbilityKind::Activated)
        .unwrap();
    assert_eq!(
        ability.program,
        crate::compiler_ordered_zones::attached_library::lower_program()
    );
    assert!(ability.uses_attached_object);
    assert_eq!(
        ability.spec.activation.as_ref().unwrap().dynamic_mana_cost,
        Some(crate::ActivationManaCost::Waterbend)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn shattered_ego_normal_path_keeps_activation_and_attachment_metadata() {
    use super::super::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"829436df-a48b-4535-84ec-64682a16949b","name":"Shattered Ego","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets -3/-0.\n{3}{U}{U}: Put enchanted creature into its owner's library third from the top."}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
        .unwrap();
    assert!(ability.uses_attached_object);
    assert!(ability.spec.activation.is_some());
    assert!(ability.spec.effects.is_empty());
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::PositionAttachedObjectInLibrary,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn source_sacrifice_cost_does_not_admit_the_implicit_position_action() {
    let audits = super::super::tests::audit(
        "Enchantment — Aura",
        "Enchant creature\nSacrifice this Aura: Put enchanted creature into its owner's library third from the top.",
    );
    let ability = audits.last().unwrap();
    assert!(
        ability.refusals.iter().any(|refusal| refusal.capability
            == NodeCapability::Engine("attached library position after object costs")),
        "{ability:?}"
    );
}

#[test]
fn attached_shuffle_rejects_modified_arrivals_before_staging() {
    let destination = ir::MovementDestination::Library {
        position: ir::LibraryPosition::Shuffled,
        order: ir::MovementOrder::DestinationDefault,
        arrival: ir::CardArrival {
            counters: vec![],
            states: vec![ir::CardArrivalState::Changes(vec![])],
        },
    };
    let mut scope = Scope {
        resolution: Resolution::Activated,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let subject = super::super::objects::source_attachment(&attached()).unwrap();
    assert!(
        attached_position(&mut Lowering::default(), &mut scope, subject, &destination)
            .unwrap()
            .is_err()
    );
}
#[test]
fn host_and_auras_return_uses_the_batched_action() {
    use super::super::{CompilePath, tests::probe_source};
    use vizier_rules::{ActionKind, Operation, QueryKind};
    let text = "Enchant creature\nAt the beginning of your upkeep, return enchanted creature and all Auras attached to that creature to their owners' hands.";
    let source = probe_source("Enchantment — Aura", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[1];
    assert!(ability.uses_attached_object);
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::AttachedObject,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::AuraReturn,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn host_and_auras_set_rejects_additional_restrictions() {
    use oracle_ir_grammar::model::ir;
    let mut set = serde_json::json!({"kind":"Zone", "args":{
    "scope":{"Shared":"Battlefield"}, "kind":"Permanent", "filter":{"kind":"AnyOf", "args":[
        {"kind":"AllOf", "args":[{"kind":"Subtype", "args":"Aura"},
            {"kind":"AttachedTo", "args":{"kind":"SameObject", "args":{"kind":"AttachedToCurrentOrLastKnown", "args":{"kind":"Source"}}}}]},
        {"kind":"SameObject", "args":{"kind":"AttachedToCurrentOrLastKnown", "args":{"kind":"Source"}}}
    ]}}});
    let read = |value: &serde_json::Value| -> ir::ObjectSet {
        serde_json::from_value(value.clone()).unwrap()
    };
    assert!(super::super::objects::host_and_attached_auras(&read(&set)));
    set["args"]["filter"]["args"][0]["args"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"kind":"Color","args":"White"}));
    assert!(!super::super::objects::host_and_attached_auras(&read(&set)));
}

#[test]
fn owned_auras_return_compiles_to_batched_action() {
    use crate::oracle_node::CompilePath;
    let source = super::super::tests::probe_source(
        "Instant",
        "Return target creature and all white Auras you own attached to it to their owners' hands.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let program = catalog
        .program(catalog.abilities[0].programs.resolution.unwrap())
        .unwrap();
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ConstInt { value, .. } if *value == i64::from(crate::ManaColor::White.runtime_bit()))));
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::ReturnTargetAndOwnedAurasToOwnersHands, inputs, .. }
        if inputs.len() == 3)));
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ValidateTarget { .. }))
    );
}

#[test]
fn owned_aura_selection_rejects_wrong_owner_or_host() {
    let selection = serde_json::json!({"kind":"Zone","args":{
        "scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AnyOf","args":[
            {"kind":"AllOf","args":[
                {"kind":"Subtype","args":"Aura"},{"kind":"Color","args":"White"},
                {"kind":"AttachedTo","args":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
                {"kind":"OwnedBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}
            ]},
            {"kind":"SameObject","args":{"kind":"Target","args":{"slot":0,"index":0}}}
        ]}
    }});
    let parse = |value| serde_json::from_value::<ir::ObjectSet>(value).unwrap();
    assert!(super::super::objects::target_and_owned_auras(&parse(selection.clone())).is_some());
    let mut wrong_owner = selection.clone();
    wrong_owner["args"]["filter"]["args"][0]["args"][3]["args"]["args"]["kind"] =
        serde_json::json!("EventSubject");
    assert!(super::super::objects::target_and_owned_auras(&parse(wrong_owner)).is_none());
    let mut wrong_host = selection;
    wrong_host["args"]["filter"]["args"][0]["args"][2]["args"]["args"]["args"]["slot"] =
        serde_json::json!(1);
    assert!(super::super::objects::target_and_owned_auras(&parse(wrong_host)).is_none());
}
#[test]
fn attached_departure_controller_return_normal_path() {
    use super::super::CompilePath;
    use vizier_rules::{ActionKind, Operation, QueryKind};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"371e8e29-f569-4b23-bae4-cf89e5b09fd3",
        "name":"Traveling Plague", "layout":"normal", "mana_cost":"{3}{B}{B}",
        "type_line":"Enchantment — Aura", "keywords":["Enchant"],
        "oracle_text":"Enchant creature\nAt the beginning of each upkeep, put a plague counter on this Aura.\nEnchanted creature gets -1/-1 for each plague counter on this Aura.\nWhen enchanted creature leaves the battlefield, that creature's controller returns this Aura from its owner's graveyard to the battlefield."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::GraveyardAttachmentChoice,
                        ..
                    }
                )
            })
        })
        .expect("departure return");
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::ImmediateSuccessorInRegion,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::Controller,
            ..
        }
    )));
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
    assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, None);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let decoded = catalog
        .abilities
        .iter()
        .filter_map(|ability| ability.programs.resolution)
        .filter_map(|id| catalog.program(id))
        .find(|program| {
            program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::GraveyardAttachmentChoice,
                        ..
                    }
                )
            })
        })
        .expect("decoded departure return");
    assert_eq!(decoded.parameters.len(), 2);
    assert!(decoded.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::ImmediateSuccessorInRegion,
            ..
        }
    )));
}

#[test]
fn attached_departure_return_requires_event_controller_and_plain_arrival() {
    use super::super::bindings::Scope;
    let objects: ir::ObjectSet = serde_json::from_value(serde_json::json!({
        "kind":"One", "args":{"kind":"AuraAfterEnchantedLeft", "args":{
            "aura":{"kind":"Source"}, "host":{"kind":"EventSubject"}
        }}
    }))
    .unwrap();
    let destination: ir::MovementDestination = serde_json::from_value(serde_json::json!({
        "Battlefield":{"controller":{"Player":{"kind":"AbilityController"}},
        "arrival":{"controller":null,"counters":[],"states":[],"tapped":false}}
    }))
    .unwrap();
    let aura = super::super::objects::departed_host_aura(&objects).unwrap();
    let mut scope = Scope {
        attached_departure: true,
        final_step: true,
        ..Scope::default()
    };
    assert!(
        super::departed_host_aura_return(&mut Lowering::default(), &mut scope, aura, &destination)
            .is_err()
    );
    let destination: ir::MovementDestination = serde_json::from_value(serde_json::json!({
        "Battlefield":{"controller":{"Player":{"kind":"ControllerOf","args":{"kind":"EventSubject"}}},
        "arrival":{"controller":null,"counters":[],"states":[],"tapped":false}}
    }))
    .unwrap();
    let mut scope = Scope {
        attached_departure: true,
        final_step: true,
        ..Scope::default()
    };
    super::departed_host_aura_return(&mut Lowering::default(), &mut scope, aura, &destination)
        .unwrap();
    assert_eq!(
        scope
            .emitter
            .finish(vizier_rules::ProgramKind::TriggerResolution),
        vizier_content_magic::attached_controller_return::program()
    );
    let mut absent = Scope {
        final_step: true,
        ..Scope::default()
    };
    assert!(
        super::departed_host_aura_return(&mut Lowering::default(), &mut absent, aura, &destination)
            .is_err()
    );
}

#[test]
fn attachment_group_return_normal_path() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"7424560f-557f-4bc9-a3e7-eb890c73aaa3",
        "name":"Mantle of the Ancients", "layout":"normal", "mana_cost":"{3}{W}{W}",
        "type_line":"Enchantment — Aura", "keywords":["Enchant"],
        "oracle_text":"Enchant creature you control\nWhen this Aura enters, return any number of target Aura and/or Equipment cards from your graveyard to the battlefield attached to enchanted creature.\nEnchanted creature gets +1/+1 for each Aura and Equipment attached to it."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.program == vizier_content_magic::attachment_return_program::program()
        })
        .expect("attachment group return");
    assert_eq!(ability.spec.targets.len(), 1);
    assert_eq!(ability.spec.targets[0].minimum, 0);
    assert_eq!(
        ability.spec.targets[0].maximum,
        vizier_rules::MAXIMUM_BOUNDED_ITEMS
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let program = catalog
        .abilities
        .iter()
        .filter_map(|ability| ability.programs.resolution)
        .filter_map(|id| catalog.program(id))
        .find(|program| **program == vizier_content_magic::attachment_return_program::program())
        .expect("decoded attachment return");
    assert!(program.operations.iter().any(|op| matches!(op,
    Operation::ForEach { operations, .. } if matches!(operations.as_slice(), [
        Operation::ApplyAction { kind: ActionKind::ReanimateTargetOnSourceHost, .. }
    ]))));
}

#[test]
fn attachment_group_return_refuses_wrong_arrival_and_slot() {
    let destination: ir::MovementDestination = serde_json::from_value(serde_json::json!({
        "Battlefield":{"controller":{"Player":{"kind":"AbilityController"}},"arrival":{
            "controller":null,"counters":[],"states":[{"AttachedTo":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}}}],"tapped":false
        }}
    })).unwrap();
    let mut scope = Scope {
        attachment_return_group: Some(0),
        final_step: true,
        ..Scope::default()
    };
    let wrong: ir::ObjectSet =
        serde_json::from_value(serde_json::json!({"kind":"Targets","args":1})).unwrap();
    assert!(
        attachment_group_return(&mut Lowering::default(), &mut scope, &wrong, &destination)
            .unwrap()
            .is_err()
    );
    let objects: ir::ObjectSet =
        serde_json::from_value(serde_json::json!({"kind":"Targets","args":0})).unwrap();
    let mut wrong_destination = destination;
    if let ir::MovementDestination::Battlefield { arrival, .. } = &mut wrong_destination {
        arrival.tapped = true;
    }
    assert!(
        attachment_group_return(
            &mut Lowering::default(),
            &mut scope,
            &objects,
            &wrong_destination
        )
        .unwrap()
        .is_err()
    );
}

#[test]
fn source_ante_payment_compiles_owned_cleanup_and_draw() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"89f5b21c-18da-4071-bc42-9cdc433734bf", "name":"Jeweled Bird",
        "layout":"normal", "mana_cost":"{1}", "type_line":"Artifact", "colors":[],
        "oracle_text":"Remove this card from your deck before playing if you're not playing for ante.\n{T}: Ante this artifact. If you do, put all other cards you own from the ante into your graveyard, then draw a card."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    assert!(
        card.card
            .deck_restrictions
            .contains(&crate::CardDeckRestriction::RequiresAnte)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let program = catalog
        .abilities
        .iter()
        .filter_map(|ability| ability.programs.resolution)
        .filter_map(|id| catalog.program(id))
        .find(|program| {
            program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ProposeZoneMoveThen { .. }))
        })
        .expect("source ante program");
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ProposeZoneMoveThen { operations, .. }
        if operations.iter().any(|op| matches!(op, Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsInSetOwnedByPlayer, ..
        })) && operations.iter().any(|op| matches!(op, Operation::ProposeEvent {
            kind: ProposalKind::Draw, ..
        }))
    )));
}

#[test]
fn source_ante_cleanup_requires_exact_payment_and_owner() {
    use serde_json::json;
    let base = json!({"kind":"Zone","args":{"scope":{"Shared":"Ante"},"kind":"Card","filter":{"kind":"AllOf","args":[
        {"kind":"Not","args":{"kind":"InSet","args":{"kind":"CostObjects","args":{"payment":{"Resolution":7},"component":[0],"view":"Performed","phase":"After"}}}},
        {"kind":"OwnedBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}
    ]}}});
    let destination: ir::MovementDestination =
        serde_json::from_value(json!({"OwnersGraveyard":{"counters":[],"states":[]}})).unwrap();
    for (path, value) in [
        (
            "/args/filter/args/0/args/args/args/payment/Resolution",
            json!(8),
        ),
        ("/args/filter/args/0/args/args/args/component/0", json!(1)),
        ("/args/filter/args/1/args/args/kind", json!("Active")),
    ] {
        let mut changed = base.clone();
        *changed.pointer_mut(path).unwrap() = value;
        let objects: ir::ObjectSet = serde_json::from_value(changed).unwrap();
        let mut scope = Scope::default();
        let source = scope.emitter.register(ValueType::Target);
        let ante = scope.emitter.register(ValueType::Region);
        scope.source_ante_payment = Some((7, source, ante, false));
        assert!(
            owned_ante_after_source(&mut Lowering::default(), &mut scope, &objects, &destination)
                .unwrap()
                .is_err(),
            "{path}"
        );
    }
}

#[test]
fn single_attachment_targets_still_move_to_the_owners_hand() {
    use crate::oracle_node::CompilePath;
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (printed, minimum) in [
        (
            serde_json::json!({
                "oracle_id":"964e20e2-2947-4d8a-a0a2-b8b5fde27ff8", "name":"Ironclad Slayer",
                "layout":"normal", "mana_cost":"{2}{W}", "type_line":"Creature — Human Warrior",
                "oracle_text":"When this creature enters, you may return target Aura or Equipment card from your graveyard to your hand.",
                "power":"3", "toughness":"2"
            }),
            1,
        ),
        (
            serde_json::json!({
                "oracle_id":"2972b9c8-d9b3-4bb3-b9c5-9aa70fb1ac71", "name":"Super Mutant Scavenger",
                "layout":"normal", "mana_cost":"{4}{G}", "type_line":"Creature — Mutant Warrior",
                "oracle_text":"Trample\nWhen this creature enters or dies, return up to one target Aura or Equipment card from your graveyard to your hand.",
                "keywords":["Trample"], "power":"5", "toughness":"5"
            }),
            0,
        ),
    ] {
        let source = serde_json::from_value(printed).unwrap();
        let (path, result) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let mut count = 0;
        for ability in card.abilities.iter().filter(|a| !a.spec.targets.is_empty()) {
            let [target] = ability.spec.targets.as_slice() else {
                panic!("expected one target group")
            };
            assert_eq!((target.minimum, target.maximum), (minimum, 1));
            assert_eq!(
                target.predicate,
                crate::TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
                    zone: crate::AbilityZone::Graveyard,
                    subtypes: vec!["Aura".into(), "Equipment".into()]
                }
            );
            let ops = &ability.program.operations;
            let ops = ops
                .iter()
                .find_map(|op| {
                    if let Operation::Simultaneous {
                        maximum: 1,
                        operations,
                    } = op
                        && let [
                            Operation::ForEach {
                                maximum: 1,
                                operations,
                                ..
                            },
                        ] = operations.as_slice()
                    {
                        return Some(operations.as_slice());
                    }
                    None
                })
                .unwrap_or(ops);
            let (owner, hand) = ops
                .iter()
                .find_map(|op| {
                    if let Operation::ResolveRegion {
                        kind: RegionKind::Hand,
                        owner: Some(owner),
                        out,
                    } = op
                    {
                        Some((*owner, *out))
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| panic!("{ops:?}"));
            assert!(ops.iter().any(|op| matches!(op, Operation::Query {kind: QueryKind::Owner, out, ..} if *out == owner)));
            assert!(ops.iter().any(|op| matches!(op, Operation::ProposeEvent {kind: ProposalKind::ZoneMove, inputs} if inputs.get(1)==Some(&hand))));
            count += 1;
        }
        assert!(count > 0);
    }
}

#[test]
fn delayed_aura_return_compiles_with_independent_payload() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"2c11c72f-5b04-47d8-bdf8-8d9d197ebc1b",
        "name":"Gift of Immortality", "layout":"normal", "mana_cost":"{2}{W}",
        "type_line":"Enchantment — Aura", "keywords":["Enchant"],
        "oracle_text":"Enchant creature\nWhen enchanted creature dies, return that card to the battlefield under its owner's control. Return this card to the battlefield attached to that creature at the beginning of the next end step."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
    let primary = catalog
        .abilities
        .iter()
        .find(|ability| {
            ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id))
                == Some(&vizier_content_magic::delayed_aura_return::primary_program())
        })
        .unwrap();
    assert_eq!(
        primary.trigger.as_ref().unwrap().captures,
        [crate::TriggerCapture::ZoneChangeSuccessor]
    );
    assert!(vizier_content_magic::delayed_aura_return::valid_pair(
        &catalog, primary
    ));
    let primary_program = catalog
        .program(primary.programs.resolution.unwrap())
        .unwrap();
    assert!(primary_program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    assert!(primary_program.operations.iter().any(|op| matches!(op,
        Operation::If { else_operations, .. } if else_operations.is_empty())));

    let payload = catalog
        .linked_ability_pair(primary.id)
        .and_then(|id| catalog.ability(id))
        .unwrap();
    assert_eq!(
        catalog
            .program(payload.programs.resolution.unwrap())
            .unwrap(),
        &vizier_content_magic::delayed_aura_return::delayed_return_program()
    );
}

#[test]
fn delayed_aura_payload_requires_the_returned_host_and_controller() {
    let objects: ir::ObjectSet = serde_json::from_value(serde_json::json!({"kind":"One", "args":{"kind":"AuraAfterEnchantedLeft", "args":{"aura":{"kind":"Source"},"host":{"kind":"EventSubject"}}}})).unwrap();
    let destination = serde_json::json!({"Battlefield":{"arrival":{"controller":null,"counters":[],"states":[{"AttachedTo":{"kind":"Result","args":{"result":0,"index":0,"phase":"After"}}}],"tapped":false},"controller":{"Player":{"kind":"AbilityController"}}}});
    let check = |value: serde_json::Value, expected| {
        let destination: ir::MovementDestination = serde_json::from_value(value).unwrap();
        let mut scope = super::super::bindings::Scope {
            aura_payload_host: Some(0),
            final_step: true,
            ..Default::default()
        };
        assert_eq!(
            super::bind_delayed_aura_move(&mut scope, &objects, &destination, &[]),
            expected
        );
    };
    check(destination.clone(), true);
    let mut wrong = destination.clone();
    wrong["Battlefield"]["arrival"]["states"][0]["AttachedTo"]["args"]["result"] = 1.into();
    check(wrong, false);
    let mut wrong = destination;
    wrong["Battlefield"]["controller"] = serde_json::json!("Owner");
    check(wrong, false);
}
