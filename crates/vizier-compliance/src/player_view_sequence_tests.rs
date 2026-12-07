//! Current sequence stages must rebuild without replaying committed prefixes.
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::state::{MagicEventKind, VariableId};
use vizier_magic::{
    AbilityActivation, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine,
    ManaPaymentChoice, PaymentSelection, SemanticReferenceGraph, SemanticRootHypothesis,
    SimulationError,
};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

const HEX: &str = include_str!("../../../compliance/cases/sets/ICE/lim-dul-s-hex.mtg");
const LIBRARIAN: &str = include_str!("testdata/orcish-librarian-probe.mtg");

#[test]
fn payment_and_random_exile_sequences_agree_through_player_view() {
    crate::commander_modes_tests::commander_modes_cover_control_and_cast_time_choices();
    crate::player_view_bolster_tests::assert_bolster_contract();
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("sets/ICE/lim-dul-s-hex", 0),
        ("sets/ICE/orcish-librarian", 0),
    ]);
}

pub(super) fn ready(source: &str) -> crate::BuiltFixture {
    // Share immutable Oracle preparation and admission, not fixtures, game
    // states, local overlays or failed initialization.
    static COMPILER: std::sync::OnceLock<crate::CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        crate::CasePackCompiler::for_named_cards(&[
            "Lim-Dûl's Hex",
            "Orcish Librarian",
            "Icy Prison",
            "Cleansing",
            "Fasting",
            "Dingus Egg",
            "Stone Rain",
            "Rebirth",
            "Balance",
            "Pox",
            "Mind Bomb",
            "Library of Leng",
            "Revelation",
            "Grizzly Bears",
            "Immolating Souleater",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .expect("small production compiler")
    });
    let parsed = crate::parse_input(source, "sequence.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    crate::build_fixture(&input, pack).unwrap()
}

pub(super) fn pass(engine: &mut MagicEngine) {
    let viewer = engine.players()[0];
    let player = crate::fixture_projection::rules_view(engine, viewer)
        .priority
        .holder
        .expect("priority before sequence");
    submit(engine, player, MagicCommand::PassPriority);
}

fn payment_prefixes() -> Vec<MagicEngine> {
    let mut fixture = ready(HEX);
    for _ in 0..32 {
        if fixture.engine.pending_payment().is_some() {
            break;
        }
        pass(&mut fixture.engine);
    }
    let mut prefixes = Vec::new();
    for name in ["A", "B", "C"] {
        assert_eq!(
            fixture.engine.pending_payment().unwrap().player,
            fixture.players[name]
        );
        prefixes.push(checkpoint(&fixture.engine));
        payment(&mut fixture.engine, name != "A");
    }
    assert!(fixture.engine.pending_payment().is_none());
    prefixes
}

fn exile_prefixes(source: &str) -> Vec<MagicEngine> {
    let mut fixture = ready(source);
    submit(
        &mut fixture.engine,
        fixture.players["A"],
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: fixture.objects["librarian"],
                ability_ordinal: 0,
            },
        },
    );
    let pending = fixture.engine.pending_payment().unwrap();
    // Fixture setup spends its single red pool unit explicitly. Privacy and
    // sequence checks must not enumerate or rank alternative mana orders.
    submit(
        &mut fixture.engine,
        pending.player,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                floating: vec![0],
                ..Default::default()
            }),
        },
    );
    for _ in 0..32 {
        if fixture.engine.pending_object_choice_decision().is_some() {
            break;
        }
        pass(&mut fixture.engine);
    }
    let mut prefixes = Vec::new();
    for remaining in (1..=4).rev() {
        assert_eq!(
            fixture
                .engine
                .pending_object_choice_decision()
                .unwrap()
                .candidates
                .len(),
            remaining
        );
        prefixes.push(checkpoint(&fixture.engine));
        next_card(&mut fixture.engine, 0);
    }
    assert!(fixture.engine.pending_object_choice_decision().is_none());
    prefixes
}

