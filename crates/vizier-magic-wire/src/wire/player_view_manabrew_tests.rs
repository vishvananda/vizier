#[path = "player_view_manabrew_void.rs"]
mod void;

use super::*;
use serde_json::{Value, json};

#[path = "player_view_attached_restriction_ledger.rs"]
mod attached_restriction_ledger;
#[path = "player_view_celebration_ledger.rs"]
mod celebration_ledger;
#[path = "player_view_cloak_ledger.rs"]
mod cloak_ledger;
#[path = "player_view_infusion_ledger.rs"]
mod infusion_ledger;
#[path = "player_view_manabrew_modes.rs"]
mod modes;
#[path = "player_view_repeat_modes_ledger.rs"]
mod repeat_modes_ledger;
#[path = "player_view_revolt_ledger.rs"]
mod revolt_ledger;
#[path = "player_view_time_travel_ledger.rs"]
mod time_travel_ledger;
#[path = "player_view_valiant_ledger.rs"]
mod valiant_ledger;
use modes::{Rejection, SelectionBinding, SelectionPrompt, export_modes};

const LEDGER: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../design/player-view-manabrew-ledger.json"
));
const GOLDEN: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/analysis/manabrew-entry-selection.json"
));

#[test]
fn manabrew_boundary_ledger_covers_fields_and_action_families() {
    let mut ledger: Value = serde_json::from_str(LEDGER).expect("ledger");
    attached_restriction_ledger::classify(&mut ledger);
    super::mayhem::declare_external_discard_history_gaps(&mut ledger);
    void::classify(&mut ledger);
    celebration_ledger::classify(&mut ledger);
    cloak_ledger::classify(&mut ledger);
    // The pinned external-adapter ledger predates the dungeon foundation.
    // Keep its reviewed gaps explicit beside the new typed boundary owner.
    ledger["messages"]["vizier.mtg.v2.TypedDecision"]["venture"] = json!(
        "gap: dungeon and room selection needs an audited external prompt mapping preserving issued diagram identities"
    );
    ledger["messages"]["vizier.protocol.v1.ClientDecision"]["mtg_venture"] = json!(
        "gap: dungeon and room answers need an audited external binding to the issued selection prompt"
    );
    repeat_modes_ledger::classify(&mut ledger);
    infusion_ledger::classify(&mut ledger);
    revolt_ledger::classify(&mut ledger);
    valiant_ledger::classify(&mut ledger);
    time_travel_ledger::classify(&mut ledger);
    assert_eq!(ledger["protocol"]["version"], "5.11.2");
    assert_eq!(
        ledger["protocol"]["commit"],
        "9804069eabc61a79e7b2a2c3a828eb56da9116af"
    );
    let pool = vizier_protocol::descriptor_pool();
    let expected_messages = [
        "vizier.recipient.v1.PlayerView",
        "vizier.recipient.v1.DecisionControl",
        "vizier.recipient.v1.PriorObjectGroup",
        "vizier.recipient.v1.PendingValueChoice",
        "vizier.recipient.v1.PendingObjectChoice",
        "vizier.recipient.v1.RetainedSourceCandidate",
        "vizier.recipient.v1.ScalarQueryObservation",
        "vizier.mtg.v2.MagicClientState",
        "vizier.mtg.v2.TypedDecision",
        "vizier.mtg.v2.ActionOffer",
        "vizier.mtg.v2.ModeSelectionRequest",
        "vizier.mtg.v2.VisibleHistoryFact",
        "vizier.mtg.v2.VisibleHistoryLifeGain",
        "vizier.mtg.v2.VisibleHistoryControlAcquisition",
        "vizier.protocol.v1.ClientCommand",
        "vizier.protocol.v1.ClientDecision",
        "vizier.recipient.v1.HistoryReference",
        "vizier.recipient.v1.HistoryRecipient",
        "vizier.recipient.v1.HistoryDamage",
        "vizier.recipient.v1.HistoryLifeGain",
        "vizier.recipient.v1.HistoryDamagedThisGame",
        "vizier.recipient.v1.HistoryControlAcquisition",
        "vizier.recipient.v1.HistoryDeath",
        "vizier.recipient.v1.HistoryDiscarded",
        "vizier.recipient.v1.HistoryDrawCard",
        "vizier.recipient.v1.HistoryDraws",
        "vizier.recipient.v1.HistoryDrawFact",
        "vizier.recipient.v1.HistoryTap",
        "vizier.recipient.v1.HistoryTurnBegan",
        "vizier.recipient.v1.HistoryDeparture",
        "vizier.recipient.v1.HistoryObservation",
        "vizier.recipient.v1.HistoryBaseline",
        "vizier.recipient.v1.HistoryRecord",
        "vizier.recipient.v1.HistoryFamilyCoverage",
        "vizier.recipient.v1.HistoryFact",
        "vizier.recipient.v1.HistoryFlowCheckpoint",
        "vizier.recipient.v1.HistoryCheckpoint",
        "vizier.recipient.v1.HistoryBatchDelivery",
        "vizier.recipient.v1.HistoryViewDecision",
        "vizier.recipient.v1.HistoryViewBoundary",
        "vizier.recipient.v1.HistoryAnchorMapping",
        "vizier.recipient.v1.HistoryGraphRebind",
        "vizier.recipient.v1.HistoryViewDelivery",
        "vizier.recipient.v1.LibraryMillReceipt",
        "vizier.recipient.v1.MilledSelectionReceipt",
        "vizier.recipient.v1.CounterChoiceProgress",
        "vizier.recipient.v1.CounterChoicePick",
    ]
    .into_iter()
    .collect::<BTreeSet<_>>();
    let messages = ledger["messages"].as_object().expect("messages");
    assert_eq!(
        messages.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        expected_messages
    );
    for (name, entries) in messages {
        let descriptor = pool.get_message_by_name(name).expect("message descriptor");
        let fields = descriptor
            .fields()
            .map(|field| field.name().to_owned())
            .collect::<BTreeSet<_>>();
        let entries = entries.as_object().expect("entries");
        assert_eq!(
            entries.keys().cloned().collect::<BTreeSet<_>>(),
            fields,
            "{name}"
        );
        check_classifications(entries);
    }
    let actions = ledger["actions"].as_object().expect("actions");
    let action_names = pool
        .get_enum_by_name("vizier.mtg.v2.VisibleActionKind")
        .expect("action enum")
        .values()
        .map(|value| value.name().to_owned())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        actions.keys().cloned().collect::<BTreeSet<_>>(),
        action_names
    );
    check_classifications(actions);
}

