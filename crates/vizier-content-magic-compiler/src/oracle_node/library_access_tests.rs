use super::*;
use vizier_content_magic::{
    StaticLibraryTopPermission as Permission, decode_static_library_top_permission,
};

/// The duration of the program's one grant over a set register.
fn granted(program: &vizier_rules::Program) -> Option<vizier_rules::DurationKind> {
    let mut durations = program.operations.iter().filter_map(|operation| {
        if let vizier_rules::Operation::ConstDuration { value, .. } = operation {
            Some(value.clone())
        } else {
            None
        }
    });
    let grants = program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::EmitPlayPermission {
                permission: vizier_rules::PlayPermission {
                    cards: vizier_rules::PlayPermissionCards::Granted,
                    ..
                },
                ..
            }
        )
    });
    grants.then(|| durations.next()).flatten()
}

#[test]
fn top_exile_play_normal_path_and_metadata() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({"oracle_id": "a7d8c99c-cd44-4bad-82e6-7c7cff9bd89f", "name": "Wrenn's Resolve", "layout": "normal", "mana_cost": "{1}{R}", "type_line": "Sorcery", "oracle_text": "Exile the top two cards of your library. Until the end of your next turn, you may play those cards.", "keywords": []})).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert_eq!(
        card.abilities[0].source,
        "Exile the top two cards of your library. Until the end of your next turn, you may play those cards."
    );
    assert!(card.abilities[0].spec.effects.is_empty());
    assert_eq!(
        granted(&card.abilities[0].program),
        Some(vizier_rules::DurationKind::UntilNextStep {
            player: vizier_rules::DurationPlayer::EffectController,
            step: vizier_rules::DurationStep::Cleanup
        })
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn top_exile_play_refuses_changed_operands() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/wrenn-resolve-v240-face.json")).unwrap();
    let body = fixture["readings"][0]["card"]["abilities"][0]["args"]["body"].clone();
    let mut cases = Vec::new();
    for (pointer, value) in [
        (
            "/instructions/0/args/operation/args/destination/Exile/visibility",
            serde_json::json!("FaceDown"),
        ),
        (
            "/instructions/1/args/operation/args/changes/0/args/PlayPermission/cards/args/result",
            serde_json::json!(1),
        ),
        (
            "/instructions/1/args/operation/args/changes/0/args/PlayPermission/cards/args/phase",
            serde_json::json!("Before"),
        ),
        (
            "/instructions/1/args/operation/args/changes/0/args/PlayPermission/origins/0",
            serde_json::json!("Graveyard"),
        ),
        (
            "/instructions/1/args/operation/args/duration/UntilEndOfNextTurn/kind",
            serde_json::json!("Active"),
        ),
    ] {
        let mut altered = body.clone();
        *altered.pointer_mut(pointer).unwrap() = value;
        cases.push(altered);
    }
    let mut singleton_of_many = body.clone();
    singleton_of_many["instructions"][1]["args"]["operation"]["args"]["changes"][0]["args"]["PlayPermission"]
        ["cards"] = serde_json::json!({"kind":"One", "args":{"kind":"Result", "args":{"result":0, "phase":"After", "index":0}}});
    cases.push(singleton_of_many);
    for value in cases {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = super::super::bindings::Scope {
            resolution: super::super::bindings::Resolution::Spell,
            ..Default::default()
        };
        assert!(
            super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program)
                .is_err()
        );
    }
}

#[test]
fn top_exile_play_accepts_singleton_arrival_and_end_of_turn() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/wrenn-resolve-v240-face.json")).unwrap();
    let mut body = fixture["readings"][0]["card"]["abilities"][0]["args"]["body"].clone();
    body["instructions"][0]["args"]["operation"]["args"]["objects"]["args"]["count"]["args"] =
        serde_json::json!(1);
    body["instructions"][1]["args"]["operation"]["args"]["changes"][0]["args"]["PlayPermission"]
        ["cards"] = serde_json::json!({"kind":"One", "args":{"kind":"Result", "args":{"result":0, "phase":"After", "index":0}}});
    body["instructions"][1]["args"]["operation"]["args"]["duration"] =
        serde_json::json!("EndOfTurn");
    let program: ir::Program = serde_json::from_value(body).unwrap();
    let mut scope = super::super::bindings::Scope {
        resolution: super::super::bindings::Resolution::Activated,
        ..Default::default()
    };
    super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program).unwrap();
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert_eq!(
        granted(&program),
        Some(vizier_rules::DurationKind::UntilEndOfTurn)
    );
}