pub(super) fn truth(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> SemanticRootHypothesis {
    let mut hypothesis = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(graph.viewer).unwrap(),
        ..Default::default()
    };
    for player in engine.players() {
        let (library, hand) = engine.hidden_zone_cards(player);
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(
            player,
            if player == graph.viewer {
                graph
                    .recipient_hand
                    .iter()
                    .map(|card| card.definition)
                    .collect()
            } else {
                hand
            },
        );
    }
    // In the draw-trigger fixture, a foreign hand has exactly one drawn card.
    // This link is an explicit root hypothesis, never an exported identity.
    for fact in &graph.rules_history {
        if let vizier_magic::state::HistoryFactKind::Drew {
            player,
            card: None,
            ordinal,
        } = fact.kind
            && player != graph.viewer
            && hypothesis
                .hands
                .get(&player)
                .is_some_and(|hand| hand.len() == 1)
        {
            hypothesis
                .drawn_hand_slots
                .entry(player)
                .or_default()
                .insert(ordinal, 0);
        }
    }
    // These fixtures have a unique public successor for each retained card.
    // Assign it explicitly in the root hypothesis; a definition match never
    // grants the recipient an otherwise concealed successor identity.
    for snapshot in &graph.snapshots {
        if !matches!(
            snapshot.incarnation,
            vizier_magic::SemanticIncarnation::Departed(_)
        ) || snapshot.representation.is_token()
        {
            continue;
        }
        let witnesses = graph
            .zones
            .iter()
            .filter(|zone| {
                graph.locations.regions.iter().any(|region| {
                    region.handle == zone.location.region
                        && matches!(
                            region.configuration.kind,
                            vizier_magic::state::ZoneKind::Graveyard
                                | vizier_magic::state::ZoneKind::Exile
                        )
                })
            })
            .flat_map(|zone| &zone.cards)
            .filter(|row| {
                row.owner == snapshot.owner
                    && row.representation.card_definition()
                        == snapshot.representation.card_definition()
            })
            .collect::<Vec<_>>();
        assert_eq!(witnesses.len(), 1, "explicit public successor hypothesis");
        hypothesis
            .successors
            .insert(snapshot.handle, witnesses[0].handle);
    }
    hypothesis
}

pub(super) fn rebuild(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> Result<MagicEngine, SimulationError> {
    let decoded =
        decode_reference_graph(&encode_reference_graph(graph).unwrap(), engine.card_pack())
            .unwrap();
    assert_eq!(&decoded, graph);
    MagicEngine::from_semantic_graph(
        MatchId([247; 16]),
        [247; 32],
        engine.card_pack().clone(),
        &decoded,
        &truth(engine, graph),
    )
}

pub(super) fn checkpoint(engine: &MagicEngine) -> MagicEngine {
    let restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .expect("native sequence checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    restored
}

pub(super) fn submit(engine: &mut MagicEngine, player: PlayerId, command: MagicCommand) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: engine.pending_command_id().unwrap_or_else(|| {
            ClientCommandId(engine.state().revision().0.checked_add(500).unwrap())
        }),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    let description = format!("{command:?}");
    vizier_magic::fault_capture::arm();
    let outcome = engine.submit(meta, command);
    let notes = vizier_magic::fault_capture::notes();
    vizier_magic::fault_capture::disarm();
    assert!(
        matches!(
            outcome,
            vizier_magic::MagicOutcome::Committed(_)
                | vizier_magic::MagicOutcome::SuspendedPayment(_)
                | vizier_magic::MagicOutcome::SuspendedObjectChoice(_)
                | vizier_magic::MagicOutcome::SuspendedObjectGroup(_)
                | vizier_magic::MagicOutcome::SuspendedDiscardPlacement(_)
                | vizier_magic::MagicOutcome::SuspendedValueChoice(_)
                | vizier_magic::MagicOutcome::SuspendedVariables(_)
                | vizier_magic::MagicOutcome::SuspendedReplacement(_)
                | vizier_magic::MagicOutcome::Suspended(_)
        ),
        "sequence answer: {outcome:?}; player {player:?}; command {description}; notes {notes:?}"
    );
}

pub(super) fn payment(engine: &mut MagicEngine, paid: bool) {
    let pending = engine.pending_payment().unwrap();
    submit(
        engine,
        pending.player,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: if paid {
                ManaPaymentChoice::auto_pay()
            } else {
                ManaPaymentChoice::Cancel
            },
        },
    );
}

#[test]
fn each_player_payment_rebuilds_every_payer_and_rejects_forged_sequence_indices() {
    crate::player_view_escalate_tests::selected_costs_and_modes_survive_independent_recipient_roots(
    );
    crate::chosen_color_mana_foundation_tests::entry_choice_and_mana_boundaries_rebuild_for_both_recipients();
    crate::player_view_squad_tests::mana_elections_and_entry_copies_survive_independent_roots();
    let pending = payment_prefixes();
    assert_eq!(pending.len(), 3);
    for (index, engine) in pending.into_iter().enumerate() {
        let player = engine.pending_payment().unwrap().player;
        assert_eq!(player, PlayerId(u32::try_from(index).unwrap() + 1));
        let graph = engine
            .semantic_reference_graph(player)
            .expect("payment graph");
        let restored = checkpoint(&engine);
        let root = rebuild(&engine, &graph).expect("independent payer root");
        for paid in [false, true] {
            let mut native = checkpoint(&engine);
            let mut from_checkpoint = checkpoint(&restored);
            let mut rebuilt = checkpoint(&root);
            for position in [&mut native, &mut from_checkpoint, &mut rebuilt] {
                payment(position, paid);
            }
            for viewer in engine.players() {
                let expected = native.semantic_reference_graph(viewer).unwrap();
                assert_eq!(
                    from_checkpoint.semantic_reference_graph(viewer).unwrap(),
                    expected
                );
                assert_eq!(rebuilt.semantic_reference_graph(viewer).unwrap(), expected);
            }
        }
        for value in (-1..=3)
            .chain([100])
            .filter(|value| *value != i64::try_from(index).unwrap())
        {
            let mut forged = graph.clone();
            forged
                .pending_payment
                .as_mut()
                .unwrap()
                .announcement
                .choices
                .as_mut()
                .unwrap()
                .variables = vec![(VariableId(0), value.into())];
            assert!(rebuild(&engine, &forged).is_err());
        }
        let mut forged = graph.clone();
        forged
            .pending_payment
            .as_mut()
            .unwrap()
            .announcement
            .choices
            .as_mut()
            .unwrap()
            .variables
            .push((VariableId(1), 0.into()));
        assert!(rebuild(&engine, &forged).is_err());
    }
}