fn check_classifications(entries: &serde_json::Map<String, Value>) {
    for (field, entry) in entries {
        let (class, reason) = entry
            .as_str()
            .expect("classification")
            .split_once(": ")
            .expect("reason");
        assert!(matches!(class, "exact" | "transform" | "gap"), "{field}");
        assert!(!reason.is_empty(), "{field}");
    }
}

fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    id: u64,
    command: MagicCommand,
) -> MagicOutcome {
    engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(id),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        },
        command,
    )
}

fn mode_game(different_hidden_deck: bool) -> (CardPack, MagicEngine, PlayerView) {
    let (pack, _) = game();
    let prism = pack.id_for_name("Entry Prism").expect("prism");
    let opponent = pack
        .id_for_name(if different_hidden_deck {
            "Fireball"
        } else {
            "Mountain"
        })
        .unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([84; 16]),
        [15; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![prism; 2]),
            (PlayerId(2), vec![opponent; 2]),
        ],
        1,
    )
    .expect("game");
    let source = crate::legend_wire_support::objects_in(
        &engine,
        &pack,
        ZoneKind::Hand,
        "00000000-0000-4000-8000-000000000963",
    )[0];
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::CastSpell { object: source }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority),
        MagicOutcome::SuspendedModes(_)
    ));
    let encoded = encode_player_view(&view(&engine)).expect("encode one view");
    let decoded = decode_player_view(&encoded, &pack).expect("decode one view");
    (pack, engine, decoded)
}

fn exported(view: &PlayerView) -> (SelectionPrompt, SelectionBinding) {
    export_modes(
        view,
        23,
        "Choose a color".into(),
        ["White", "Blue", "Black", "Red", "Green"]
            .into_iter()
            .map(String::from)
            .collect(),
    )
    .expect("supported selection")
}

