use super::*;
use crate::{decode_simulation_hypothesis, encode_simulation_hypothesis};
use vizier_core::MatchId;
use vizier_magic::{
    CardPack, MagicEngine, ObservedSimulationPosition, SimulationDecklist, SimulationProfileId,
};

const PACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/analysis/printed-combat.vzc"
));

fn fixture(twin: bool) -> (CardPack, MagicEngine, Vec<SimulationDecklist>) {
    let pack = CardPack::from_artifact(PACK).unwrap();
    let forest = pack
        .id_for_oracle("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6")
        .unwrap();
    let bears = pack
        .id_for_oracle("14c8f55d-d177-4c25-a931-ebeb9e6062a0")
        .unwrap();
    let mut deck = [forest, bears].repeat(6);
    if twin {
        deck.reverse();
    }
    deck.extend(if twin {
        [bears, forest]
    } else {
        [forest, bears]
    });
    let decks = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .map(|player| SimulationDecklist {
            player,
            definitions: deck.clone(),
        })
        .collect();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([if twin { 1 } else { 2 }; 16]),
        [if twin { 3 } else { 4 }; 32],
        pack.clone(),
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        2,
    )
    .unwrap();
    (pack, engine, decks)
}

#[test]
fn simulation_wire_round_trip_preserves_native_constraints_and_hypotheses() {
    let (pack, engine, decks) = fixture(false);
    let observation = engine.observe_for_simulation(PlayerId(1)).unwrap();
    let bytes = encode_simulation_observation(&observation);
    let decoded = decode_simulation_observation(&bytes).unwrap();
    assert_eq!(decoded, observation);
    let position = ObservedSimulationPosition::import(pack.clone(), decoded).unwrap();
    let hypothesis =
        vizier_magic::bot_search::sample_hypothesis(&pack, &observation, &decks, [7; 32], 1)
            .unwrap();
    let decoded =
        decode_simulation_hypothesis(&encode_simulation_hypothesis(23, &hypothesis)).unwrap();
    assert_eq!(decoded, (23, hypothesis));
    position.validate_hypothesis(&decoded.1).unwrap();
}

#[test]
fn simulation_wire_hidden_twins_have_identical_complete_envelopes() {
    let (_, left, _) = fixture(false);
    let (_, right, _) = fixture(true);
    assert_ne!(
        left.state().canonical_hash(),
        right.state().canonical_hash()
    );
    let a = encode_simulation_observation(&left.observe_for_simulation(PlayerId(1)).unwrap());
    let b = encode_simulation_observation(&right.observe_for_simulation(PlayerId(1)).unwrap());
    assert_eq!(a, b);
}

