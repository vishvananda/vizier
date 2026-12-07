//! Printed Sporeweb's recipient-filtered damage trigger and blue targeting.
use crate::common::{finish_payment, pass, submit, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPIDER: &str = "2e7c3881-6fa6-4fd2-ae86-9e3a0fcecdbd";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const PYROCLASM: &str = "e4bcd4ea-e7cd-4471-8f3b-18bb51d3d70c";
const UNSUMMON: &str = "837182db-1bf3-4a2c-bd01-1af9d9873561";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SOURCE: &str = include_str!("sporeweb-sources.jsonl");

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (SPIDER, A, ZoneKind::Battlefield),
        (GIANT, A, ZoneKind::Battlefield),
        (SHOCK, A, ZoneKind::Hand),
        (PYROCLASM, A, ZoneKind::Hand),
        (UNSUMMON, B, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (ISLAND, B, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            4,
        ));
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
        MatchId([98; 16]),
        [98; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn battlefield_count(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .len()
}

fn marked_damage(game: &MagicEngine, oracle: &str) -> i64 {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    let ObjectRole::Permanent(permanent) = &state.role else {
        panic!("permanent")
    };
    permanent.damage.marked.get()
}

#[test]
fn printed_sporeweb_damage_event_and_qualified_targeting_survive_recipient_roots() {
    let (game, _) = fixture();
    for viewer in [A, B] {
        // Simultaneous damage to two creatures must create one trigger for the Spider,
        // with both life gain and token from that same trigger.
        let mut branch = root(&game, viewer).expect("initial recipient root");
        let mut id = 1000;
        let before = battlefield_count(&branch);
        tap_mana(&mut branch, &mut id, A, MOUNTAIN, 2);
        let spell = object_in(&branch, Some(A), ZoneKind::Hand, PYROCLASM);
        let outcome = submit(
            &mut branch,
            &mut id,
            A,
            MagicCommand::CastSpell { object: spell },
        );
        finish_payment(&mut branch, &mut id, outcome);
        resolve(&mut branch, &mut id); // spell resolves, damage trigger remains on stack
        assert_eq!(branch.state().root_instance().players[&A].life.get(), 20);
        assert_eq!(marked_damage(&branch, SPIDER), 2);
        assert_eq!(marked_damage(&branch, GIANT), 2);
        for recipient in [A, B] {
            let mut resumed = root(&branch, recipient).expect("root with damage trigger on stack");
            let mut resumed_id = 2000;
            resolve(&mut resumed, &mut resumed_id);
            assert_eq!(resumed.state().root_instance().players[&A].life.get(), 21);
            assert_eq!(battlefield_count(&resumed), before + 1);
        }
        resolve(&mut branch, &mut id);
        assert_eq!(branch.state().root_instance().players[&A].life.get(), 21);
        assert_eq!(battlefield_count(&branch), before + 1);

        // Damage to a different creature is not a trigger for the Spider.
        let mut negative = root(&game, viewer).expect("negative recipient root");
        let mut id = 3000;
        let before = battlefield_count(&negative);
        tap_mana(&mut negative, &mut id, A, MOUNTAIN, 1);
        let giant = object_in(&negative, None, ZoneKind::Battlefield, GIANT);
        cast_target(&mut negative, &mut id, A, SHOCK, giant);
        resolve(&mut negative, &mut id);
        assert_eq!(marked_damage(&negative, GIANT), 2);
        assert_eq!(marked_damage(&negative, SPIDER), 0);
        assert_eq!(negative.state().root_instance().players[&A].life.get(), 20);
        assert_eq!(battlefield_count(&negative), before);

        // The opponent's blue spell can choose the Giant but not the Spider.
        let mut targets = root(&game, viewer).expect("targeting recipient root");
        let mut id = 4000;
        assert!(matches!(
            pass(&mut targets, &mut id),
            MagicOutcome::Committed(_)
        ));
        tap_mana(&mut targets, &mut id, B, ISLAND, 1);
        let spell = object_in(&targets, Some(B), ZoneKind::Hand, UNSUMMON);
        let MagicOutcome::Suspended(choice) = submit(
            &mut targets,
            &mut id,
            B,
            MagicCommand::CastSpell { object: spell },
        ) else {
            panic!("blue target choice")
        };
        let spider = object_in(&targets, None, ZoneKind::Battlefield, SPIDER);
        let giant = object_in(&targets, None, ZoneKind::Battlefield, GIANT);
        assert!(choice.choose_single(Target::Object(spider)).is_none());
        assert!(choice.choose_single(Target::Object(giant)).is_some());
        let pending = root(&targets, B).expect("acting recipient pending root");
        let choice = pending.pending_target_decision().expect("target choice");
        let spider = object_in(&pending, None, ZoneKind::Battlefield, SPIDER);
        let giant = object_in(&pending, None, ZoneKind::Battlefield, GIANT);
        assert!(choice.choose_single(Target::Object(spider)).is_none());
        assert!(choice.choose_single(Target::Object(giant)).is_some());
    }
}
