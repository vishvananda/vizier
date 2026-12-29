//! Printed attack-triggered copy tokens across serialized recipient roots.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup,
    Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SAURON: &str = "8dcd7e2b-75a9-476a-a0a0-798613e8dad6";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SWORDS: &str = "b1544f21-7e98-461b-aed5-e748b0168c52";
const SOURCE: &str = include_str!("created-tokens-sources.jsonl");

fn fixture(card: &str) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (card, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Graveyard),
        (BEAR, B, ZoneKind::Battlefield),
        (SWORDS, A, ZoneKind::Hand),
        (PLAINS, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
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
    MagicEngine::new_puzzle(
        MatchId([214; 16]),
        [214; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn paired(game: &MagicEngine, card: &str, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, card, stage);
    }
}

fn tokens(game: &MagicEngine) -> Vec<ObjectId> {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .filter(|id| {
            flow.objects()
                .any(|(object, state)| object == *id && state.is_token())
        })
        .collect()
}

fn copy_target(game: &MagicEngine) -> ObjectId {
    object_in(game, Some(A), ZoneKind::Graveyard, BEAR)
}

/// Tap the specified printed land through a recipient-issued mana action.
pub(crate) fn tap_exact(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    oracle: &str,
    count: usize,
) {
    let definition = game.card_pack().id_for_oracle(oracle).unwrap();
    for _ in 0..count {
        let flow = game.state().active_flow_context().unwrap();
        let source = flow
            .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
            .unwrap()
            .iter()
            .copied()
            .find(|object| {
                flow.objects().any(|(id, state)| {
                    id == *object
                        && state.representation.card_like().and_then(
                            vizier_magic_wire::state::CardLikeRepresentation::card_definition,
                        ) == Some(definition)
                        && matches!(&state.role, ObjectRole::Permanent(permanent)
                        if permanent.base_controller == player && !permanent.tapped)
                })
            })
            .expect("named mana source available for payment");
        let command = MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source,
                ability_ordinal: 0,
                mana_kind: None,
                counters_removed: None,
                sacrifice: None,
            },
        };
        let other = if player == A { B } else { A };
        let mut projection = ViewerProjection::for_player_view(player, 7);
        let action = game
            .player_view_action_for_command(&mut projection, player, &command)
            .expect("issued mana action");
        let action = vizier_magic_wire::decode_recipient_action(
            &vizier_magic_wire::encode_recipient_action(&action),
        )
        .unwrap();
        assert!(
            game.player_view_dispatch(
                &mut ViewerProjection::for_player_view(other, 7),
                &action,
                ActorId(100 + u64::from(other.0)),
                ClientCommandId(*id)
            )
            .is_err()
        );
        let (meta, bound) = game
            .player_view_dispatch(
                &mut projection,
                &action,
                ActorId(100 + u64::from(player.0)),
                ClientCommandId(*id),
            )
            .unwrap();
        assert_eq!(bound, command);
        assert!(matches!(
            game.submit(meta, bound),
            MagicOutcome::Committed(_)
        ));
        *id += 1;
    }
}

/// Cast and target the printed removal spell using issued actions and payment.
pub(crate) fn issued_swords(game: &mut MagicEngine, id: &mut u64, target: ObjectId) {
    let card = object_in(game, Some(A), ZoneKind::Hand, SWORDS);
    let out = issued(game, id, A, &MagicCommand::CastSpell { object: card });
    let MagicOutcome::Suspended(choice) = out else {
        panic!("Swords target: {out:?}")
    };
    let command = choice
        .choose_single(Target::Object(target))
        .expect("legal token target");
    *id = game.pending_command_id().unwrap().0;
    let out = issued(game, id, A, &command);
    match out {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            let parent = game.pending_command_id().unwrap();
            assert!(matches!(
                issued_payment(game, &payment, parent),
                MagicOutcome::Committed(_)
            ));
            *id = parent.0 + 1;
        }
        other => panic!("Swords payment: {other:?}"),
    }
}

fn advance_to_attack(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..60 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("attack declaration not reached");
}