fn remembered_twin(other_card: bool) -> MagicEngine {
    use vizier_core::{ActorId, ClientCommandId};
    use vizier_magic::{
        CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome, SimulationAction,
        SimulationActionKind,
    };
    let (pack, _, decks) = fixture(false);
    let mut live = MagicEngine::new_complete_match(
        MatchId([51; 16]),
        [52; 32],
        pack,
        [
            (PlayerId(1), decks[0].definitions.clone()),
            (PlayerId(2), decks[1].definitions.clone()),
        ],
        4,
    )
    .unwrap();
    for (player, command) in [
        (PlayerId(1), MagicCommand::Mulligan),
        (PlayerId(2), MagicCommand::KeepOpeningHand),
    ] {
        let meta = MagicCommandMeta {
            match_id: live.match_id(),
            command_id: ClientCommandId(100 + u64::from(player.0)),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: live.state().revision(),
            origin: CommandOrigin::Player,
        };
        assert!(matches!(
            live.submit(meta, command),
            MagicOutcome::Committed(_)
        ));
    }
    let root = live.simulation_root(PlayerId(1)).unwrap();
    let hand = root
        .observation()
        .zones
        .iter()
        .find(|zone| {
            zone.kind == vizier_magic::state::ZoneKind::Hand && zone.owner == Some(PlayerId(1))
        })
        .unwrap();
    let card = if other_card {
        hand.known
            .iter()
            .find(|card| card.definition != hand.known[0].definition)
            .unwrap()
    } else {
        &hand.known[0]
    };
    let action = SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::SelectCards(vec![card.handle]),
    };
    let (meta, command) = root
        .prepare_dispatch(&live, &action, (ActorId(1), ClientCommandId(200)))
        .unwrap();
    assert!(matches!(
        live.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    let root = live.simulation_root(PlayerId(1)).unwrap();
    let action = SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::Keep,
    };
    let (meta, command) = root
        .prepare_dispatch(&live, &action, (ActorId(1), ClientCommandId(201)))
        .unwrap();
    assert!(matches!(
        live.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    live
}

#[test]
fn remembered_opponent_cards_never_enter_the_other_players_wire_envelope() {
    let left = remembered_twin(false);
    let right = remembered_twin(true);
    let own = |live: &MagicEngine| {
        live.observe_for_simulation(PlayerId(1))
            .unwrap()
            .zones
            .into_iter()
            .find(|zone| {
                zone.kind == vizier_magic::state::ZoneKind::Library
                    && zone.owner == Some(PlayerId(1))
            })
            .unwrap()
            .known
    };
    assert_ne!(own(&left)[0].definition, own(&right)[0].definition);
    let a = left.observe_for_simulation(PlayerId(2)).unwrap();
    let b = right.observe_for_simulation(PlayerId(2)).unwrap();
    assert_eq!(a.memory_basis, SimulationMemoryBasis::StandardMulliganOnly);
    assert_eq!(a.players[0].opening_hand.bottom_count(), 1);
    assert_eq!(
        encode_simulation_observation(&a),
        encode_simulation_observation(&b)
    );
}

#[test]
fn simulation_wire_preserves_opening_rounds_and_bounds_recipient_bottom_choices() {
    use vizier_magic::{
        SimulationOpeningBottom,
        state::{OpeningHandState, OpeningHandStatus},
    };
    let (_, engine, _) = fixture(false);
    let mut observation = engine.observe_for_simulation(PlayerId(1)).unwrap();
    for status in [
        OpeningHandStatus::Deciding,
        OpeningHandStatus::Kept,
        OpeningHandStatus::MulliganDeclared,
        OpeningHandStatus::Bottoming,
        OpeningHandStatus::PregameFinished,
    ] {
        for player in &mut observation.players {
            player.opening_hand = OpeningHandState {
                starting_size: 7,
                free_mulligans: 0,
                mulligans_taken: 2,
                status,
            };
        }
        observation.opening_bottom = Some(SimulationOpeningBottom {
            begins_on_battlefield: false,
            player: PlayerId(1),
            count: 2,
            candidates: vec![
                AnalysisHandle(101),
                AnalysisHandle(102),
                AnalysisHandle(103),
            ],
        });
        let bytes = encode_simulation_observation(&observation);
        assert_eq!(decode_simulation_observation(&bytes).unwrap(), observation);
    }
    let base =
        wire::SimulationObservation::decode(encode_simulation_observation(&observation).as_slice())
            .unwrap();
    for edit in [
        |v: &mut wire::SimulationObservation| v.players.clear(),
        |v: &mut wire::SimulationObservation| v.players[0].opening_hand = None,
        |v: &mut wire::SimulationObservation| {
            v.players[0].opening_hand.as_mut().unwrap().status = 99;
        },
        |v: &mut wire::SimulationObservation| {
            v.players[0].opening_hand.as_mut().unwrap().starting_size = 4097;
        },
        |v: &mut wire::SimulationObservation| v.opening_bottom.as_mut().unwrap().player = 0,
        |v: &mut wire::SimulationObservation| v.opening_bottom.as_mut().unwrap().count = 4,
        |v: &mut wire::SimulationObservation| v.opening_bottom.as_mut().unwrap().candidates.push(0),
        |v: &mut wire::SimulationObservation| {
            v.opening_bottom
                .as_mut()
                .unwrap()
                .candidates
                .resize(4097, 1);
        },
        |v: &mut wire::SimulationObservation| v.memory_basis = 0,
        |v: &mut wire::SimulationObservation| v.memory_basis = 99,
        |v: &mut wire::SimulationObservation| v.schema_version = 5,
    ] {
        let mut invalid = base.clone();
        edit(&mut invalid);
        assert!(decode_simulation_observation(&invalid.encode_to_vec()).is_err());
    }
}

#[test]
fn simulation_wire_preserves_known_positions_incomplete_admission_and_mana() {
    let (_, engine, _) = fixture(false);
    let mut observation = engine.observe_for_simulation(PlayerId(1)).unwrap();
    observation.players[0].floating_mana = [1, 2, 3, 4, 5, 6];
    observation.knowledge = SimulationKnowledgeAdmission::UnsupportedPositionTracking;
    // Exercise every codec field; admission of this synthetic combination is
    // intentionally a separate native-engine responsibility.
    observation.combat = Some(SimulationCombat {
        damage_pending: true,
        assigned_damage: vec![vizier_magic::SimulationDamage {
            source: AnalysisHandle(101),
            target: vizier_magic::SimulationTarget::Card(AnalysisHandle(102)),
            amount: 1,
        }],
        stage: vizier_magic::state::CombatStage::BlockersDeclared,
        attackers: vec![SimulationAttacker {
            attacker: AnalysisHandle(101),
            defender: PlayerId(2),
            block_status: SimulationBlockStatus::Blocked,
        }],
        blockers: vec![(AnalysisHandle(102), AnalysisHandle(101))],
    });
    let zone = observation
        .zones
        .iter_mut()
        .find(|zone| !zone.known.is_empty())
        .unwrap();
    zone.positions.push(SimulationKnownPosition {
        index: 1,
        card: zone.known[0].handle,
    });
    let bytes = encode_simulation_observation(&observation);
    assert_eq!(decode_simulation_observation(&bytes).unwrap(), observation);
    observation.knowledge = SimulationKnowledgeAdmission::UnsupportedKnowledgeLifetime;
    observation.stack.push(vizier_magic::SimulationStackEntry {
        handle: AnalysisHandle(103),
        controller: PlayerId(2),
        kind: vizier_magic::SimulationStackKind::Spell {
            card: AnalysisHandle(103),
            targets: Vec::new(),
        },
    });
    assert_eq!(
        decode_simulation_observation(&encode_simulation_observation(&observation)).unwrap(),
        observation
    );
}

#[test]
fn simulation_wire_rejects_unknown_tags_versions_hashes_and_wrong_mana_width() {
    let (_, engine, _) = fixture(false);
    let bytes = encode_simulation_observation(&engine.observe_for_simulation(PlayerId(1)).unwrap());
    let original = wire::SimulationObservation::decode(bytes.as_slice()).unwrap();
    let mut malformed = original.clone();
    malformed.schema_version = 2;
    assert!(decode_simulation_observation(&malformed.encode_to_vec()).is_err());
    malformed = original.clone();
    malformed.knowledge = 0;
    assert!(decode_simulation_observation(&malformed.encode_to_vec()).is_err());
    malformed = original.clone();
    malformed.profile = 999;
    assert!(decode_simulation_observation(&malformed.encode_to_vec()).is_err());
    malformed = original.clone();
    malformed.cardpack_hash.pop();
    assert!(decode_simulation_observation(&malformed.encode_to_vec()).is_err());
    malformed = original.clone();
    malformed.players[0].floating_mana.pop();
    assert!(decode_simulation_observation(&malformed.encode_to_vec()).is_err());
    malformed = original;
    malformed.timing.as_mut().unwrap().phase = 999;
    assert!(decode_simulation_observation(&malformed.encode_to_vec()).is_err());
}

#[test]
fn simulation_wire_limits_encoded_bytes_and_count_only_allocations() {
    let oversized = vec![0; super::super::MAXIMUM_ANALYSIS_OBSERVATION_BYTES + 1];
    assert!(decode_simulation_observation(&oversized).is_err());
    assert!(decode_simulation_hypothesis(&oversized).is_err());
    let (_, engine, _) = fixture(false);
    let bytes = encode_simulation_observation(&engine.observe_for_simulation(PlayerId(1)).unwrap());
    let mut value = wire::SimulationObservation::decode(bytes.as_slice()).unwrap();
    value.zones[0].count = u32::MAX;
    assert!(decode_simulation_observation(&value.encode_to_vec()).is_err());
    value.zones[0].count = 0;
    value.zones[0].known = vec![facts::KnownCard::default()];
    assert!(decode_simulation_observation(&value.encode_to_vec()).is_err());
}

#[test]
fn simulation_hypotheses_require_explicit_identity_epoch_and_independent_seed() {
    let (pack, engine, decks) = fixture(false);
    let observation = engine.observe_for_simulation(PlayerId(1)).unwrap();
    let hypothesis =
        vizier_magic::bot_search::sample_hypothesis(&pack, &observation, &decks, [7; 32], 1)
            .unwrap();
    assert!(decode_simulation_hypothesis(&encode_simulation_hypothesis(0, &hypothesis)).is_err());
    let bytes = encode_simulation_hypothesis(1, &hypothesis);
    let mut value = wire::SimulationHypothesis::decode(bytes.as_slice()).unwrap();
    value.independent_seed.pop();
    assert!(decode_simulation_hypothesis(&value.encode_to_vec()).is_err());
    value.independent_seed.push(0);
    value.id = 0;
    assert!(decode_simulation_hypothesis(&value.encode_to_vec()).is_err());
}

#[test]
fn simulation_wire_preserves_empty_and_selected_pending_payments() {
    let (_, engine, _) = fixture(false);
    let mut observation = engine.observe_for_simulation(PlayerId(1)).unwrap();
    observation.payment = Some(SimulationPayment {
        player: PlayerId(1),
        announcement: vizier_magic::SimulationAnnouncement::Spell {
            card: AnalysisHandle(10),
        },
        targets: Vec::new(),
        selected: Vec::new(),
        floating: Vec::new(),
    });
    assert_eq!(
        decode_simulation_observation(&encode_simulation_observation(&observation)).unwrap(),
        observation
    );
    observation.payment.as_mut().unwrap().selected = vec![
        SimulationManaActivation {
            source: AnalysisHandle(11),
            ordinal: 0,
            mana: None,
            sacrifice: None,
            counters_removed: None,
        },
        SimulationManaActivation {
            source: AnalysisHandle(12),
            ordinal: 1,
            mana: Some(vizier_magic::state::ManaKind::Green.into()),
            sacrifice: None,
            counters_removed: None,
        },
    ];
    assert_eq!(
        decode_simulation_observation(&encode_simulation_observation(&observation)).unwrap(),
        observation
    );
    observation.payment.as_mut().unwrap().selected.reverse();
    assert_eq!(
        decode_simulation_observation(&encode_simulation_observation(&observation)).unwrap(),
        observation
    );
}

#[test]
fn simulation_wire_preserves_known_and_hypothesized_mana_order() {
    use vizier_magic::state::ManaKind::{Blue, White};
    let (pack, engine, decks) = fixture(false);
    let mut observation = engine.observe_for_simulation(PlayerId(1)).unwrap();
    let mut hypothesis =
        vizier_magic::bot_search::sample_hypothesis(&pack, &observation, &decks, [9; 32], 1)
            .unwrap();
    observation.players[0].floating_mana = [1, 1, 0, 0, 0, 0];
    observation.players[0].known_mana_order = Some(vec![Blue, White]);
    assert!(observation.players[1].known_mana_order.is_none());
    let first = encode_simulation_observation(&observation);
    assert_eq!(decode_simulation_observation(&first).unwrap(), observation);
    observation.players[0]
        .known_mana_order
        .as_mut()
        .unwrap()
        .reverse();
    assert_ne!(encode_simulation_observation(&observation), first);
    assert_eq!(
        decode_simulation_observation(&encode_simulation_observation(&observation)).unwrap(),
        observation
    );
    hypothesis.mana_pools[0].order = vec![White, Blue];
    hypothesis.mana_pools[1].order = vec![Blue, White];
    let encoded = encode_simulation_hypothesis(1, &hypothesis);
    assert_eq!(
        decode_simulation_hypothesis(&encoded).unwrap(),
        (1, hypothesis)
    );
}

#[test]
fn simulation_wire_bounds_mana_order_and_rejects_unknown_kinds() {
    let (pack, engine, decks) = fixture(false);
    let observation = engine.observe_for_simulation(PlayerId(1)).unwrap();
    let encoded = encode_simulation_observation(&observation);
    let mut malformed = wire::SimulationObservation::decode(encoded.as_slice()).unwrap();
    malformed.players[0].known_mana_order = Some(wire::ManaOrder { kinds: vec![999] });
    assert!(decode_simulation_observation(&malformed.encode_to_vec()).is_err());
    malformed.players[0]
        .known_mana_order
        .as_mut()
        .unwrap()
        .kinds = vec![1; vizier_magic::MAX_SIMULATION_MANA_UNITS + 1];
    assert!(decode_simulation_observation(&malformed.encode_to_vec()).is_err());
    let hypothesis =
        vizier_magic::bot_search::sample_hypothesis(&pack, &observation, &decks, [9; 32], 1)
            .unwrap();
    let encoded = encode_simulation_hypothesis(1, &hypothesis);
    let original = wire::SimulationHypothesis::decode(encoded.as_slice()).unwrap();
    for invalid in [
        wire::ManaOrder { kinds: vec![999] },
        wire::ManaOrder {
            kinds: vec![1; vizier_magic::MAX_SIMULATION_MANA_UNITS + 1],
        },
    ] {
        let mut malformed = original.clone();
        malformed.mana_pools[0].order = Some(invalid);
        assert!(decode_simulation_hypothesis(&malformed.encode_to_vec()).is_err());
    }
    let mut malformed = original.clone();
    malformed.mana_pools[0].order = None;
    assert!(decode_simulation_hypothesis(&malformed.encode_to_vec()).is_err());
    malformed = original;
    malformed.mana_pools.pop();
    assert!(decode_simulation_hypothesis(&malformed.encode_to_vec()).is_err());
}

#[test]
fn simulation_wire_rejects_v3_even_when_other_fields_are_identical() {
    use vizier_protocol::vizier::analysis::v3 as old;
    let (pack, engine, decks) = fixture(false);
    let observation = engine.observe_for_simulation(PlayerId(1)).unwrap();
    let bytes = encode_simulation_observation(&observation);
    let mut legacy = old::SimulationObservation::decode(bytes.as_slice()).unwrap();
    legacy.schema_version = 3;
    assert!(matches!(
        decode_simulation_observation(&legacy.encode_to_vec()),
        Err(WireError {
            kind: WireErrorKind::UnsupportedVersion,
            ..
        })
    ));
    let hypothesis =
        vizier_magic::bot_search::sample_hypothesis(&pack, &observation, &decks, [7; 32], 1)
            .unwrap();
    let bytes = encode_simulation_hypothesis(1, &hypothesis);
    let mut legacy = old::SimulationHypothesis::decode(bytes.as_slice()).unwrap();
    legacy.schema_version = 3;
    assert!(decode_simulation_hypothesis(&legacy.encode_to_vec()).is_err());
}

#[test]
fn simulation_wire_bounds_payment_sources_and_checks_mana_tags() {
    let (_, engine, _) = fixture(false);
    let bytes = encode_simulation_observation(&engine.observe_for_simulation(PlayerId(1)).unwrap());
    let mut value = wire::SimulationObservation::decode(bytes.as_slice()).unwrap();
    value.payment = Some(wire::SimulationPayment {
        player: 1,
        announcement: Some(wire::SimulationAnnouncement {
            kind: Some(wire::simulation_announcement::Kind::Spell(10)),
        }),
        targets: Vec::new(),
        selected: vec![wire::ManaAction {
            source: 11,
            ordinal: 0,
            mana: None,
            triggered_mana: None,
            sacrifice: None,
            counters_removed: None,
            mana_combination: None,
        }],
        floating: Vec::new(),
    });
    for edit in [
        |payment: &mut wire::SimulationPayment| payment.player = 0,
        |payment: &mut wire::SimulationPayment| payment.announcement = None,
        |payment: &mut wire::SimulationPayment| payment.selected[0].source = 0,
        |payment: &mut wire::SimulationPayment| payment.selected[0].mana = Some(999),
        |payment: &mut wire::SimulationPayment| {
            payment.selected.resize(
                MAX_COMBAT_ANALYSIS_PERMANENTS + 1,
                wire::ManaAction {
                    source: 11,
                    ordinal: 0,
                    mana: None,
                    triggered_mana: None,
                    sacrifice: None,
                    counters_removed: None,
                    mana_combination: None,
                },
            );
        },
    ] {
        let mut invalid = value.clone();
        edit(invalid.payment.as_mut().unwrap());
        assert!(decode_simulation_observation(&invalid.encode_to_vec()).is_err());
    }
}

#[test]
fn simulation_v5_round_trips_declared_inventories_and_cleanup_choice() {
    let (_, engine, decks) = fixture(false);
    let mut observation = engine.observe_for_simulation(PlayerId(1)).unwrap();
    observation.profile = SimulationProfileId::DeclaredPrintedCombatV1;
    observation.declared_decks = decks.clone();
    observation.cleanup = Some(SimulationCleanupDiscard {
        player: PlayerId(1),
        minimum: 1,
        maximum: 1,
        candidates: vec![AnalysisHandle(10), AnalysisHandle(11)],
    });
    // Codec coverage; this synthetic combination is not a native admitted root.
    assert_eq!(
        decode_simulation_observation(&encode_simulation_observation(&observation)).unwrap(),
        observation
    );
    let bytes = crate::encode_simulation_decklists(&decks);
    assert_eq!(crate::decode_simulation_decklists(&bytes).unwrap(), decks);
    let mut old = vizier_protocol::vizier::analysis::v4::SimulationObservation::decode(
        encode_simulation_observation(&observation).as_slice(),
    )
    .unwrap();
    old.schema_version = 4;
    assert!(matches!(
        decode_simulation_observation(&old.encode_to_vec()),
        Err(WireError {
            kind: WireErrorKind::UnsupportedVersion,
            ..
        })
    ));
}

#[test]
fn simulation_v5_rejects_invalid_cleanup_and_oversized_observed_inventories() {
    let (_, engine, _) = fixture(false);
    let bytes = encode_simulation_observation(&engine.observe_for_simulation(PlayerId(1)).unwrap());
    let mut base = wire::SimulationObservation::decode(bytes.as_slice()).unwrap();
    base.cleanup = Some(wire::CleanupDiscard {
        player: 1,
        minimum: 1,
        maximum: 1,
        candidates: vec![10, 11],
    });
    for edit in [
        |v: &mut wire::SimulationObservation| v.cleanup.as_mut().unwrap().player = 0,
        |v: &mut wire::SimulationObservation| v.cleanup.as_mut().unwrap().minimum = 2,
        |v: &mut wire::SimulationObservation| v.cleanup.as_mut().unwrap().candidates[0] = 0,
        |v: &mut wire::SimulationObservation| v.cleanup.as_mut().unwrap().maximum = u32::MAX,
        |v: &mut wire::SimulationObservation| {
            v.cleanup
                .as_mut()
                .unwrap()
                .candidates
                .resize(MAX_COMBAT_ANALYSIS_CARDS + 1, 10);
        },
        |v: &mut wire::SimulationObservation| v.declared_decks.resize(3, wire::Decklist::default()),
        |v: &mut wire::SimulationObservation| {
            v.declared_decks = vec![wire::Decklist {
                player: 1,
                definitions: vec![0; MAX_COMBAT_ANALYSIS_CARDS + 1],
            }];
        },
    ] {
        let mut invalid = base.clone();
        edit(&mut invalid);
        assert!(decode_simulation_observation(&invalid.encode_to_vec()).is_err());
    }
}

#[test]
fn declared_export_requests_reject_bad_versions_counts_and_owners() {
    let (_, _, decks) = fixture(false);
    let base =
        wire::DeclaredDecks::decode(crate::encode_simulation_decklists(&decks).as_slice()).unwrap();
    for edit in [
        |v: &mut wire::DeclaredDecks| v.schema_version = 4,
        |v: &mut wire::DeclaredDecks| v.decks.clear(),
        |v: &mut wire::DeclaredDecks| v.decks[0].player = 0,
        |v: &mut wire::DeclaredDecks| v.decks[1].player = v.decks[0].player,
        |v: &mut wire::DeclaredDecks| {
            v.decks[0]
                .definitions
                .resize(MAX_COMBAT_ANALYSIS_CARDS + 1, 0);
        },
    ] {
        let mut invalid = base.clone();
        edit(&mut invalid);
        assert!(crate::decode_simulation_decklists(&invalid.encode_to_vec()).is_err());
    }
}

#[path = "analysis_abilities_tests.rs"]
mod abilities;

#[path = "analysis_spells_tests.rs"]
mod spells;

#[test]
fn mana_replacement_payment_preserves_counter_costs_and_rejects_foreign_fields() {
    use crate::state::{ManaKind, ManaPick};
    use crate::wire::analysis_action;
    use vizier_protocol::vizier::mtg::v2::ManaTriggeredSelections;
    use wire::simulation_action::Kind;

    let mana = Some(ManaPick::Replacement {
        kind: ManaKind::Green,
        amount_index: 2,
    });
    let payment = SimulationPayment {
        player: PlayerId(1),
        announcement: vizier_magic::SimulationAnnouncement::Spell {
            card: AnalysisHandle(7),
        },
        targets: Vec::new(),
        selected: vec![
            SimulationManaActivation {
                source: AnalysisHandle(3),
                ordinal: 1,
                mana,
                sacrifice: None,
                counters_removed: None,
            },
            SimulationManaActivation {
                source: AnalysisHandle(4),
                ordinal: 0,
                mana: None,
                sacrifice: None,
                counters_removed: Some(2),
            },
        ],
        floating: Vec::new(),
    };
    let mut encoded = encode_payment(&payment);
    assert_eq!(decode_payment(encoded.clone()).unwrap(), payment);
    encoded.selected[0].triggered_mana = Some(ManaTriggeredSelections::default());
    assert!(decode_payment(encoded).is_err());

    let decode = |kind| {
        analysis_action::decode(wire::SimulationAction {
            player: 1,
            kind: Some(kind),
        })
    };
    let mut row = encode_payment(&payment).selected.remove(0);
    for valid in [
        Kind::PaySource(row.clone()),
        Kind::ActivateMana(row.clone()),
        Kind::ChooseManaAbility(row.clone()),
    ] {
        let decoded = decode(valid.clone()).unwrap();
        assert_eq!(analysis_action::encode(&decoded).kind, Some(valid));
    }
    row.triggered_mana = Some(ManaTriggeredSelections::default());
    assert!(decode(Kind::ChooseManaAbility(row.clone())).is_err());
    row.triggered_mana = None;
    for (counters_removed, sacrifice) in [(Some(1), None), (None, Some(5))] {
        row.counters_removed = counters_removed;
        row.sacrifice = sacrifice;
        assert!(decode(Kind::ChooseManaAbility(row.clone())).is_err());
        assert!(decode(Kind::ActivateMana(row.clone())).is_err());
    }
}