#[test]
fn top_exile_play_reads_the_controller_beside_an_event_player() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for event in [
        "When this creature enters",
        "Whenever this creature deals combat damage to a player",
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000000325",
            "name":"Library Keeper", "layout":"normal","type_line":"Creature — Human",
            "oracle_text":format!("{event}, exile the top card of your library. You may play that card this turn."),
            "mana_cost":"{1}{R}", "power":"2", "toughness":"1", "keywords":[]
        })).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        let card = result.unwrap_or_else(|error| panic!("{event}: {path:?} {error:?}"));
        assert_eq!(
            granted(&card.abilities[0].program),
            Some(vizier_rules::DurationKind::UntilEndOfTurn)
        );
    }
}

#[test]
fn temporary_flash_player_rule_compiles_in_order() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"ce19962d-94f9-4b2b-b668-963c0acce308","name":"Borne Upon a Wind","layout":"normal","mana_cost":"{1}{U}","type_line":"Instant","oracle_text":"You may cast spells this turn as though they had flash.\nDraw a card.","colors":["U"],"color_identity":["U"],"keywords":[]}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ops = &card.abilities[0].program.operations;
    let rule = ops
        .iter()
        .position(|op| {
            matches!(
                op,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateRuleEffect,
                    ..
                }
            )
        })
        .unwrap();
    let draw = ops
        .iter()
        .position(|op| {
            matches!(
                op,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Draw,
                    ..
                }
            )
        })
        .unwrap();
    assert!(rule < draw);
    assert!(ops.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ConstCapturedRule {
            value: vizier_rules::CapturedRuleKind::CastSpellsAsThoughFlash,
            ..
        }
    )));
    assert!(card.abilities[0].spec.effects.is_empty());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn temporary_flash_refuses_other_subjects_and_durations() {
    let changes = [ir::Change::PlayerRule(ir::PlayerRule::SpellTiming {
        spells: ir::ObjectFilter::Any,
        timing: ir::SpellTiming::Flash,
    })];
    let source = ir::ObjectRef::Source;
    let controller =
        ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    let everyone = ir::EffectSubjects::Players(ir::PlayerSet::All);
    let evaluation = ir::EffectEvaluation::LiveObjects;
    let end = ir::Duration::EndOfTurn;
    let next = ir::Duration::UntilEndOfNextTurn(ir::PlayerRef::AbilityController);
    for (affected, duration) in [(&everyone, &end), (&controller, &next)] {
        let effect = super::super::continuous::Effect {
            source: &source,
            affected,
            changes: &changes,
            duration,
            evaluation: &evaluation,
        };
        assert!(
            temporary_player_rule(
                &mut Lowering::default(),
                &mut super::super::bindings::Scope::default(),
                &effect
            )
            .unwrap()
            .is_err()
        );
    }
}

fn current() -> ir::ObjectSet {
    ir::ObjectSet::Take {
        objects: Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::Affected),
                zone: ir::EventZone::Library,
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        }),
        count: ir::Expr::Constant(1),
        from: ir::SequenceEnd::Top,
    }
}

fn visibility(audience: ir::VisibilityAudience) -> ir::Change {
    ir::Change::PlayerRule(ir::PlayerRule::Visibility {
        objects: current(),
        audience,
    })
}

fn play(action: ir::CardPlayAction, filter: ir::ObjectFilter) -> ir::Change {
    ir::Change::PlayerRule(ir::PlayerRule::PlayPermission {
        action,
        filter,
        cards: current(),
        origins: ir::CardPlayOrigins(vec![ir::EventZone::Library]),
        terms: None,
        cast_effects: None,
        counter_payment: None,
    })
}

fn compile(changes: &[ir::Change]) -> Lowered<Program> {
    let ability = ir::Ability::Static {
        affected: ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        kind: ir::StaticKind::Ordinary,
        changes: changes.to_vec(),
    };
    let node =
        super::super::static_ability::lower_static(&mut Lowering::default(), &ability, None)?;
    let node = if let NodeAbility::Group(group) = &node {
        group.joined_player_rule().unwrap()
    } else {
        node
    };
    let NodeAbility::Static(node) = node else {
        panic!("static restriction")
    };
    assert!(node.effects.is_empty() && node.contribution.is_none());
    vizier_rules::verify(&node.program, &vizier_rules::NativeRegistry::default()).unwrap();
    Ok(node.program)
}