fn start_copy(game: &mut MagicEngine, id: &mut u64, card: &str) {
    advance_to_attack(game, id);
    paired(game, card, "before attack");
    let source = object_in(game, None, ZoneKind::Battlefield, card);
    let attack = MagicCommand::DeclareAttackers {
        attackers: vec![source],
        defender: B,
        bands: vec![],
        attacker_defenders: vec![],
    };
    let outcome = issued(game, id, A, &attack);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ),
        "attack: {outcome:?}"
    );
    for _ in 0..8 {
        if game.pending_target_decision().is_some() {
            break;
        }
        assert!(matches!(
            pass(game, id),
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ));
    }
    let decision = game
        .pending_target_decision()
        .expect("attack trigger target");
    assert_eq!(decision.authority, A);
    let target = copy_target(game);
    assert!(decision.choose_single(Target::Object(target)).is_some());
    assert!(decision.choose_single(Target::Player(B)).is_none());
    paired(game, card, "attack target choice");
    let mut chooser = root(game, A).expect("target chooser's independent root");
    let target = copy_target(&chooser);
    let choice = chooser
        .pending_target_decision()
        .unwrap()
        .choose_single(Target::Object(target))
        .unwrap();
    *id = chooser.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut chooser, id, A, &choice),
        MagicOutcome::Committed(_)
    ));
    *game = chooser;
    paired(game, card, "attack trigger on stack");
    for _ in 0..8 {
        if !tokens(game).is_empty() {
            break;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    let created = tokens(game);
    assert_eq!(created.len(), 1, "one copied creature");
    let flow = game.state().active_flow_context().unwrap();
    let state = flow
        .objects()
        .find(|(object, _)| *object == created[0])
        .unwrap()
        .1;
    assert!(matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped));
    let c = game.current_characteristics(created[0]).unwrap();
    assert_eq!(c.controller, Some(A));
    let expected = 3;
    assert_eq!(c.power.unwrap().get(), expected);
    assert_eq!(c.toughness.unwrap().get(), expected);
    assert_eq!(
        c.colors,
        vizier_content_magic::ColorSet::from_bits(4).unwrap()
    );
    let wraith = game
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for("Wraith")
        .unwrap();
    assert!(c.type_line.subtypes.contains(&wraith));
    assert!(
        flow.flow()
            .combat
            .as_ref()
            .unwrap()
            .attackers
            .iter()
            .any(|attack| attack.attacker == created[0] && attack.defending_player == B)
    );
    if card == SAURON {
        object_in(game, None, ZoneKind::Exile, BEAR);
    }
    paired(game, card, "created token and delayed trigger");
}

fn advance_past_end_trigger(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.step == Some(StepKind::End)
            && !flow
                .objects_in(flow.location(ZoneKind::Stack, None).unwrap())
                .unwrap()
                .is_empty()
        {
            paired(game, SAURON, "end-step delayed trigger on stack");
            for viewer in [A, B] {
                let mut branch = root(game, viewer).expect("delayed-trigger independent root");
                let mut branch_id = 6000 + u64::from(viewer.0) * 100;
                resolve(&mut branch, &mut branch_id);
                assert!(tokens(&branch).is_empty());
                object_in(&branch, None, ZoneKind::Exile, BEAR);
                paired(&branch, SAURON, "independent delayed trigger resolved");
            }
            resolve(game, id);
            return;
        }
        if turn.step == Some(StepKind::DeclareBlockers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            assert!(matches!(
                issued(
                    game,
                    id,
                    B,
                    &MagicCommand::DeclareBlockers { blocks: vec![] }
                ),
                MagicOutcome::Committed(_)
            ));
        } else {
            assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
        }
    }
    panic!("end-step delayed trigger not reached");
}

#[test]
fn printed_created_copy_attack_and_recipient_roots() {
    let card = SAURON;
    let initial = fixture(card);
    paired(&initial, card, "initial");
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).expect("initial independent root");
        let mut id = 1000 + u64::from(viewer.0) * 100;
        start_copy(&mut game, &mut id, card);
        for observer in [A, B] {
            let copy = root(&game, observer).expect("created-token independent root");
            assert_eq!(tokens(&copy).len(), 1);
        }
    }
}

#[test]
fn printed_sauron_exiles_its_token_or_does_nothing_if_it_already_left() {
    let mut original = fixture(SAURON);
    let mut id = 2000;
    start_copy(&mut original, &mut id, SAURON);
    for viewer in [A, B] {
        for remove_first in [false, true] {
            let mut game = root(&original, viewer).expect("independent token root");
            let mut branch_id =
                3000 + u64::from(viewer.0) * 100 + if remove_first { 10 } else { 0 };
            if remove_first {
                let token = tokens(&game)[0];
                tap_exact(&mut game, &mut branch_id, A, PLAINS, 1);
                issued_swords(&mut game, &mut branch_id, token);
                resolve(&mut game, &mut branch_id);
                assert!(tokens(&game).is_empty());
                paired(&game, SAURON, "token removed before reminder");
            }
            advance_past_end_trigger(&mut game, &mut branch_id);
            assert!(tokens(&game).is_empty());
            object_in(&game, None, ZoneKind::Exile, BEAR);
            paired(&game, SAURON, "end-step reminder resolved");
        }
    }
}

#[path = "created_tokens/sauron.rs"]
mod sauron;
