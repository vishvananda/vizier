use crate::{common, knight};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{LOYALTY_COUNTER, PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ObjectGroupChoiceKind, PuzzleCard, PuzzleSetup, Target,
};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const JACE: &str = "cc2b6e58-2d6f-495e-95f3-9496105c4cba";

pub(crate) fn advance(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    step: Option<StepKind>,
) {
    for _ in 0..80 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.normal_turn_player == player
            && turn.step == step
            && (step.is_some() || turn.phase == PhaseKind::PrecombatMain)
        {
            return;
        }
        assert!(matches!(
            common::advance_quietly(game, id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("never reached expected step")
}

pub(crate) fn cast(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    card: &str,
    target: Option<PlayerId>,
) {
    let object = knight::object_in(game, Some(player), ZoneKind::Hand, card);
    let mut result = common::issued(game, id, player, &MagicCommand::CastSpell { object });
    if let Some(target) = target {
        let MagicOutcome::Suspended(choice) = result else {
            panic!("expected a spell target")
        };
        *id = game.pending_command_id().unwrap().0;
        result = common::issued(
            game,
            id,
            player,
            &choice.choose_single(Target::Player(target)).unwrap(),
        );
    }
    if let MagicOutcome::SuspendedPayment(payment) = result {
        *id = game.pending_command_id().unwrap().0;
        result = common::issued_payment(game, &payment, ClientCommandId(*id));
        *id += 1;
    }
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

pub(crate) fn with_walker(
    source: &str,
    extra: &[(&str, PlayerId, ZoneKind)],
) -> (MagicEngine, u64) {
    let pack = common::wire_pack(source);
    let mut rows = vec![
        (JACE, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (MOUNTAIN, B, ZoneKind::Battlefield),
        (MOUNTAIN, B, ZoneKind::Battlefield),
    ];
    rows.extend_from_slice(extra);
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 3));
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, owner, ZoneKind::Library), 4));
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
        MatchId([68; 16]),
        [68; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    advance(&mut game, &mut id, A, None);
    knight::tap_mana(&mut game, &mut id, A, ISLAND, 3);
    cast(&mut game, &mut id, A, JACE, None);
    knight::resolve(&mut game, &mut id);
    assert_result(&game, 20, 3);
    (game, id)
}

fn assert_result(game: &MagicEngine, life: i64, loyalty: i64) {
    let players = &game.state().active_instance().players;
    assert_eq!(players[&A].life.get(), life);
    assert_eq!(players[&B].life.get(), 20);
    let walker = knight::object_in(game, None, ZoneKind::Battlefield, JACE);
    assert_eq!(
        game.state().active_object(walker).unwrap().counters[&LOYALTY_COUNTER].get(),
        loyalty
    );
}

fn reach_choice(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(common::pass(game, id), MagicOutcome::Committed(_)));
    let result = common::pass(game, id);
    assert!(
        matches!(result, MagicOutcome::SuspendedObjectGroup(_)),
        "{result:?}"
    );
}

fn answer(game: &mut MagicEngine, walker_damage: bool, shock: bool) {
    let walker = knight::object_in(game, None, ZoneKind::Battlefield, JACE);
    let bear = knight::object_in(game, None, ZoneKind::Battlefield, BEAR);
    let choice = game.pending_object_group_decision().unwrap();
    assert_eq!(choice.kind, ObjectGroupChoiceKind::PlayerOrPlaneswalker);
    assert_eq!((choice.player, choice.authority), (B, B));
    assert_eq!(choice.candidates, vec![walker]);
    assert!(choice.choose(vec![bear]).is_none());
    assert!(choice.choose(vec![walker, walker]).is_none());
    let mut id = game.pending_command_id().unwrap().0;
    let command = choice
        .choose(if walker_damage { vec![walker] } else { vec![] })
        .unwrap();
    let invalid = MagicCommand::ChooseObjectGroup {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        objects: vec![bear],
    };
    let mut probe = game.clone();
    let mut attempt = id;
    assert!(matches!(
        common::submit(&mut probe, &mut attempt, B, invalid),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(
        probe.state().canonical_hash(),
        game.state().canonical_hash()
    );
    let outcome = common::issued(game, &mut id, B, &command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let (life, loyalty) = if walker_damage { (20, 2) } else { (19, 3) };
    assert_result(game, life, loyalty);
    if shock {
        knight::resolve(game, &mut id);
        assert_result(game, life - 2, loyalty);
    }
}

pub(crate) fn continue_both(game: &mut MagicEngine, id: &mut u64, shock: bool) {
    for viewer in [A, B] {
        let mut root = knight::root(game, viewer).expect("trigger on stack");
        let mut next = *id;
        reach_choice(&mut root, &mut next);
        answer(&mut root, viewer == B, shock);
    }
    reach_choice(game, id);
    for viewer in [A, B] {
        let mut root = knight::root_with_graph(game, viewer, |graph| {
            assert_eq!(graph.damage_recipient_player(), Some(A));
        })
        .expect("public recipient and exact alternatives");
        assert_result(&root, 20, 3);
        answer(&mut root, viewer == A, shock);
        assert!(
            knight::root_with_graph(game, viewer, |graph| {
                graph
                    .pending_object_group
                    .as_mut()
                    .unwrap()
                    .candidates
                    .clear();
            })
            .is_err()
        );
        assert!(
            knight::root_with_graph(game, viewer, |graph| {
                graph.pending_object_group.as_mut().unwrap().decision_player = A;
                graph.decision_control.as_mut().unwrap().subject = A;
            })
            .is_err()
        );
        if shock {
            assert!(
                knight::root_with_graph(game, viewer, |graph| {
                    graph.resolution_progress.as_mut().unwrap().answers.clear();
                })
                .is_err()
            );
        }
    }
    answer(game, true, shock);
    for viewer in [A, B] {
        assert_result(
            &knight::root(game, viewer).unwrap(),
            if shock { 18 } else { 20 },
            2,
        );
    }
}
