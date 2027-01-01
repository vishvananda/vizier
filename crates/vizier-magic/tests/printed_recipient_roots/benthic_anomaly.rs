//! Both picks belong to the trigger controller. The second pick is from
//! the first result, even when other creatures could have been chosen.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
    ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "c12e2563-4ad4-4637-b9ae-72f23cca31d8";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";

fn position(opposing: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("benthic_anomaly.jsonl"));
    let card = |id: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(SPELL, A, ZoneKind::Hand),
        card(BEAR, A, ZoneKind::Battlefield),
    ];
    if opposing {
        cards.push(PuzzleCard {
            plus_one_counters: 2,
            ..card(CRAB, B, ZoneKind::Battlefield)
        });
        cards.push(card(THOPTER, B, ZoneKind::Battlefield));
    }
    cards.extend(std::iter::repeat_n(
        card(ISLAND, A, ZoneKind::Battlefield),
        7,
    ));
    for player in [A, B] {
        cards.extend(std::iter::repeat_n(
            card(BEAR, player, ZoneKind::Library),
            4,
        ));
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([97; 16]),
        [97; 32],
        pack,
        &PuzzleSetup {
            cards,
            life: [20; 2],
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn cast(game: &mut MagicEngine, id: &mut u64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, SPELL);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = &outcome {
        let payer = root(game, A).unwrap();
        assert_eq!(payer.pending_payment().unwrap().player, A);
        match root(game, B) {
            Ok(observer) => assert!(
                observer
                    .pending_payment()
                    .is_none_or(|payment| payment.player == A)
            ),
            Err(SimulationError::IncompleteKnowledge) => {}
            Err(error) => panic!("observer payment root {error:?}"),
        }
        *id = game.pending_command_id().unwrap().0;
        assert!(matches!(
            issued_payment(game, payment, ClientCommandId(*id)),
            MagicOutcome::Committed(_)
        ));
        *id += 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    for viewer in [A, B] {
        let copy = root(game, viewer).unwrap();
        let flow = copy.state().active_flow_context().unwrap();
        assert_eq!(
            flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
                .unwrap()
                .len(),
            2
        );
    }
}

fn pick(game: &mut MagicEngine, id: &mut u64, template: bool) {
    let pending = game.pending_object_group_decision().unwrap();
    let crab = object_in(game, None, ZoneKind::Battlefield, CRAB);
    let own = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let other = object_in(game, None, ZoneKind::Battlefield, THOPTER);
    assert_eq!(
        (
            pending.player,
            pending.authority,
            pending.minimum,
            pending.maximum
        ),
        (A, A, 1, 1)
    );
    assert_eq!(pending.candidates.len(), if template { 1 } else { 2 });
    assert!(pending.choose(Vec::new()).is_none());
    assert!(pending.choose(vec![own]).is_none());
    assert_eq!(pending.choose(vec![other]).is_some(), !template);
    let answer = pending.choose(vec![crab]).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, A, &answer);
    if template {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    } else {
        assert!(
            matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
            "{outcome:?}"
        );
    }
}

fn check_token(game: &MagicEngine) {
    let flow = game.state().active_flow_context().unwrap();
    let mut tokens = flow.objects().filter(|(_, object)| object.is_token());
    let (id, token) = tokens.next().unwrap();
    assert!(tokens.next().is_none());
    assert!(
        matches!(&token.role, ObjectRole::Permanent(permanent) if permanent.base_controller == A)
    );
    assert!(token.counters.is_empty());
    let copy = token
        .representation
        .card_like()
        .unwrap()
        .copy
        .as_ref()
        .unwrap();
    let base = &copy.copiable;
    let catalog = game.card_pack().catalog();
    assert_eq!(
        base.type_line.card_types.as_slice(),
        &[catalog.registries.card_types.id_for("Creature").unwrap()]
    );
    assert_eq!(
        base.type_line.subtypes.as_slice(),
        &[catalog.registries.subtypes.id_for("Eldrazi").unwrap()]
    );
    assert_eq!(base.colors.bits(), 0);
    assert_eq!(
        (base.power.unwrap().get(), base.toughness.unwrap().get()),
        (3, 8)
    );
    let original = object_in(game, None, ZoneKind::Battlefield, CRAB);
    let live = game.current_characteristics(id).unwrap();
    assert_eq!(
        live.name,
        game.current_characteristics(original).unwrap().name
    );
    assert_eq!(
        (live.power.unwrap().get(), live.toughness.unwrap().get()),
        (3, 8)
    );
}

#[test]
fn cast_choices_restrict_the_template_and_rebuild_each_wait() {
    let (mut game, mut id) = position(true);
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    cast(&mut game, &mut id);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    for template in [false, true] {
        let mut chooser = root(&game, A).unwrap();
        let mut next = chooser.pending_command_id().unwrap().0;
        if !template {
            pick(&mut chooser, &mut next, false);
        }
        pick(&mut chooser, &mut next, true);
        check_token(&chooser);
        match root(&game, B) {
            Err(SimulationError::IncompleteKnowledge) => {}
            Ok(observer) => {
                if let Some(choice) = observer.pending_object_group_decision() {
                    assert_eq!(choice.authority, A);
                    let crab = object_in(&observer, None, ZoneKind::Battlefield, CRAB);
                    let command = choice.choose(vec![crab]).unwrap();
                    assert!(
                        observer
                            .player_view_action_for_command(
                                &mut ViewerProjection::for_player_view(B, 7),
                                B,
                                &command
                            )
                            .is_err()
                    );
                }
            }
            Err(error) => panic!("observer choice root {error:?}"),
        }
        pick(&mut game, &mut id, template);
    }
    check_token(&game);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        check_token(&copy);
        let mut next = 1000;
        resolve(&mut copy, &mut next);
        object_in(&copy, None, ZoneKind::Battlefield, SPELL);
        check_token(&copy);
    }
}

#[test]
fn empty_opposing_set_skips_both_choices() {
    let (mut game, mut id) = position(false);
    cast(&mut game, &mut id);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 1000;
        resolve(&mut copy, &mut next);
        object_in(&copy, None, ZoneKind::Battlefield, SPELL);
        assert!(
            !copy
                .state()
                .active_flow_context()
                .unwrap()
                .objects()
                .any(|(_, object)| object.is_token())
        );
    }
}