fn response(prompt_id: u32, indices: &[usize]) -> String {
    json!({ "kind": "response", "promptId": prompt_id,
        "action": { "type": "chooseFromSelection",
            "output": { "type": "selectionDecision", "chosenIndices": indices } }
    })
    .to_string()
}

#[test]
fn manabrew_selection_matches_pinned_json_and_resumes_each_legal_choice() {
    let (_, engine, player) = mode_game(false);
    let (prompt, _) = exported(&player);
    assert_eq!(
        serde_json::to_value(&prompt).unwrap(),
        serde_json::from_str::<Value>(GOLDEN).unwrap()
    );
    let parsed: SelectionPrompt = serde_json::from_str(GOLDEN).expect("pinned subset schema");
    assert_eq!(parsed, prompt);
    let decision = player.view().mode.as_ref().unwrap();
    let legal = player
        .view()
        .bounded_choice_commands(5)
        .expect("native legal choices");
    assert!(legal.complete);
    for (index, expected) in legal.choices.iter().enumerate() {
        let (_, mut binding) = exported(&player);
        let command = binding
            .respond(&player, PlayerId(1), &response(23, &[index]))
            .unwrap();
        assert_eq!(&command, expected, "original mode IDs and decision fence");
        let mut child = engine.clone();
        assert!(matches!(
            submit(
                &mut child,
                PlayerId(1),
                player.decision_parent().unwrap().0,
                command
            ),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(
            binding.respond(&player, PlayerId(1), &response(23, &[index])),
            Err(Rejection::Duplicate)
        );
    }
    assert_ne!(decision.modes[0].0, 0, "an external index is not a ModeId");
}

#[test]
fn manabrew_selection_rejects_invalid_responses_without_consuming_prompt() {
    let (_, _, player) = mode_game(false);
    let (_, binding) = exported(&player);
    for (seat, json, rejection) in [
        (PlayerId(2), response(23, &[0]), Rejection::WrongSeat),
        (PlayerId(1), response(24, &[0]), Rejection::WrongPrompt),
        (PlayerId(1), response(23, &[]), Rejection::Cardinality),
        (PlayerId(1), response(23, &[0, 1]), Rejection::Cardinality),
        (PlayerId(1), response(23, &[99]), Rejection::UnknownOption),
        (PlayerId(1), "{\"kind\":\"response\",\"promptId\":23,\"action\":{\"type\":\"chooseAction\",\"output\":{\"type\":\"pass\"}}}".into(), Rejection::Malformed),
        (PlayerId(1), response(23, &[0]).replace("chosenIndices", "modeIds"), Rejection::Malformed),
        (PlayerId(1), response(23, &[0]).replace("[0]", "[-1]"), Rejection::Malformed),
    ] {
        let mut attempt = binding.clone();
        assert_eq!(attempt.respond(&player, seat, &json), Err(rejection));
        assert!(attempt.respond(&player, PlayerId(1), &response(23, &[0])).is_ok());
    }
}

#[test]
fn manabrew_selection_rejects_completed_or_rotated_views() {
    let (pack, mut engine, player) = mode_game(false);
    let (_, mut binding) = exported(&player);
    let command = binding
        .clone()
        .respond(&player, PlayerId(1), &response(23, &[0]))
        .unwrap();
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            player.decision_parent().unwrap().0,
            command
        ),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(
        binding.respond(&view(&engine), PlayerId(1), &response(23, &[0])),
        Err(Rejection::Stale)
    );
    let mut rotated = wire(&player);
    rotated.projection_epoch += 1;
    let rotated = decode_player_view(&rotated.encode_to_vec(), &pack).expect("rotated scope");
    assert_eq!(
        binding.respond(&rotated, PlayerId(1), &response(23, &[0])),
        Err(Rejection::Stale)
    );
}

#[test]
fn manabrew_selection_privacy_twins_have_identical_prompts() {
    let (_, _, first) = mode_game(false);
    let (_, _, second) = mode_game(true);
    assert_eq!(exported(&first).0, exported(&second).0);
    let (_, engine) = game();
    let observer = view_for(&engine, PlayerId(2));
    assert!(matches!(
        export_modes(&observer, 23, "title".into(), Vec::new()),
        Err(Rejection::MissingDecision)
    ));
    let json = serde_json::to_string(&exported(&first).0).unwrap();
    for hidden in [
        "recipient",
        "deckContext",
        "sourceCard",
        "checkpoint",
        "definition",
    ] {
        assert!(!json.contains(hidden), "{hidden}");
    }
}

#[test]
fn manabrew_nonacting_entry_choice_exports_only_a_public_wait() {
    let (pack, engine, acting) = mode_game(false);
    assert!(engine.project(PlayerId(2)).mode.is_none());
    let graph = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("public continuation");
    assert!(graph.pending_entry_values.is_some());
    let observer = try_view_for(&engine, PlayerId(2)).expect("waiting player view");
    let bytes = encode_player_view(&observer).expect("encode public wait");
    let decoded = decode_player_view(&bytes, &pack).expect("decode public wait");
    assert_eq!(decoded, observer);
    assert_eq!(encode_player_view(&decoded).unwrap(), bytes);
    let control = decoded.recipient().graph().decision_control.unwrap();
    assert_eq!(
        (control.subject, control.authority),
        (PlayerId(1), PlayerId(1))
    );
    assert_eq!(Some(control), acting.recipient().graph().decision_control);
    assert!(decoded.view().mode.is_none());
    assert!(decoded.view().decision.is_none());
    assert!(decoded.view().payment.is_none());
    assert!(decoded.decision_parent().is_none());
    assert!(matches!(
        export_modes(&decoded, 23, "title".into(), Vec::new()),
        Err(Rejection::MissingDecision)
    ));
}

#[test]
fn player_view_wire_rejects_missing_or_conflicting_decision_control() {
    use vizier_magic::{RecipientCheckpointError, SimulationError};
    use vizier_protocol::vizier::recipient::v1 as recipient;
    let (pack, _, player) = mode_game(false);
    let message = wire(&player);
    let graph_bytes = &message.recipient.as_ref().unwrap().families[1];
    let graph = recipient::ReferenceGraph::decode(&**graph_bytes).unwrap();
    assert_eq!(
        graph.graph_schema,
        vizier_magic::SemanticReferenceGraph::SCHEMA_VERSION
    );
    for control in [
        None,
        Some(recipient::DecisionControl {
            subject: 2,
            authority: 1,
        }),
        Some(recipient::DecisionControl {
            subject: 1,
            authority: 99,
        }),
    ] {
        let mut corrupted = message.clone();
        let mut graph = graph.clone();
        graph.decision_control = control;
        corrupted.recipient.as_mut().unwrap().families[1] = graph.encode_to_vec();
        assert_eq!(
            rejection(&pack, &corrupted),
            PlayerViewCodecError::Recipient(RecipientCheckpointCodecError::Checkpoint(
                RecipientCheckpointError::Graph(SimulationError::InvalidObservation)
            ))
        );
    }
    let mut contradictory = message.clone();
    let mut wrong_authority = graph.clone();
    wrong_authority.decision_control.as_mut().unwrap().authority = 2;
    contradictory.recipient.as_mut().unwrap().families[1] = wrong_authority.encode_to_vec();
    assert_eq!(
        rejection(&pack, &contradictory),
        PlayerViewCodecError::View(PlayerViewError::InconsistentFact("decision.control"))
    );
    let mut previous = message;
    let mut old = graph;
    old.graph_schema = 86;
    previous.recipient.as_mut().unwrap().families[1] = old.encode_to_vec();
    assert!(matches!(
        rejection(&pack, &previous),
        PlayerViewCodecError::Recipient(_)
    ));
}

#[test]
fn hidden_cast_stages_do_not_leak_through_public_control() {
    draw_cast_wire_phases();
    let (pack, _) = game();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([86; 16]),
        [17; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                PuzzleCard {
                    definition: pack.id_for_name("Fireball").unwrap(),
                    owner: PlayerId(1),
                    zone: ZoneKind::Hand,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
                PuzzleCard {
                    definition: pack.id_for_name("Mountain").unwrap(),
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
            ],
        },
    )
    .expect("puzzle");
    let source = crate::legend_wire_support::objects_in(
        &engine,
        &pack,
        ZoneKind::Hand,
        "aa7714b0-2bfb-458a-8ebf-37ec2c53383e",
    )[0];
    let MagicOutcome::SuspendedVariables(variables) = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::CastSpell { object: source },
    ) else {
        panic!("variable stage")
    };
    let before = encode_player_view(&view_for(&engine, PlayerId(2))).unwrap();
    let MagicOutcome::Suspended(targets) = submit(
        &mut engine,
        PlayerId(1),
        1,
        variables.choose_x(0_i64.into()).unwrap(),
    ) else {
        panic!("target stage")
    };
    assert_eq!(
        encode_player_view(&view_for(&engine, PlayerId(2))).unwrap(),
        before
    );
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            1,
            targets
                .choose_single(vizier_magic::Target::Player(PlayerId(2)))
                .unwrap()
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    let waiting = view_for(&engine, PlayerId(2));
    assert_eq!(encode_player_view(&waiting).unwrap(), before);
    let graph = waiting.recipient().graph();
    assert!(
        graph.pending
            && graph.pending_variables.is_none()
            && graph.pending_targets.is_none()
            && graph.pending_payment.is_none()
    );
    let control = graph.decision_control.unwrap();
    assert_eq!(
        (control.subject, control.authority),
        (PlayerId(1), PlayerId(1))
    );
    assert!(waiting.decision_parent().is_none());
    assert!(matches!(
        export_modes(&waiting, 23, "title".into(), Vec::new()),
        Err(Rejection::MissingDecision)
    ));
}

