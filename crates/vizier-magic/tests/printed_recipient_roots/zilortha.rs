//! Printed lethal-damage rule through issued actions and independent roots.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, PriorityState, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ZILORTHA: &str = "2dba8d8d-891e-482e-8014-879f701d0619";
const BEETLE: &str = "3f79603a-3173-404e-8c69-b2254c1270dc";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn fixture(zilortha: bool) -> MagicEngine {
    let pack = wire_pack(include_str!("zilortha-sources.jsonl"));
    let mut rows = vec![
        (BEETLE, A, ZoneKind::Battlefield),
        (BEETLE, B, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Hand),
    ];
    if zilortha {
        rows.push((ZILORTHA, A, ZoneKind::Battlefield));
    }
    rows.extend(std::iter::repeat_n((SHOCK, B, ZoneKind::Hand), 2));
    rows.extend(std::iter::repeat_n((MOUNTAIN, B, ZoneKind::Battlefield), 2));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            5,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("printed card"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([0xea; 16]),
        [0xea; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..8 {
        let context = game.state().active_flow_context().unwrap();
        if context.flow().turn.phase == PhaseKind::PrecombatMain
            && context.flow().turn.step.is_none()
        {
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("main phase");
}

fn beetle(game: &MagicEngine, player: PlayerId, zone: ZoneKind) -> Option<ObjectId> {
    let definition = game.card_pack().id_for_oracle(BEETLE).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    let region = flow
        .location(zone, (zone != ZoneKind::Battlefield).then_some(player))
        .unwrap();
    flow.objects_in(region)
        .unwrap()
        .iter()
        .copied()
        .find(|object| {
            flow.objects().any(|(id, state)| {
                id == *object
                    && state
                        .representation
                        .card_like()
                        .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                        == Some(definition)
                    && (zone != ZoneKind::Battlefield
                        || matches!(&state.role,
                    ObjectRole::Permanent(permanent) if permanent.base_controller == player))
            })
        })
}

fn marked(game: &MagicEngine, object: ObjectId) -> i64 {
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    let ObjectRole::Permanent(permanent) = &state.role else {
        panic!("permanent")
    };
    permanent.damage.marked.get()
}

fn other_priority(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..4 {
        if matches!(game.state().active_flow_context().unwrap().flow().priority,
            PriorityState::Window { holder, .. } if holder == B)
        {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("opponent priority");
}

fn tap_mountain(game: &mut MagicEngine, id: &mut u64) {
    let definition = game.card_pack().id_for_oracle(MOUNTAIN).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    let land = flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap()
        .iter().copied().find(|object| flow.objects().any(|(id, state)| {
            id == *object && state.representation.card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == Some(definition)
                && matches!(&state.role, ObjectRole::Permanent(p) if p.base_controller == B && !p.tapped)
        })).unwrap();
    let command = MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source: land,
            ability_ordinal: 0,
            mana_kind: None,
            counters_removed: None,
            sacrifice: None,
        },
    };
    assert!(matches!(
        issued(game, id, B, &command),
        MagicOutcome::Committed(_)
    ));
}

fn finish_payment(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            *id = game.pending_command_id().unwrap().0;
            assert!(matches!(
                issued_payment(game, &payment, ClientCommandId(*id)),
                MagicOutcome::Committed(_)
            ));
            *id += 1;
        }
        other => panic!("Shock payment: {other:?}"),
    }
}

fn shock(game: &mut MagicEngine, id: &mut u64, victim: PlayerId) {
    other_priority(game, id);
    tap_mountain(game, id);
    let spell = object_in(game, Some(B), ZoneKind::Hand, SHOCK);
    let MagicOutcome::Suspended(decision) =
        issued(game, id, B, &MagicCommand::CastSpell { object: spell })
    else {
        panic!("Shock target decision")
    };
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "zilortha", "Shock target choice");
    }
    let target = beetle(game, victim, ZoneKind::Battlefield).expect("beetle target");
    let choice = decision
        .choose_single(Target::Object(target))
        .expect("legal target");
    *id = game.pending_command_id().unwrap().0;
    let result = issued(game, id, B, &choice);
    finish_payment(game, id, result);
    resolve(game, id);
}

fn assert_first(game: &MagicEngine, zilortha: bool) {
    assert_eq!(beetle(game, A, ZoneKind::Battlefield).is_none(), zilortha);
    assert_eq!(beetle(game, A, ZoneKind::Graveyard).is_some(), zilortha);
    if !zilortha {
        assert_eq!(
            marked(game, beetle(game, A, ZoneKind::Battlefield).unwrap()),
            2
        );
    }
    assert_eq!(
        marked(game, beetle(game, B, ZoneKind::Battlefield).unwrap()),
        0
    );
}

fn assert_second(game: &MagicEngine, zilortha: bool) {
    assert_first_after_second(game, zilortha);
    let opposing = beetle(game, B, ZoneKind::Battlefield).expect("opponent's 1/4 survives");
    assert_eq!(marked(game, opposing), 2);
    assert!(beetle(game, B, ZoneKind::Graveyard).is_none());
}

fn assert_first_after_second(game: &MagicEngine, zilortha: bool) {
    assert_eq!(beetle(game, A, ZoneKind::Battlefield).is_none(), zilortha);
    assert_eq!(beetle(game, A, ZoneKind::Graveyard).is_some(), zilortha);
    if !zilortha {
        assert_eq!(
            marked(game, beetle(game, A, ZoneKind::Battlefield).unwrap()),
            2
        );
    }
}

#[test]
fn printed_zilortha_changes_lethal_damage_for_controller_only() {
    for present in [false, true] {
        let initial = fixture(present);
        for viewer in [A, B] {
            view_roundtrip_and_root(&initial, viewer, "zilortha", "before damage");
            let other = if viewer == A { B } else { A };
            let projection = initial.project(viewer);
            let hand = projection
                .zones
                .iter()
                .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(other))
                .unwrap();
            assert!(
                hand.cards.is_empty(),
                "opponent hand identities remain hidden"
            );
            let mut native = initial.clone();
            let mut branch = root(&initial, viewer).expect("independent root");
            let mut native_id = 4000;
            let mut branch_id = 5000;
            shock(&mut native, &mut native_id, A);
            shock(&mut branch, &mut branch_id, A);
            assert_first(&native, present);
            assert_first(&branch, present);
            for observer in [A, B] {
                view_roundtrip_and_root(&branch, observer, "zilortha", "after first Shock");
            }
            branch = root(&branch, viewer).expect("post-damage independent root");
            shock(&mut native, &mut native_id, B);
            shock(&mut branch, &mut branch_id, B);
            assert_second(&native, present);
            assert_second(&branch, present);
            for observer in [A, B] {
                view_roundtrip_and_root(&branch, observer, "zilortha", "after second Shock");
            }
        }
    }
}