fn next_card(engine: &mut MagicEngine, ordinal: usize) {
    let pending = engine.pending_object_choice_decision().unwrap();
    let object = pending.candidates[ordinal];
    submit(
        engine,
        pending.player,
        MagicCommand::ChooseObject {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            object,
        },
    );
}

#[test]
fn random_exile_order_rebuilds_each_prefix_without_repeating_rng_or_exile() {
    crate::player_view_squad_tests::exile_elections_and_committed_costs_survive_independent_roots();
    crate::content::bolster_oracle_tests::compare_exemplars();
    crate::player_view_bolster_tests::choice_rebuilds_without_repeating_life_gain();
    let pending = exile_prefixes(LIBRARIAN);
    assert_eq!(pending.len(), 4);
    for (index, engine) in pending.into_iter().enumerate() {
        let graph = engine
            .semantic_reference_graph(PlayerId(1))
            .expect("surviving inspection graph");
        let choice = graph.pending_object_choice.as_ref().unwrap();
        assert_eq!(choice.candidates.len(), 4 - index);
        assert_eq!(choice.chosen.len(), index);
        assert_eq!(choice.ordered_inspection.len(), 4);
        assert_eq!(choice.inspected.len(), 4);
        assert!(
            graph.visible_library.is_empty(),
            "inspection rows are already bound"
        );
        let root = rebuild(&engine, &graph).expect("independent post-exile root");
        checkpoint(&engine);
        for first in 0..choice.candidates.len() {
            let mut native = checkpoint(&engine);
            let mut rebuilt = checkpoint(&root);
            for position in [&mut native, &mut rebuilt] {
                next_card(position, first);
                while position.pending_object_choice_decision().is_some() {
                    next_card(position, 0);
                }
            }
            for viewer in engine.players() {
                assert_eq!(
                    rebuilt.semantic_reference_graph(viewer).unwrap(),
                    native.semantic_reference_graph(viewer).unwrap()
                );
            }
            assert!(
                !rebuilt
                    .batches()
                    .iter()
                    .flat_map(|batch| &batch.events)
                    .any(|event| matches!(event.kind, MagicEventKind::RegionRandomSelection(_))),
                "already committed random selection must not repeat"
            );
        }
        let corruptions: [fn(&mut SemanticReferenceGraph); 4] = [
            |g| {
                g.pending_object_choice.as_mut().unwrap().candidates.pop();
            },
            |g| {
                let c = g.pending_object_choice.as_mut().unwrap();
                c.chosen.extend([c.candidates[0], c.candidates[0]]);
            },
            |g| {
                g.pending_object_choice
                    .as_mut()
                    .unwrap()
                    .ordered_inspection
                    .reverse();
            },
            |g| {
                g.pending_object_choice
                    .as_mut()
                    .unwrap()
                    .inspected
                    .swap(0, 1);
            },
        ];
        for corrupt in corruptions {
            let mut forged = graph.clone();
            corrupt(&mut forged);
            assert!(rebuild(&engine, &forged).is_err());
        }
    }
}

#[test]
fn random_exile_inspection_hides_uninspected_library_twins() {
    crate::aura_event_root_tests::attachment_events_and_optional_hand_choices_rebuild_for_both_recipients();
    crate::player_view_conspire_tests::payment_and_copy_boundaries_rebuild_from_both_recipient_roots();
    let twins = ["Forest", "Swamp"].map(|name| {
        let source = LIBRARIAN.replace(
            "zone A.library bottom_to_top {",
            &format!(
                "zone A.library bottom_to_top {{\n    card \"{name}\" as $uninspected_bottom;"
            ),
        );
        exile_prefixes(&source).remove(0)
    });
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = twins[0].semantic_reference_graph(viewer).unwrap();
        assert_eq!(twins[1].semantic_reference_graph(viewer).unwrap(), graph);
        assert!(graph.visible_library.is_empty());
        assert_eq!(
            graph
                .pending_object_choice
                .as_ref()
                .map_or(0, |choice| choice.inspected.len()),
            if viewer == PlayerId(1) { 4 } else { 0 }
        );
        assert_eq!(
            crate::fixture_projection::rules_view(&twins[0], viewer)
                .zones
                .iter()
                .filter(|zone| zone.kind == vizier_magic::state::ZoneKind::Library)
                .map(|zone| zone.cards.len())
                .sum::<usize>(),
            if viewer == PlayerId(1) { 4 } else { 0 }
        );
    }
}