#[test]
fn manabrew_selection_keeps_unmapped_engine_abort_explicit() {
    let pack = crate::wire::recipient_test_games::pack();
    let salve = pack.id_for_name("Healing Salve").expect("salve");
    let plains = pack.id_for_name("Plains").expect("plains");
    let mut engine = MagicEngine::new_puzzle(
        MatchId([85; 16]),
        [16; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                PuzzleCard {
                    definition: salve,
                    owner: PlayerId(1),
                    zone: ZoneKind::Hand,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
                PuzzleCard {
                    definition: plains,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
            ],
        },
    )
    .expect("puzzle");
    let source = crate::legend_wire_support::objects_in(
        &engine,
        &pack,
        ZoneKind::Hand,
        "8da8644c-75a1-4fe9-8e94-900d948d631c",
    )[0];
    let outcome = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::CastSpell { object: source },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedModes(_)),
        "{outcome:?}"
    );
    let bytes = encode_player_view(&view(&engine)).expect("encode");
    let player = decode_player_view(&bytes, &pack).expect("decode");
    assert!(player.view().mode.as_ref().unwrap().cancelable);
    let before = engine.serialization_record();
    assert!(matches!(
        export_modes(
            &player,
            24,
            "Choose mode".into(),
            vec!["Gain".into(), "Prevent".into()]
        ),
        Err(Rejection::UnmappedAbort)
    ));
    assert_eq!(engine.serialization_record(), before);
    assert!(
        export_modes(&mode_game(false).2, 24, "title".into(), Vec::new())
            .is_err_and(|error| error == Rejection::Presentation)
    );
}

