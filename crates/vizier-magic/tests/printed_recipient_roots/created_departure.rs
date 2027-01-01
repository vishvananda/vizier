//! Public creation receipts in a waiting registration and on the stack.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const SOURCE: &str = include_str!("created_departure.jsonl");
const MYSTERIO: &str = "40f664d8-4c73-44aa-8fb1-d38771a42520";
const SCORPION: &str = "c357230a-afde-4c2a-b390-9f6928599236";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const BOUNCE: &str = "837182db-1bf3-4a2c-bd01-1af9d9873561";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn fixture(ally: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (MYSTERIO, A, ZoneKind::Hand),
        (BOUNCE, A, ZoneKind::Hand),
        (BOUNCE, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (SCORPION, B, ZoneKind::Battlefield),
    ];
    if ally {
        rows.push((SCORPION, A, ZoneKind::Battlefield));
    }
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 6));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 3));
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
        MatchId([88; 16]),
        [88; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str, target: Option<ObjectId>) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let mut result = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let Some(target) = target {
        let MagicOutcome::Suspended(decision) = result else {
            panic!("target required")
        };
        let command = decision.choose_single(Target::Object(target)).unwrap();
        *id = game.pending_command_id().unwrap().0;
        result = issued(game, id, A, &command);
    }
    if let MagicOutcome::SuspendedPayment(payment) = &result {
        *id = game.pending_command_id().unwrap().0;
        result = issued_payment(game, payment, ClientCommandId(*id));
        *id += 1;
    }
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    resolve(game, id);
}

fn tokens(game: &MagicEngine) -> Vec<ObjectId> {
    game.state()
        .active_flow_context()
        .unwrap()
        .objects()
        .filter(|(_, row)| row.is_token() && matches!(row.role, ObjectRole::Permanent(_)))
        .map(|(id, _)| id)
        .collect()
}

fn source(game: &MagicEngine) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, MYSTERIO)
}

fn check_registration(game: &MagicEngine, count: usize) {
    let objects = tokens(game);
    assert_eq!(objects.len(), count);
    let mut registrations = game.audit_delayed_trigger_effects();
    let effect = registrations.next().unwrap();
    assert_eq!(effect.controller, Some(A));
    assert_eq!(effect.captured.len(), count + 1);
    assert!(registrations.next().is_none());
    for object in objects {
        let card = game.current_characteristics(object).unwrap();
        assert_eq!(card.power.unwrap().get(), 3);
        assert_eq!(card.toughness.unwrap().get(), 3);
    }
}

fn check_trigger(game: &MagicEngine) {
    assert_eq!(game.audit_delayed_trigger_effects().count(), 0);
    let flow = game.state().active_flow_context().unwrap();
    let mut triggers = flow.objects().filter_map(|(_, row)| {
        if let ObjectRole::StackAbility(ability) = &row.role {
            Some(ability)
        } else {
            None
        }
    });
    let ability = triggers.next().unwrap();
    assert_eq!(ability.controller, A);
    assert_eq!(ability.captured.len(), 2);
    assert!(triggers.next().is_none());
}

#[test]
fn both_roots_keep_one_receipt_through_departure_and_response() {
    let (mut game, mut id) = fixture(true);
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    cast(&mut game, &mut id, MYSTERIO, None);
    for viewer in [A, B] {
        let mut entry = root(&game, viewer).unwrap();
        resolve(&mut entry, &mut 1000);
        check_registration(&entry, 2);
    }
    resolve(&mut game, &mut id);
    check_registration(&game, 2);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 2000;
        check_registration(&copy, 2);
        let target = source(&copy);
        cast(&mut copy, &mut next, BOUNCE, Some(target));
        check_trigger(&copy);
        let mut armed = root(&copy, viewer).unwrap();
        check_trigger(&armed);
        let mut next = 3000;
        let token = tokens(&armed)[0];
        cast(&mut armed, &mut next, BOUNCE, Some(token));
        assert_eq!(tokens(&armed).len(), 1);
        check_trigger(&armed);
        let mut final_root = root(&armed, viewer).unwrap();
        check_trigger(&final_root);
        resolve(&mut final_root, &mut 4000);
        assert!(tokens(&final_root).is_empty());
        assert_eq!(final_root.audit_delayed_trigger_effects().count(), 0);
        object_in(&final_root, Some(A), ZoneKind::Hand, MYSTERIO);
    }
}

#[test]
fn both_roots_reject_rebound_source_and_duplicate_members() {
    let (mut game, mut id) = fixture(true);
    cast(&mut game, &mut id, MYSTERIO, None);
    resolve(&mut game, &mut id);
    check_registration(&game, 2);
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
        assert!(
            root_with_graph(&game, viewer, |graph| {
                graph.effects[0].captured.swap(0, 2);
            })
            .is_err()
        );
        assert!(
            root_with_graph(&game, viewer, |graph| {
                let values = &mut graph.effects[0].captured;
                values[1] = values[0].clone();
            })
            .is_err()
        );
    }
    let target = source(&game);
    cast(&mut game, &mut id, BOUNCE, Some(target));
    check_trigger(&game);
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
        assert!(
            root_with_graph(&game, viewer, |graph| {
                let trigger = graph.stack[0].references.triggered.as_mut().unwrap();
                trigger.captures[1] = trigger.captures[0].clone();
            })
            .is_err()
        );
    }
}

#[test]
fn early_departure_never_retroactively_arms_the_entry_trigger() {
    for ally in [false, true] {
        let (mut game, mut id) = fixture(ally);
        cast(&mut game, &mut id, MYSTERIO, None);
        let target = source(&game);
        cast(&mut game, &mut id, BOUNCE, Some(target));
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).unwrap();
            resolve(&mut copy, &mut 1000);
            assert_eq!(tokens(&copy).len(), usize::from(ally));
            assert_eq!(copy.audit_delayed_trigger_effects().count(), 0);
            object_in(&copy, Some(A), ZoneKind::Hand, MYSTERIO);
        }
    }
}
