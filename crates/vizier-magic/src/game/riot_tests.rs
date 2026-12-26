use crate::game::test_support::{Driver, object_in};
use crate::game::{MagicCommand, MagicEngine, MagicOutcome};
use crate::state::{GameInt, VariableId, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::{ObjectId, PlayerId};
fn setup(text: &str, zone: ZoneKind) -> (MagicEngine, Driver, ObjectId) {
    let subject = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f136",
        "name":"Generic Riot Subject", "layout":"normal", "type_line":"Creature", "mana_cost":"{0}",
        "oracle_text":text, "power":"1", "toughness":"2"});
    let food = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d085",
        "name":"Generic Food", "layout":"normal", "type_line":"Creature", "mana_cost":"{0}", "power":"1", "toughness":"1"});
    let revival = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d086",
        "name":"Generic Revival", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{0}",
        "oracle_text":"Return target creature card from your graveyard to the battlefield."});
    let pack = CardPack::from_json_lines(&format!("{subject}\n{food}\n{revival}")).unwrap();
    let cards = [
        ("Generic Riot Subject", PlayerId(1), zone),
        ("Generic Food", PlayerId(1), ZoneKind::Battlefield),
        ("Generic Food", PlayerId(1), ZoneKind::Battlefield),
        ("Generic Food", PlayerId(2), ZoneKind::Battlefield),
        ("Generic Revival", PlayerId(1), ZoneKind::Hand),
    ]
    .into_iter()
    .map(|(name, owner, zone)| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let mut engine = MagicEngine::new_puzzle(
        vizier_core::MatchId([82; 16]),
        [82; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let object = object_in(
        &engine,
        Some(PlayerId(1)),
        zone,
        "00000000-0000-4000-8000-00000000f136",
    );
    (engine, driver, object)
}

pub(crate) fn choices_and_repeated_instances_apply_before_spell_and_effect_entry() {
    for effect in [false, true] {
        for instances in [1, 2] {
            for counters in 0..=instances {
                let (mut engine, mut driver, subject) = setup(
                    &vec!["Riot"; usize::try_from(instances).unwrap()].join("\n"),
                    if effect {
                        ZoneKind::Graveyard
                    } else {
                        ZoneKind::Hand
                    },
                );
                if effect {
                    let revival = object_in(
                        &engine,
                        Some(PlayerId(1)),
                        ZoneKind::Hand,
                        "00000000-0000-4000-8000-00000000d086",
                    );
                    driver.cast_target(
                        &mut engine,
                        PlayerId(1),
                        revival,
                        crate::Target::Object(subject),
                    );
                } else {
                    driver.commit(
                        &mut engine,
                        PlayerId(1),
                        MagicCommand::CastSpell { object: subject },
                    );
                }
                driver.pass_holder(&mut engine);
                let outcome = driver.pass_holder(&mut engine);
                assert!(
                    matches!(outcome, MagicOutcome::SuspendedVariables(_)),
                    "{outcome:?}"
                );
                let choice = engine.pending_variable_decision().unwrap();
                assert_eq!(choice.variables[0].maximum.get(), instances);
                assert_recipient_roots(&engine, true);
                driver.checkpoint(&engine);
                driver.commit(
                    &mut engine,
                    choice.player,
                    MagicCommand::ChooseVariables {
                        decision_id: choice.id,
                        decision_revision: choice.expected_revision,
                        variables: vec![crate::game::VariableSelection {
                            variable: VariableId(0),
                            value: GameInt::new(counters),
                        }],
                    },
                );
                let entered = object_in(
                    &engine,
                    None,
                    ZoneKind::Battlefield,
                    "00000000-0000-4000-8000-00000000f136",
                );
                let object = engine.state.objects().get(entered).unwrap();
                assert_eq!(
                    object
                        .counters
                        .get(&crate::game::PLUS_ONE_PLUS_ONE_COUNTER)
                        .copied()
                        .unwrap_or(GameInt::ZERO)
                        .get(),
                    counters
                );
                let current = engine.current_characteristics(entered).unwrap();
                let haste = engine
                    .pack
                    .catalog()
                    .registries
                    .keywords
                    .id_for("Haste")
                    .unwrap();
                assert_eq!(current.keywords.contains(&haste), counters < instances);
                assert_eq!(current.power, Some(GameInt::new(1 + counters)));
                assert_recipient_roots(&engine, false);
                driver.checkpoint(&engine);
                // The granted haste has its own lifetime on this incarnation.
                assert_eq!(
                    engine
                        .state
                        .objects()
                        .get(entered)
                        .unwrap()
                        .designations
                        .iter()
                        .any(|d| d.kind == crate::state::RIOT_HASTE_DESIGNATION),
                    counters < instances
                );
            }
        }
    }
}
fn assert_recipient_roots(engine: &MagicEngine, pending: bool) {
    for player in [PlayerId(1), PlayerId(2)] {
        let mut projection = crate::ViewerProjection::for_player_view(player, 7);
        let observation = crate::recipient::ObservationCursor::new(
            crate::recipient::StreamScope {
                session: engine.match_id().0,
                recipient: player,
                rules: engine.card_pack().ruleset().hash(),
                content: engine.card_pack().canonical_hash(),
                schema: crate::recipient::CURSOR_SCHEMA,
            },
            crate::recipient::Position {
                sequence: 0,
                digest: vizier_core::Hash256::ZERO,
            },
        )
        .unwrap();
        let view = engine
            .player_view(&mut projection, observation, |owner, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(owner.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .expect("riot PlayerView");
        let graph = view.recipient().graph().clone();
        if pending && player != PlayerId(1) {
            assert!(
                graph.pending_variables.is_none(),
                "choice is private to its controller"
            );
            continue;
        }
        let hypothesis =
            crate::game::test_support::recipient_audit_truth(engine, &projection, &view);
        if pending {
            let mut forged = graph.clone();
            forged.pending_variables.as_mut().unwrap().variables[0].maximum = GameInt::new(99);
            assert!(
                MagicEngine::from_semantic_graph(
                    engine.match_id(),
                    [82; 32],
                    engine.card_pack().clone(),
                    &forged,
                    &hypothesis
                )
                .is_err(),
                "recipient bounds must be reconstructed from riot"
            );
        }
        let mut root = MagicEngine::from_semantic_graph(
            engine.match_id(),
            [82; 32],
            engine.card_pack().clone(),
            &graph,
            &hypothesis,
        )
        .unwrap_or_else(|error| {
            panic!("independent riot recipient root {player:?}, pending {pending}: {error:?}")
        });
        #[cfg(feature = "performance-harness")]
        assert_eq!(
            crate::HypotheticalPosition::from_recipient_graph(
                engine.card_pack().clone(),
                &graph,
                &hypothesis,
                [82; 32]
            )
            .unwrap()
            .recipient_graph(player)
            .unwrap(),
            graph
        );
        if pending {
            let choice = root
                .pending_variable_decision()
                .expect("recipient riot choice");
            let mut driver = Driver::new();
            let outcome = driver.submit(
                &mut root,
                player,
                MagicCommand::ChooseVariables {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    variables: vec![crate::game::VariableSelection {
                        variable: VariableId(0),
                        value: GameInt::ZERO,
                    }],
                },
                String::new(),
            );
            assert!(
                if player == choice.player {
                    matches!(outcome, MagicOutcome::Committed(_))
                } else {
                    matches!(outcome, MagicOutcome::Rejected(_))
                },
                "recipient resume: {outcome:?}"
            );
        }
    }
}

#[test]
fn printed_rhythm_counts_distinct_grant_sources_on_prospective_entry() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vizier-content-magic-compiler/src/testdata/rhythm-riot-drafts/exact-sources.jsonl"
    ));
    let pack = CardPack::from_json_lines(source).unwrap();
    let make = |name, owner, zone| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let a = PlayerId(1);
    let b = PlayerId(2);
    let cards = vec![
        make("Rhythm of the Wild", a, ZoneKind::Battlefield),
        make("Rhythm of the Wild", a, ZoneKind::Battlefield),
        make("Zhur-Taa Goblin", a, ZoneKind::Hand),
        make("Zhur-Taa Goblin", b, ZoneKind::Hand),
    ];
    let engine = MagicEngine::new_puzzle(
        vizier_core::MatchId([93; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    for (player, expected) in [(a, 3), (b, 1)] {
        let object = object_in(
            &engine,
            Some(player),
            ZoneKind::Hand,
            "1003304f-af01-4235-af82-6ef901bd00bf",
        );
        let base = crate::game::modal_dfc_entry::abilities_for_entry(
            &engine,
            object,
            engine.card_definition(object).unwrap(),
        );
        let movement = crate::state::ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Battlefield, None),
            crate::state::RegionPlacement::Top,
            crate::game::actions::permanent(player, engine.state.next_timestamp, false),
        );
        assert_eq!(engine.pack.riot_instances(&base), 1);
        let entering = engine
            .rules_query()
            .entering_abilities_of_move(&movement, base)
            .unwrap();
        assert_eq!(engine.pack.riot_instances(&entering), expected);
        assert!(engine.rules_query().object(object).is_some());
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                .contains(&object)
        );
    }
}

#[test]
fn rhythm_grants_riot_to_face_down_cast_without_revealing_printed_riot() {
    // The hidden face has its own Riot, but only Rhythm's grant applies to a
    // face-down 2/2. Both legal choices are reconstructed by both recipients.
    const SUBJECT: &str = "00000000-0000-4000-8000-00000000d168";
    let printed = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vizier-content-magic-compiler/src/testdata/rhythm-riot-drafts/exact-sources.jsonl"
    ));
    let hidden = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d168","name":"Generic Hidden Riot","layout":"normal","mana_cost":"{7}","type_line":"Creature — Beast","oracle_text":"Riot\nDisguise {2}{U}","power":"4","toughness":"5","keywords":["Riot","Disguise"]}"#;
    let island = include_str!("../../../../fixtures/cards/vertical-slice.jsonl")
        .lines()
        .find(|line| line.contains(r#""name":"Island""#))
        .unwrap();
    let pack = CardPack::from_json_lines(&format!("{printed}\n{hidden}\n{island}")).unwrap();
    let island = pack.id_for_name("Island").unwrap();
    for (with_rhythm, counters) in [(true, 0), (true, 1), (false, 0)] {
        let a = PlayerId(1);
        let b = PlayerId(2);
        let mut cards = vec![PuzzleCard {
            definition: pack.id_for_oracle(SUBJECT).unwrap(),
            owner: a,
            zone: ZoneKind::Hand,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }];
        cards.extend(std::iter::repeat_n(
            PuzzleCard {
                definition: island,
                owner: a,
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            },
            3,
        ));
        if with_rhythm {
            cards.push(PuzzleCard {
                definition: pack.id_for_name("Rhythm of the Wild").unwrap(),
                owner: a,
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            });
        }
        for owner in [a, b] {
            for _ in 0..4 {
                cards.push(PuzzleCard {
                    definition: pack.id_for_oracle(SUBJECT).unwrap(),
                    owner,
                    zone: ZoneKind::Library,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                });
            }
        }
        let mut engine = MagicEngine::new_puzzle(
            vizier_core::MatchId([94; 16]),
            [94; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let islands = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|object| engine.card_definition(*object) == Some(island))
            .collect::<Vec<_>>();
        assert_eq!(islands.len(), 3);
        for source in islands {
            driver.commit(
                &mut engine,
                a,
                MagicCommand::ActivateManaAbility {
                    activation: crate::game::ManaAbilityActivation {
                        source,
                        ability_ordinal: 0,
                        mana_kind: None,
                        sacrifice: None,
                        counters_removed: None,
                    },
                },
            );
        }
        let source = object_in(&engine, Some(a), ZoneKind::Hand, SUBJECT);
        let ordinal = super::super::morph::ability(&engine, source)
            .expect("disguise")
            .ordinal;
        driver.commit(
            &mut engine,
            a,
            MagicCommand::ActivateAbility {
                activation: crate::game::AbilityActivation {
                    source,
                    ability_ordinal: ordinal,
                },
            },
        );
        driver.pass_holder(&mut engine);
        let outcome = driver.pass_holder(&mut engine);
        if with_rhythm {
            assert!(
                matches!(outcome, MagicOutcome::SuspendedVariables(_)),
                "{outcome:?}"
            );
            let choice = engine.pending_variable_decision().unwrap();
            assert_eq!(
                choice.variables[0].maximum.get(),
                1,
                "hidden intrinsic Riot is not active"
            );
            assert_recipient_roots(&engine, true);
            driver.commit(
                &mut engine,
                choice.player,
                MagicCommand::ChooseVariables {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    variables: vec![crate::game::VariableSelection {
                        variable: VariableId(0),
                        value: GameInt::new(counters),
                    }],
                },
            );
        } else {
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        }
        let entered = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
        let object = engine.state.objects().get(entered).unwrap();
        assert_eq!(
            object
                .counters
                .get(&crate::game::PLUS_ONE_PLUS_ONE_COUNTER)
                .copied()
                .unwrap_or(GameInt::ZERO)
                .get(),
            counters
        );
        let current = engine.current_characteristics(entered).unwrap();
        assert_eq!(current.power, Some(GameInt::new(2 + counters)));
        let haste = engine
            .pack
            .catalog()
            .registries
            .keywords
            .id_for("Haste")
            .unwrap();
        assert_eq!(
            current.keywords.contains(&haste),
            with_rhythm && counters == 0
        );
        assert_recipient_roots(&engine, false);
    }
}

#[test]
fn granted_riot_on_physical_meld_reconstructs_chooser_root() {
    let rhythm = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vizier-content-magic-compiler/src/testdata/rhythm-riot-drafts/exact-sources.jsonl"
    ));
    let meld = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/foundation-meld.jsonl"
    ));
    let pack = CardPack::from_json_lines(&format!("{rhythm}\n{meld}")).unwrap();
    let a = PlayerId(1);
    let b = PlayerId(2);
    let mut rows = vec![
        ("Rhythm of the Wild", a, ZoneKind::Battlefield),
        ("Generic Meld Left", a, ZoneKind::Battlefield),
        ("Generic Meld Right", a, ZoneKind::Battlefield),
    ];
    for player in [a, b] {
        rows.extend(std::iter::repeat_n(
            ("Generic Meld Right", player, ZoneKind::Library),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        vizier_core::MatchId([96; 16]),
        [96; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let left = object_in(
        &engine,
        None,
        ZoneKind::Battlefield,
        "00000000-0000-4000-8000-00000000de01",
    );
    let right = object_in(
        &engine,
        None,
        ZoneKind::Battlefield,
        "00000000-0000-4000-8000-00000000de02",
    );
    driver.commit(
        &mut engine,
        a,
        MagicCommand::ActivateAbility {
            activation: crate::game::AbilityActivation {
                source: left,
                ability_ordinal: 0,
            },
        },
    );
    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectChoice(partner) = outcome else {
        panic!("meld partner choice: {outcome:?}");
    };
    assert_eq!(partner.player, a);
    assert!(partner.candidates.contains(&right));
    let outcome = driver.submit(
        &mut engine,
        a,
        partner.choose(right).unwrap(),
        String::new(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedVariables(_)),
        "meld Riot entry: {outcome:?}"
    );
    let pending = engine.pending_variable_decision().unwrap();
    assert_eq!(pending.player, a);
    assert_eq!(pending.variables[0].minimum.get(), 0);
    assert_eq!(pending.variables[0].maximum.get(), 1);
    // These cards are still the physical components of the pending meld.
    assert_eq!(
        engine.state.active_object(left).unwrap().location,
        engine.location(ZoneKind::Battlefield, None)
    );
    assert_eq!(
        engine.state.active_object(right).unwrap().location,
        engine.location(ZoneKind::Battlefield, None)
    );
    for viewer in [a, b] {
        let mut projection = crate::ViewerProjection::for_player_view(viewer, 7);
        let observation = crate::recipient::ObservationCursor::new(
            crate::recipient::StreamScope {
                session: engine.match_id().0,
                recipient: viewer,
                rules: engine.card_pack().ruleset().hash(),
                content: engine.card_pack().canonical_hash(),
                schema: crate::recipient::CURSOR_SCHEMA,
            },
            crate::recipient::Position {
                sequence: 0,
                digest: vizier_core::Hash256::ZERO,
            },
        )
        .unwrap();
        let view = engine
            .player_view(&mut projection, observation, |owner, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(owner.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .expect("meld Riot PlayerView");
        let graph = view.recipient().graph().clone();
        if viewer == b {
            assert!(
                graph.pending_variables.is_none(),
                "opponent cannot see the choice"
            );
            continue;
        }
        assert!(graph.pending_variables.as_ref().unwrap().effect_entry);
        let hypothesis =
            crate::game::test_support::recipient_audit_truth(&engine, &projection, &view);
        let mut forged = graph.clone();
        forged.pending_variables.as_mut().unwrap().variables[0].maximum = GameInt::new(2);
        assert!(
            MagicEngine::from_semantic_graph(
                engine.match_id(),
                [96; 32],
                engine.card_pack().clone(),
                &forged,
                &hypothesis,
            )
            .is_err(),
            "Riot bounds must be derived from the actual meld grant"
        );
        for counters in [0, 1] {
            let mut root = MagicEngine::from_semantic_graph(
                engine.match_id(),
                [96; 32],
                engine.card_pack().clone(),
                &graph,
                &hypothesis,
            )
            .expect("meld entry independent root");
            let choice = root
                .pending_variable_decision()
                .expect("reconstructed Riot decision");
            let mut resumed = Driver::new();
            let command = MagicCommand::ChooseVariables {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                variables: vec![crate::game::VariableSelection {
                    variable: VariableId(0),
                    value: GameInt::new(counters),
                }],
            };
            assert!(
                matches!(
                    resumed.submit(&mut root, b, command.clone(), String::new()),
                    MagicOutcome::Rejected(_)
                ),
                "only controller may choose"
            );
            let outcome = resumed.submit(&mut root, a, command, String::new());
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "meld resume: {outcome:?}"
            );
            let result = object_in(
                &root,
                None,
                ZoneKind::Battlefield,
                "00000000-0000-4000-8000-00000000de03",
            );
            let object = root.state.active_object(result).unwrap();
            assert_eq!(
                object
                    .counters
                    .get(&crate::game::PLUS_ONE_PLUS_ONE_COUNTER)
                    .copied()
                    .unwrap_or(GameInt::ZERO)
                    .get(),
                counters
            );
            let haste = root
                .pack
                .catalog()
                .registries
                .keywords
                .id_for("Haste")
                .unwrap();
            assert_eq!(
                root.current_characteristics(result)
                    .unwrap()
                    .keywords
                    .contains(&haste),
                counters == 0
            );
        }
    }
}