fn draw_cast_wire_phases() {
    use vizier_magic::{AbilityActivation, Target};
    mod fixture {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/mtg/revealed_draw_cast_input.rs"
        ));
    }
    let pack = CardPack::from_compiler_inputs(fixture::inputs(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    ))))
    .unwrap();
    for spell in ["Grizzly Bears", "Lightning Bolt", "Generic Free Kicker"] {
        let cards = [
            ("Generic Draw Cast Device", ZoneKind::Battlefield),
            (spell, ZoneKind::Library),
            ("Forest", ZoneKind::Library),
            ("Forest", ZoneKind::Library),
        ]
        .into_iter()
        .map(|(name, zone)| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([97; 16]),
            [98; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let source = crate::legend_wire_support::objects_in(
            &engine,
            &pack,
            ZoneKind::Battlefield,
            fixture::DEVICE,
        )[0];
        assert!(matches!(
            submit(
                &mut engine,
                PlayerId(1),
                1,
                MagicCommand::ActivateAbility {
                    activation: AbilityActivation {
                        source,
                        ability_ordinal: 0
                    }
                }
            ),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
        let outcome = submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority);
        let MagicOutcome::SuspendedObjectChoice(choice) = outcome else {
            panic!("draw offer: {outcome:?}");
        };
        roundtrip_draw_phase(&engine);
        let outcome = submit(
            &mut engine,
            choice.player,
            3,
            choice.choose(choice.candidates[0]).unwrap(),
        );
        if spell == "Lightning Bolt" {
            let MagicOutcome::Suspended(targets) = outcome else {
                panic!("target phase: {outcome:?}");
            };
            roundtrip_draw_phase(&engine);
            assert!(matches!(
                submit(
                    &mut engine,
                    targets.player,
                    3,
                    targets.choose_single(Target::Player(PlayerId(2))).unwrap()
                ),
                MagicOutcome::Committed(_)
            ));
        } else if spell == "Generic Free Kicker" {
            let MagicOutcome::SuspendedPayment(payment) = outcome else {
                panic!("payment phase: {outcome:?}");
            };
            roundtrip_draw_phase(&engine);
            assert!(matches!(
                submit(
                    &mut engine,
                    payment.player,
                    3,
                    MagicCommand::ChoosePayment {
                        decision_id: payment.id,
                        decision_revision: payment.expected_revision,
                        choice: ManaPaymentChoice::auto_pay()
                    }
                ),
                MagicOutcome::Committed(_)
            ));
        } else {
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "free creature: {outcome:?}"
            );
        }
        assert_eq!(view_for(&engine, PlayerId(1)).view().stack.len(), 1);
    }
}

fn roundtrip_draw_phase(engine: &MagicEngine) {
    use vizier_magic::{SemanticRootHypothesis, Target};
    for viewer in [PlayerId(1), PlayerId(2)] {
        let original = view_for(engine, viewer);
        let bytes = encode_player_view(&original).unwrap();
        let decoded = decode_player_view(&bytes, engine.card_pack()).unwrap();
        assert_eq!(decoded, original);
        assert_eq!(encode_player_view(&decoded).unwrap(), bytes);
        let graph = decoded.recipient().graph();
        let selected = graph.draw_cast_source.as_ref().unwrap().selected.is_some();
        if viewer == PlayerId(2) && selected {
            assert!(graph.pending_targets.is_none());
            assert!(graph.pending_payment.is_none());
            assert!(decoded.view().decision.is_none());
            assert!(decoded.view().payment.is_none());
            continue;
        }
        let mut truth = SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(viewer).unwrap(),
            ..Default::default()
        };
        for player in engine.players() {
            let (library, hand) = engine.hidden_zone_cards(player);
            truth.libraries.insert(player, library);
            truth.hands.insert(player, hand);
        }
        let rows = graph
            .battlefield
            .iter()
            .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
            .collect::<Vec<_>>();
        for snapshot in graph
            .snapshots
            .iter()
            .filter(|row| !row.representation.is_token())
        {
            if let Some(row) = rows.iter().find(|row| {
                row.owner == snapshot.owner
                    && row.representation.card_definition()
                        == snapshot.representation.card_definition()
                    && !truth.successors.values().any(|used| *used == row.handle)
            }) {
                truth.successors.insert(snapshot.handle, row.handle);
            }
        }
        let mut root = MagicEngine::from_semantic_graph(
            MatchId([99; 16]),
            [100; 32],
            engine.card_pack().clone(),
            graph,
            &truth,
        )
        .unwrap_or_else(|error| panic!("serialized draw phase {viewer:?}: {error:?}"));
        let mut meta = root.serialization_record().in_flight.unwrap().meta;
        let command = if let Some(choice) = root.pending_object_choice_decision() {
            meta.player = choice.player;
            choice.choose(choice.candidates[0]).unwrap()
        } else if let Some(targets) = root.pending_target_decision() {
            meta.player = targets.player;
            targets.choose_single(Target::Player(PlayerId(2))).unwrap()
        } else {
            let payment = root.pending_payment().unwrap();
            meta.player = payment.player;
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            }
        };
        let outcome = root.submit(meta, command);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_))
                || matches!(
                    outcome,
                    MagicOutcome::Suspended(_) | MagicOutcome::SuspendedPayment(_)
                ),
            "serialized phase reply {viewer:?}: {outcome:?}"
        );
    }
}
