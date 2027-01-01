//! Public cast names and the private choice of a spell during resolution.
use super::common::{issued, issued_payment, pass, region, wire_pack};
use super::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{HistoryFactKind, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target,
};

const SOURCE: &str = include_str!("twinning_glass.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const GLASS: &str = "907baed5-499b-4f20-bbb9-8f5bead37c30";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const WEATHER: &str = "3a091f7b-efc9-4aaa-9da8-157ef8099a36";

fn fixture(spell: &str, lands: &[&str]) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (GLASS, B, ZoneKind::Battlefield),
        (FOREST, B, ZoneKind::Battlefield),
        (spell, A, ZoneKind::Hand),
        (spell, B, ZoneKind::Hand),
        (MEMNITE, B, ZoneKind::Hand),
    ];
    rows.extend(lands.iter().map(|land| (*land, A, ZoneKind::Battlefield)));
    if spell == WEATHER {
        rows.push((MEMNITE, A, ZoneKind::Hand));
    }
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 3));
    }
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([71; 16]),
        [71; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..8 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("no first main phase")
}

fn finish(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let command = game.pending_command_id().unwrap();
        let result = issued_payment(game, &payment, command);
        assert!(matches!(result, MagicOutcome::Committed(_)));
        *id = command.0 + 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

fn cast(game: &mut MagicEngine, id: &mut u64, spell: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, spell);
    let mut outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    if spell == SHOCK {
        let MagicOutcome::Suspended(targets) = outcome else {
            panic!("expected the printed target");
        };
        let target = targets.choose_single(Target::Player(B)).unwrap();
        outcome = issued(game, id, A, &target);
    }
    finish(game, id, outcome);
}

fn activate(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let source = object_in(game, None, ZoneKind::Battlefield, GLASS);
    let action = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    let outcome = issued(game, id, B, &action);
    finish(game, id, outcome);
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    assert!(matches!(
        pass(game, id),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
}

fn private_choice(game: &MagicEngine, spell: &str) -> MagicEngine {
    let waiting = root_with_graph(game, A, |graph| {
        assert!(graph.pending);
        assert_eq!(graph.decision_control.unwrap().authority, B);
        assert!(graph.draw_cast_source.is_none());
        assert!(graph.pending_object_choice.is_none());
        assert!(graph.visible_other_hands.is_empty());
    });
    assert!(matches!(waiting, Err(SimulationError::IncompleteKnowledge)));
    let decoy = game.card_pack().id_for_oracle(MEMNITE).unwrap();
    let forged = root_with_graph(game, B, |graph| {
        let other = graph
            .recipient_hand
            .iter()
            .find(|card| card.definition == decoy)
            .unwrap();
        graph.pending_object_choice.as_mut().unwrap().candidates = vec![other.handle];
    });
    assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
    let copy = root_with_graph(game, B, |graph| {
        assert_eq!(graph.draw_cast_source.as_ref().unwrap().drawn.len(), 2);
        let choice = graph.pending_object_choice.as_ref().unwrap();
        assert_eq!(choice.decision_player, B);
        assert_eq!(choice.candidates.len(), 1);
    })
    .unwrap();
    let offer = copy.pending_object_choice_decision().unwrap();
    assert_eq!(offer.authority, B);
    assert_eq!(
        offer.candidates,
        [object_in(&copy, Some(B), ZoneKind::Hand, spell)]
    );
    assert!(
        offer
            .choose(object_in(&copy, Some(B), ZoneKind::Hand, MEMNITE))
            .is_none()
    );
    copy
}

fn take(game: &mut MagicEngine, id: &mut u64, spell: &str) -> MagicOutcome {
    let card = object_in(game, Some(B), ZoneKind::Hand, spell);
    let pending = game.pending_object_choice_decision().unwrap();
    *id = game.pending_command_id().unwrap().0;
    issued(game, id, B, &pending.choose(card).unwrap())
}

fn check_casts(game: &MagicEngine, count: usize, life: [i64; 2]) {
    for viewer in [A, B] {
        root_with_graph(game, viewer, |graph| {
            let casts = graph.rules_history.iter().filter(|fact| {
                matches!(&fact.kind, HistoryFactKind::Moved { change, .. }
                    if change.cast_names[0].is_some())
            });
            assert_eq!(casts.count(), count);
            for (player, expected) in [A, B].into_iter().zip(life) {
                let row = graph.players.iter().find(|row| row.id == player).unwrap();
                assert_eq!(row.life.get(), expected);
            }
        })
        .unwrap();
    }
}

#[test]
fn both_roots_offer_the_opponents_resolved_creature_on_their_turn() {
    let (mut game, mut id) = fixture(BEAR, &[FOREST, FOREST]);
    check_casts(&game, 0, [20, 20]);
    cast(&mut game, &mut id, BEAR);
    resolve(&mut game, &mut id);
    check_casts(&game, 1, [20, 20]);
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).unwrap();
        let mut next = 100;
        activate(&mut branch, &mut next);
        let mut copy = private_choice(&branch, BEAR);
        let pending = branch.pending_object_choice_decision().unwrap();
        next = branch.pending_command_id().unwrap().0;
        let declined = issued(&mut branch, &mut next, B, &pending.cancel());
        assert!(matches!(declined, MagicOutcome::Committed(_)));
        assert_eq!(region(&branch, B, ZoneKind::Hand).len(), 2);
        check_casts(&branch, 1, [20, 20]);
        let outcome = take(&mut copy, &mut next, BEAR);
        finish(&mut copy, &mut next, outcome);
        object_in(&copy, None, ZoneKind::Stack, BEAR);
        check_casts(&copy, 2, [20, 20]);
        resolve(&mut copy, &mut next);
        assert_eq!(region(&copy, B, ZoneKind::Hand).len(), 1);
        check_casts(&copy, 2, [20, 20]);
    }
}