#[test]
fn visibility_is_distinct_from_permission_to_play() {
    let look = visibility(ir::VisibilityAudience::AffectedPlayer);
    let reveal = visibility(ir::VisibilityAudience::Everyone);
    let land = play(ir::CardPlayAction::PlayLand, ir::ObjectFilter::Any);
    let spells = play(
        ir::CardPlayAction::CastSpell,
        ir::ObjectFilter::AnyOf(vec![
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::CardType(CardType::Enchantment),
        ]),
    );
    let types = u32::from(
        PermanentType::Creature.runtime_bit()
            | PermanentType::Enchantment.runtime_bit()
            | PermanentType::Land.runtime_bit(),
    );
    for (changes, permission) in [
        (vec![look.clone()], Permission::Look),
        (vec![reveal], Permission::Reveal),
        (
            vec![land.clone()],
            Permission::PlayTypes {
                look: false,
                types: u32::from(PermanentType::Land.runtime_bit()),
            },
        ),
        (
            vec![look, land, spells],
            Permission::PlayTypes { look: true, types },
        ),
    ] {
        let program = compile(&changes).unwrap();
        assert_eq!(
            decode_static_library_top_permission(&program),
            Ok(permission)
        );
    }
}

#[test]
fn library_permissions_keep_their_origin_and_filter() {
    let look = visibility(ir::VisibilityAudience::AffectedPlayer);
    let mut buried = look.clone();
    let ir::Change::PlayerRule(ir::PlayerRule::Visibility {
        objects: ir::ObjectSet::Take { count, .. },
        ..
    }) = &mut buried
    else {
        unreachable!()
    };
    *count = ir::Expr::Constant(2);
    let mut other_zone = play(ir::CardPlayAction::PlayLand, ir::ObjectFilter::Any);
    let ir::Change::PlayerRule(ir::PlayerRule::PlayPermission { origins, .. }) = &mut other_zone
    else {
        unreachable!()
    };
    origins.0.push(ir::EventZone::Graveyard);
    for changes in [
        vec![buried],
        vec![other_zone],
        vec![look.clone(), look.clone()],
        vec![look.clone(), visibility(ir::VisibilityAudience::Everyone)],
        vec![play(
            ir::CardPlayAction::CastSpell,
            ir::ObjectFilter::CardType(CardType::Land),
        )],
    ] {
        assert!(compile(&changes).is_err());
    }
    // A land can also be a creature, so this filter names some lands.
    let creatures = ir::ObjectFilter::CardType(CardType::Creature);
    compile(&[play(ir::CardPlayAction::PlayLand, creatures)]).unwrap();
    assert!(player_rules(&mut Lowering::default(), &ir::PlayerSet::All, &[look]).is_err());
}

#[test]
fn arcane_library_permission_preserves_subtype_and_scope() {
    use oracle_ir_grammar::model::mtg_types::SubType;
    let arcane = ir::ObjectFilter::Subtype(SubType::Arcane);
    let permission = play(ir::CardPlayAction::CastSpell, arcane.clone());
    let program = compile(std::slice::from_ref(&permission)).unwrap();
    assert_eq!(
        decode_static_library_top_permission(&program),
        Ok(Permission::CastSubtype("Arcane"))
    );
    // A union is a permission over the shared predicate instead.
    let union = compile(&[play(
        ir::CardPlayAction::CastSpell,
        ir::ObjectFilter::AnyOf(vec![arcane, ir::ObjectFilter::CardType(CardType::Creature)]),
    )])
    .unwrap();
    assert!(crate::decode_static_play_permissions(&union).is_some());
    assert!(player_rules(&mut Lowering::default(), &ir::PlayerSet::All, &[permission]).is_err());
}

