//! Printed counter transfers through independently reconstructed resolution decisions.
use crate::common::{issued, pass, wire_pack};
use crate::knight::{object_in, root};
use vizier_content_magic::CounterKind;
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
    ViewerProjection, counter_kind_id,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SOURCE: &str = "e8fbcafd-3617-4cd7-b55d-457fb7b60162";
const BOT: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("tidus_guardian.jsonl"));
    let mut rows = vec![
        (SOURCE, A, ZoneKind::Battlefield, 0),
        (BOT, A, ZoneKind::Battlefield, 0),
        (BEAR, A, ZoneKind::Battlefield, 2),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BOT, player, ZoneKind::Library, 0), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(id, owner, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            plus_one_counters,
            tapped: false,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([72; 16]),
        [72; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..16 {
        let flow = engine.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (engine, id);
        }
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("first main phase");
}

fn amount(engine: &MagicEngine, oracle: &str, kind: CounterKind) -> i64 {
    let permanent = object_in(engine, None, ZoneKind::Battlefield, oracle);
    let flow = engine.state().active_flow_context().unwrap();
    let (_, state) = flow.objects().find(|(id, _)| *id == permanent).unwrap();
    state
        .counters
        .get(&counter_kind_id(kind))
        .map_or(0, |n| n.get())
}

fn answer(engine: &mut MagicEngine, value: DecisionValue) -> MagicOutcome {
    let pending = engine.pending_value_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (A, A));
    assert!(pending.candidates.contains(&value));
    let command = MagicCommand::ChooseValue {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        value,
    };
    let mut id = engine.pending_command_id().unwrap().0;
    issued(engine, &mut id, A, &command)
}

fn chooser_root(engine: &MagicEngine) -> MagicEngine {
    let chooser = root(engine, A).expect("chooser recovers the pending prefix");
    assert_eq!(
        chooser.pending_value_decision().unwrap().candidates,
        engine.pending_value_decision().unwrap().candidates
    );
    match root(engine, B) {
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer root: {error:?}"),
        Ok(other) => {
            if let Some(choice) = other.pending_value_decision() {
                let command = MagicCommand::ChooseValue {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    value: choice.candidates[0],
                };
                assert!(
                    other
                        .player_view_action_for_command(
                            &mut ViewerProjection::for_player_view(B, 7),
                            B,
                            &command,
                        )
                        .is_err()
                );
            }
        }
    }
    chooser
}

// Starting resolution commits its marker. The decision is on that committed
// state, while the next scalar answer can suspend without another mutation.
fn resolve_to_offer(game: &mut MagicEngine, id: &mut u64) {
    crate::knight::resolve(game, id);
    let offer = game.pending_value_decision().expect("optional trigger");
    assert_eq!((offer.player, offer.authority), (A, A));
    assert_eq!(
        offer.candidates,
        [DecisionValue::Bool(false), DecisionValue::Bool(true)]
    );
}

fn prepare(game: &mut MagicEngine, id: &mut u64) {
    use vizier_magic_wire::{Target, TargetSelection};
    // Advancing into combat commits before the trigger announces targets.
    crate::knight::resolve(game, id);
    let choice = game
        .pending_target_decision()
        .expect("combat trigger requires two targets");
    assert_eq!(choice.player, A);
    assert_eq!(choice.authority, A);
    assert_eq!(choice.groups.len(), 2);
    let groups = choice
        .groups
        .iter()
        .zip([BEAR, BOT])
        .map(|(group, oracle)| {
            let target = Target::Object(object_in(game, None, ZoneKind::Battlefield, oracle));
            assert!(group.legal_targets.contains(&target));
            TargetSelection {
                group_id: group.id,
                targets: vec![target],
                divisions: Vec::new(),
            }
        })
        .collect();
    let command = MagicCommand::ChooseTargets {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        groups,
    };
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, id, A, &command),
        MagicOutcome::Committed(_)
    ));
}

// The offer lists every permanent and player. Only the two attackers
// carry counters after the move. Resolve their IDs afresh in each root.
fn proliferate_attackers(game: &MagicEngine) -> MagicCommand {
    let offer = game.pending_proliferate_decision().expect("Cheer");
    assert_eq!((offer.player, offer.authority), (A, A));
    assert_eq!(offer.players, [A, B]);
    let permanent = |oracle| object_in(game, None, ZoneKind::Battlefield, oracle);
    let mut expected = [SOURCE, BEAR, BOT].map(permanent);
    expected.sort_unstable();
    assert_eq!(offer.candidates, expected);
    assert_eq!(amount(game, SOURCE, CounterKind::PlusOnePlusOne), 0);
    for attacker in [BEAR, BOT] {
        assert_eq!(amount(game, attacker, CounterKind::PlusOnePlusOne), 1);
    }
    let mut attackers = [BEAR, BOT].map(permanent);
    attackers.sort_unstable();
    offer.choose(attackers.to_vec(), Vec::new()).unwrap()
}

