//! Each replacement owns a distinct delayed trigger, even for one destruction batch.
use crate::common::{advance_quietly, issued, issued_payment, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{EffectKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const INTERVENTION: &str = "cddccc2a-a76e-48b3-b4dd-dfeab89e1619";
const WRATH: &str = "34515b16-c9a4-4f98-8c77-416a7a523407";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("controlled_exile_return.jsonl"));
    let mut rows = vec![
        (INTERVENTION, A, ZoneKind::Hand),
        (WRATH, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (MEMNITE, A, ZoneKind::Battlefield),
        (THOPTER, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 8));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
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
        MatchId([118; 16]),
        [118; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = &outcome {
        let command = game.pending_command_id().unwrap();
        let paid = issued_payment(game, payment, command);
        assert!(matches!(&paid, MagicOutcome::Committed(_)), "{paid:?}");
        *id = command.0 + 1;
    } else {
        assert!(
            matches!(&outcome, MagicOutcome::Committed(_)),
            "{outcome:?}"
        );
    }
    resolve(game, id);
    object_in(game, Some(A), ZoneKind::Graveyard, oracle);
}

fn exiled_count(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Exile, None).unwrap())
        .unwrap()
        .len()
}

fn resolve_returns(mut game: MagicEngine, reverse: bool) {
    let mut id = 2000;
    for _ in 0..32 {
        if game.pending_trigger_order_decision().is_some() {
            break;
        }
        let result = advance_quietly(&mut game, &mut id);
        assert!(matches!(&result, MagicOutcome::Committed(_)), "{result:?}");
    }
    let mut waiting = root(&game, A).expect("trigger order root");
    let order = waiting.pending_trigger_order_decision().unwrap();
    assert_eq!(order.player, A);
    assert_eq!(order.candidates.len(), 2);
    let mut candidates = order.candidates.clone();
    if reverse {
        candidates.reverse();
    }
    let command = order.choose(candidates).unwrap();
    id = waiting.pending_command_id().unwrap().0;
    let placed = issued(&mut waiting, &mut id, A, &command);
    assert!(matches!(&placed, MagicOutcome::Committed(_)), "{placed:?}");
    for viewer in [A, B] {
        let mut branch = root(&waiting, viewer).expect("stack of delayed abilities");
        let mut next = 3000;
        resolve(&mut branch, &mut next);
        assert_eq!(exiled_count(&branch), 1);
        let mut last = root(&branch, viewer).expect("one return pending");
        let mut final_id = 4000;
        resolve(&mut last, &mut final_id);
        assert_eq!(exiled_count(&last), 0);
        object_in(&last, None, ZoneKind::Battlefield, BEAR);
        object_in(&last, None, ZoneKind::Battlefield, MEMNITE);
        object_in(&last, Some(B), ZoneKind::Graveyard, THOPTER);
        root(&last, viewer).expect("both returns complete");
    }
}

#[test]
fn simultaneous_departures_create_independent_owner_returns_in_both_roots() {
    let mut game = fixture();
    for viewer in [A, B] {
        root(&game, viewer).expect("initial root");
    }
    let mut id = 1;
    cast(&mut game, &mut id, INTERVENTION);
    assert!(
        root_with_graph(&game, B, |graph| {
            let rule = graph
                .effects
                .iter_mut()
                .find(|effect| matches!(&effect.kind, EffectKind::Query(_)))
                .unwrap();
            rule.controller = Some(B);
        })
        .is_err()
    );
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).expect("replacement root");
        let mut next = 1000;
        cast(&mut branch, &mut next, WRATH);
        assert_eq!(exiled_count(&branch), 2);
        object_in(&branch, None, ZoneKind::Exile, BEAR);
        object_in(&branch, None, ZoneKind::Exile, MEMNITE);
        object_in(&branch, Some(B), ZoneKind::Graveyard, THOPTER);
        assert!(
            root_with_graph(&branch, viewer, |graph| {
                let trigger = graph
                    .effects
                    .iter_mut()
                    .find(|effect| matches!(&effect.kind, EffectKind::DelayedTrigger(_)))
                    .unwrap();
                assert_eq!(trigger.captured.len(), 1);
                trigger.captured.push(trigger.captured[0].clone());
            })
            .is_err()
        );
        let restored = root(&branch, viewer).expect("registered return root");
        assert_eq!(restored.audit_delayed_trigger_effects().count(), 2);
        resolve_returns(restored, viewer == B);
    }
}