#[test]
fn arcane_library_permission_compiles_through_nodes() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"fdeb3389-2d18-4762-8d6d-2b06b5596653",
        "name":"Generic Fuse Library Permission", "layout":"normal", "type_line":"Enchantment",
        "oracle_text":"You may cast Arcane spells from the top of your library."
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert_eq!(
        decode_static_library_top_permission(&card.abilities[0].program),
        Ok(Permission::CastSubtype("Arcane"))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn coalesced_player_rules_keep_separate_ordinals_and_disclosure() {
    use crate::oracle_node::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let look = "You may look at the top card of your library any time.";
    let cast = "You may cast Dragon spells from the top of your library.";
    let reveal = "Play with the top card of your library revealed.";
    let play = "You may play lands from the top of your library.";
    for (text, expected) in [
        (
            format!("{look}\n{cast}"),
            [Permission::Look, Permission::CastSubtype("Dragon")],
        ),
        (
            format!("{reveal}\n{play}"),
            [
                Permission::Reveal,
                Permission::PlayTypes {
                    look: false,
                    types: u32::from(PermanentType::Land.runtime_bit()),
                },
            ],
        ),
    ] {
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000a401",
            "name":"Library Observer", "layout":"normal", "mana_cost":"{3}", "type_line":"Artifact",
            "oracle_text":text,
        }))
        .unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        assert_eq!(card.abilities.len(), 2);
        for (index, ((ability, line), permission)) in card
            .abilities
            .iter()
            .zip(text.lines())
            .zip(expected)
            .enumerate()
        {
            assert_eq!(ability.ordinal, u32::try_from(index).unwrap());
            assert_eq!(ability.source, line);
            assert_eq!(
                decode_static_library_top_permission(&ability.program),
                Ok(permission)
            );
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn top_exile_until_another_tracks_source_and_arrival() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/wrenn-resolve-v240-face.json")).unwrap();
    let mut body = fixture["readings"][0]["card"]["abilities"][0]["args"]["body"].clone();
    body["instructions"][0]["args"]["operation"]["args"]["objects"]["args"]["count"]["args"] =
        serde_json::json!(1);
    body["instructions"][1]["args"]["operation"]["args"]["changes"][0]["args"]["PlayPermission"]
        ["cards"] = serde_json::json!({"kind":"One", "args":{"kind":"Result", "args":{"result":0, "phase":"After", "index":0}}});
    body["instructions"][1]["args"]["operation"]["args"]["duration"] = serde_json::json!({"UntilAnotherExiled":{"by":{"kind":"One","args":{"kind":"AbilityController"}},"with":{"kind":"Source"}}});
    let lower = |body: serde_json::Value| {
        let program: ir::Program = serde_json::from_value(body).unwrap();
        let mut scope = super::super::bindings::Scope {
            resolution: super::super::bindings::Resolution::Activated,
            ..Default::default()
        };
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program)
            .map(|()| scope.emitter.finish(vizier_rules::ProgramKind::Resolution))
    };
    assert!(vizier_rules::is_top_exile_grant(
        &lower(body.clone()).unwrap()
    ));
    body["instructions"][1]["args"]["operation"]["args"]["duration"]["UntilAnotherExiled"]["by"] =
        serde_json::json!({"kind":"One","args":{"kind":"Active"}});
    assert!(lower(body).is_err());
}

#[test]
fn end_step_top_exile_grant_normal_path() {
    use crate::oracle_node::CompilePath;
    let input: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f202", "name":"Exile Grant Probe",
        "layout":"normal", "mana_cost":"{2}{R}", "type_line":"Enchantment",
        "oracle_text":"At the beginning of your end step, if you control a creature with power 4 or greater, exile the top card of your library. You may play that card until you exile another card with this enchantment."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(vizier_rules::is_top_exile_grant(&card.abilities[0].program));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn graveyard_discard_permission_refuses_changed_terms() {
    use vizier_content_magic::GraveyardDiscard;

    let mut json = serde_json::json!({"PlayPermission":{"action":"CastSpell","cards":{"kind":"One","args":{"kind":"Source"}},"origins":["Graveyard"],"filter":{"kind":"Any"},"terms":{"cost":{"Additional":{"kind":"Cost","args":{"parts":[{"Discard":{"count":{"kind":"Constant","args":1},"filter":{"kind":"Any"},"random":false}}]}}},"limit":null,"during":null,"spend_as":null,"into_exile":false,"condition":null,"effects":[],"flash":false,"may_look":false,"then":null,"face_down":null,"cast_filter":null},"cast_effects":null,"counter_payment":null}});
    let rule: ir::PlayerRule = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(
        graveyard_permission::source_discard_cast(&rule),
        Some(GraveyardDiscard::One)
    );
    for (amount, expected) in [(0, None), (2, Some(GraveyardDiscard::Two)), (3, None)] {
        json["PlayPermission"]["terms"]["cost"]["Additional"]["args"]["parts"][0]["Discard"]["count"]
            ["args"] = serde_json::json!(amount);
        let rule: ir::PlayerRule = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(graveyard_permission::source_discard_cast(&rule), expected);
    }
    json["PlayPermission"]["terms"]["cost"]["Additional"]["args"]["parts"][0]["Discard"]["count"]
        ["args"] = serde_json::json!(2);
    let mut random = json.clone();
    random["PlayPermission"]["terms"]["cost"]["Additional"]["args"]["parts"][0]["Discard"]["random"] =
        serde_json::json!(true);
    let rule: ir::PlayerRule = serde_json::from_value(random).unwrap();
    assert_eq!(graveyard_permission::source_discard_cast(&rule), None);
    json["PlayPermission"]["terms"]["flash"] = serde_json::json!(true);
    let rule: ir::PlayerRule = serde_json::from_value(json).unwrap();
    assert_eq!(graveyard_permission::source_discard_cast(&rule), None);
}