fn cheer(game: &mut MagicEngine) {
    use crate::common::region;
    let mut next = 900;
    crate::knight::resolve(game, &mut next);
    let attackers = [BEAR, BOT]
        .map(|oracle| object_in(game, None, ZoneKind::Battlefield, oracle))
        .to_vec();
    let attack = MagicCommand::DeclareAttackers {
        attackers,
        defender: B,
        attacker_defenders: Vec::new(),
        bands: Vec::new(),
    };
    assert!(matches!(
        issued(game, &mut next, A, &attack),
        MagicOutcome::Committed(_)
    ));
    crate::knight::resolve(game, &mut next);
    let block = MagicCommand::DeclareBlockers { blocks: Vec::new() };
    assert!(matches!(
        issued(game, &mut next, B, &block),
        MagicOutcome::Committed(_)
    ));
    crate::knight::resolve(game, &mut next);
    let before = region(game, A, ZoneKind::Hand).len();
    resolve_to_offer(game, &mut next);
    let mut accept = chooser_root(game);
    assert!(matches!(
        answer(game, DecisionValue::Bool(false)),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(region(game, A, ZoneKind::Hand).len(), before);
    assert!(matches!(
        answer(&mut accept, DecisionValue::Bool(true)),
        MagicOutcome::Committed(_)
    ));
    // Cheer commits the draw before asking which permanents to proliferate.
    assert_eq!(region(&accept, A, ZoneKind::Hand).len(), before + 1);
    let direct = proliferate_attackers(&accept);
    let mut resumed = root(&accept, A).expect("post-draw choice");
    match root(&accept, B) {
        Ok(other) => assert!(other.pending_proliferate_decision().is_none()),
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("proliferate observer: {error:?}"),
    }
    let command = proliferate_attackers(&resumed);
    let mut direct_id = accept.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut accept, &mut direct_id, A, &direct),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(region(&accept, A, ZoneKind::Hand).len(), before + 1);
    for attacker in [BEAR, BOT] {
        assert_eq!(amount(&accept, attacker, CounterKind::PlusOnePlusOne), 2);
    }
    let mut id = resumed.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut resumed, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    for viewer in [A, B] {
        let after = root(&resumed, viewer).expect("Cheer resolved");
        assert_eq!(region(&after, A, ZoneKind::Hand).len(), before + 1);
        assert_eq!(amount(&after, SOURCE, CounterKind::PlusOnePlusOne), 0);
        for attacker in [BEAR, BOT] {
            assert_eq!(amount(&after, attacker, CounterKind::PlusOnePlusOne), 2);
        }
    }
}

#[test]
fn tidus_guardian_moves_one_counter_from_both_roots() {
    let (mut engine, mut id) = fixture();
    for viewer in [A, B] {
        root(&engine, viewer).expect("initial root");
    }
    prepare(&mut engine, &mut id);
    for viewer in [A, B] {
        let mut game = root(&engine, viewer).expect("trigger on stack");
        let mut next = 500;
        resolve_to_offer(&mut game, &mut next);
        let mut decline = chooser_root(&game);
        assert!(matches!(
            answer(&mut decline, DecisionValue::Bool(false)),
            MagicOutcome::Committed(_)
        ));
        let kind = CounterKind::PlusOnePlusOne;
        assert_eq!(amount(&decline, BEAR, kind), 2);
        assert_eq!(amount(&decline, BOT, kind), 0);

        assert!(matches!(
            answer(&mut game, DecisionValue::Bool(true)),
            MagicOutcome::SuspendedValueChoice(_)
        ));
        let mut resumed = chooser_root(&game);
        let choices = resumed.pending_value_decision().unwrap().candidates;
        let expected = [CounterKind::PlusOnePlusOne];
        assert_eq!(choices.len(), expected.len());
        for counter in expected {
            assert!(choices.contains(&DecisionValue::CounterKind(counter_kind_id(counter))));
        }
        let selected = DecisionValue::CounterKind(counter_kind_id(kind));
        assert!(matches!(
            answer(&mut resumed, selected),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            answer(&mut game, selected),
            MagicOutcome::Committed(_)
        ));
        for resolved in [&resumed, &game] {
            assert_eq!(amount(resolved, BEAR, kind), 1);
            assert_eq!(amount(resolved, BOT, kind), 1);
            for seat in [A, B] {
                let copy = root(resolved, seat).expect("completed transfer");
                assert_eq!(amount(&copy, BEAR, kind), 1);
                assert_eq!(amount(&copy, BOT, kind), 1);
            }
        }
        cheer(&mut resumed);
    }
}
