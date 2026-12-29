//! Continue real suspended cards and both players' counters from public roots.
use super::*;
use vizier_magic_wire::AbilityActivation;

const SUSPENDED: &str = "c77b89ec-4514-4e62-a508-2012f38a3e15";

fn next_main(game: &mut MagicEngine, id: &mut u64, wanted: PlayerId) {
    for _ in 0..160 {
        let flow = game.state().active_flow_context().unwrap();
        let active = flow.flow().turn.player.active().unwrap();
        let phase = flow.flow().turn.phase;
        let step = flow.flow().turn.step;
        let priority = flow.flow().priority.clone();
        if active == wanted
            && phase == vizier_magic_wire::state::PhaseKind::PrecombatMain
            && step.is_none()
        {
            return;
        }
        match priority {
            PriorityState::Window { .. } => {
                assert!(matches!(pass(game, id), MagicOutcome::Committed(_)))
            }
            PriorityState::Unavailable => {
                let opponent = if active == A { B } else { A };
                let (player, command) = if step == Some(StepKind::DeclareAttackers) {
                    (
                        active,
                        MagicCommand::DeclareAttackers {
                            attackers: vec![],
                            defender: opponent,
                            bands: vec![],
                            attacker_defenders: vec![],
                        },
                    )
                } else if step == Some(StepKind::DeclareBlockers) {
                    (opponent, MagicCommand::DeclareBlockers { blocks: vec![] })
                } else {
                    panic!("unexpected non-priority boundary {step:?}");
                };
                assert!(matches!(
                    submit(game, id, player, command),
                    MagicOutcome::Committed(_)
                ));
            }
            PriorityState::TriggerPlacement { .. } => {
                let pending = game.pending_trigger_order_decision().unwrap();
                let player = pending.player;
                let command = pending.choose(pending.candidates.clone()).unwrap();
                assert!(matches!(
                    submit(game, id, player, command),
                    MagicOutcome::Committed(_)
                ));
            }
        }
    }
    panic!("next main phase not reached");
}

fn play_fixture_parts(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    tap_mana(game, id, player, ISLAND, 3);
    let fireplace = object_in(game, Some(player), ZoneKind::Hand, FIRE);
    let result = submit(
        game,
        id,
        player,
        MagicCommand::CastSpell { object: fireplace },
    );
    finish_payment(game, id, result);
    resolve(game, id);
    tap_mana(game, id, player, ISLAND, 2);
    let card = object_in(game, Some(player), ZoneKind::Hand, SUSPENDED);
    let definition = game.card_pack().id_for_oracle(SUSPENDED).unwrap();
    let mechanic = game
        .card_pack()
        .catalog()
        .registries
        .mechanics
        .id_for("casting.suspend")
        .unwrap();
    let ordinal = game
        .card_pack()
        .abilities(definition)
        .into_iter()
        .find(|ability| ability.mechanic == mechanic)
        .unwrap()
        .ordinal;
    let result = submit(
        game,
        id,
        player,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: card,
                ability_ordinal: ordinal,
            },
        },
    );
    finish_payment(game, id, result);
}

fn full_fixture() -> (MagicEngine, u64) {
    full_fixture_with_hidden(MOUNTAIN)
}

fn full_fixture_with_hidden(hidden: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("beetle-sources.jsonl"));
    let mut rows = vec![
        (BEETLE, A, ZoneKind::Battlefield),
        (FIRE, A, ZoneKind::Hand),
        (FIRE, B, ZoneKind::Hand),
        (SUSPENDED, A, ZoneKind::Hand),
        (SUSPENDED, B, ZoneKind::Hand),
        (hidden, B, ZoneKind::Hand),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (ISLAND, player, ZoneKind::Battlefield),
            5,
        ));
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 6));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([0x86; 16]),
        [0x86; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    play_fixture_parts(&mut game, &mut id, A);
    next_main(&mut game, &mut id, B);
    play_fixture_parts(&mut game, &mut id, B);
    next_main(&mut game, &mut id, A);
    blockers(&mut game, &mut id);
    (game, id)
}

fn counter(game: &MagicEngine, owner: PlayerId, oracle: &str) -> i64 {
    let graph = game.semantic_reference_graph(A).unwrap();
    let definition = game.card_pack().id_for_oracle(oracle).unwrap();
    let rows = graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards));
    let row = rows
        .filter(|row| {
            row.owner == owner && row.representation.card_definition() == Some(definition)
        })
        .next()
        .expect("public exact owner and object");
    row.counters
        .get(&CounterKindId(11))
        .map_or(0, |value| value.get())
}

#[test]
fn printed_time_beetle_suspended_and_opposing_counter_independent_roots() {
    let (game, _) = full_fixture();
    let before = [
        counter(&game, A, FIRE),
        counter(&game, A, SUSPENDED),
        counter(&game, B, FIRE),
        counter(&game, B, SUSPENDED),
    ];
    assert_eq!(before, [1, 3, 1, 4], "real cast, suspend and upkeep");
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "time-beetle", "both players' counters");
        for (answers, delta) in [
            ([true, true, true, true], 1),
            ([true, false, true, false], -1),
        ] {
            let mut native = game.clone();
            let mut branch = root(&game, viewer).expect("independent public combat root");
            let mut native_id = 1800;
            let mut branch_id = 1900;
            unblocked_to_choice(&mut native, &mut native_id);
            unblocked_to_choice(&mut branch, &mut branch_id);
            assert_eq!(native.state().root_instance().players[&B].life.get(), 19);
            assert_eq!(branch.state().root_instance().players[&B].life.get(), 19);
            for value in answers {
                assert!(matches!(
                    choose(&mut native, value),
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
                ));
                assert!(matches!(
                    choose(&mut branch, value),
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
                ));
            }
            assert!(
                native.pending_value_decision().is_none(),
                "only two owned objects were offered"
            );
            assert!(branch.pending_value_decision().is_none());
            assert_eq!(
                [
                    counter(&branch, A, FIRE),
                    counter(&branch, A, SUSPENDED),
                    counter(&branch, B, FIRE),
                    counter(&branch, B, SUSPENDED)
                ],
                [before[0] + delta, before[1] + delta, before[2], before[3]]
            );
            assert_eq!(
                branch.semantic_reference_graph(viewer).unwrap(),
                native.semantic_reference_graph(viewer).unwrap()
            );
        }
    }
}

#[path = "beetle_mixed.rs"]
mod mixed;