#[test]
fn the_new_spell_announces_its_own_target() {
    let (mut game, mut id) = fixture(SHOCK, &[MOUNTAIN]);
    cast(&mut game, &mut id, SHOCK);
    resolve(&mut game, &mut id);
    check_casts(&game, 1, [20, 18]);
    activate(&mut game, &mut id);
    let mut copy = private_choice(&game, SHOCK);
    assert!(matches!(
        take(&mut copy, &mut id, SHOCK),
        MagicOutcome::Suspended(_)
    ));
    let stale = root_with_graph(&copy, B, |graph| {
        graph.rules_history.clear();
    });
    assert!(matches!(stale, Err(SimulationError::InvalidObservation)));
    let mut announced = root(&copy, B).unwrap();
    let pending = announced.pending_target_decision().unwrap();
    let glass = object_in(&announced, None, ZoneKind::Battlefield, GLASS);
    assert!(pending.choose_single(Target::Object(glass)).is_none());
    let target = pending.choose_single(Target::Player(A)).unwrap();
    id = announced.pending_command_id().unwrap().0;
    let outcome = issued(&mut announced, &mut id, B, &target);
    finish(&mut announced, &mut id, outcome);
    resolve(&mut announced, &mut id);
    check_casts(&announced, 2, [18, 18]);
}

#[test]
fn storm_copies_add_no_cast_but_the_offered_spell_triggers_storm() {
    let (mut game, mut id) = fixture(WEATHER, &[FOREST, FOREST]);
    cast(&mut game, &mut id, MEMNITE);
    resolve(&mut game, &mut id);
    cast(&mut game, &mut id, WEATHER);
    // Trigger, one copy, then the original.
    for _ in 0..3 {
        resolve(&mut game, &mut id);
    }
    check_casts(&game, 2, [26, 20]);
    activate(&mut game, &mut id);
    let mut copy = root(&game, B).unwrap();
    let choice = copy.pending_object_choice_decision().unwrap();
    assert_eq!(choice.candidates.len(), 2);
    let outcome = take(&mut copy, &mut id, WEATHER);
    finish(&mut copy, &mut id, outcome);
    // Trigger, two copies, then the new spell.
    for _ in 0..4 {
        resolve(&mut copy, &mut id);
    }
    check_casts(&copy, 3, [26, 29]);
}
