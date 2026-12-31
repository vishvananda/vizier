//! Live toxic abilities, including a created token, in both players' roots.
use crate::common::{issued, submit, wire_pack};
use crate::knight::{object_in, root};
use vizier_content_magic::CounterKind;
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{StepKind, ZoneKind};
use vizier_magic_wire::{
    BlockAssignment, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, counter_kind_id,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const HIVE: &str = "06d219ff-0083-4c2a-b5b3-2b84bb58f57e";
const STALKER: &str = "ae685a9b-4cb8-4a8a-935d-378102431c51";
const SYPHONER: &str = "1b27303b-756e-45b9-956f-6bbbd83d31ab";
const SKULLDWELLER: &str = "83bf5610-a798-4508-88d2-c60d96f60d23";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("skrelvs_hive.jsonl"));
    let mut rows = vec![
        (HIVE, B, ZoneKind::Battlefield),
        (STALKER, B, ZoneKind::Battlefield),
        (SYPHONER, B, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (SKULLDWELLER, A, ZoneKind::Battlefield),
    ];
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, owner, ZoneKind::Library), 4));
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
        MatchId([91; 16]),
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn life(game: &MagicEngine) -> [i64; 2] {
    [A, B].map(|player| game.state().active_instance().players[&player].life.get())
}

fn poison(game: &MagicEngine, player: PlayerId) -> i64 {
    game.state().active_instance().players[&player]
        .counters
        .get(&counter_kind_id(CounterKind::Poison))
        .map_or(0, |count| count.get())
}

fn mites(game: &MagicEngine) -> Vec<ObjectId> {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .filter(|id| game.state().active_object(*id).unwrap().is_token())
        .collect()
}

fn check_grant(game: &MagicEngine, corrupted: bool, expected_tokens: usize) {
    let catalog = game.card_pack().catalog();
    let registries = &catalog.registries;
    let lifelink = registries.keywords.id_for("Lifelink").unwrap();
    let has = |id| {
        game.current_characteristics(id)
            .unwrap()
            .keywords
            .contains(&lifelink)
    };
    for (oracle, magnitude) in [(SYPHONER, 1), (STALKER, 2)] {
        let object = permanent(game, oracle);
        let current = game.current_characteristics(object).unwrap();
        let values: Vec<_> = current
            .abilities
            .iter()
            .flat_map(|id| catalog.toxic_values(catalog.ability(*id).unwrap()))
            .collect();
        assert_eq!(values, [magnitude]);
        assert_eq!(has(object), corrupted);
    }
    for oracle in [BEAR, SKULLDWELLER, HIVE] {
        assert!(!has(permanent(game, oracle)));
    }
    let tokens = mites(game);
    assert_eq!(tokens.len(), expected_tokens);
    for token in tokens {
        let current = game.current_characteristics(token).unwrap();
        assert_eq!(current.controller, Some(B));
        assert_eq!(current.colors.bits(), 0);
        assert_eq!(current.power.unwrap().get(), 1);
        assert_eq!(current.toughness.unwrap().get(), 1);
        for kind in ["Creature", "Artifact"] {
            let id = registries.card_types.id_for(kind).unwrap();
            assert!(current.type_line.card_types.contains(&id));
        }
        for subtype in ["Phyrexian", "Mite"] {
            let id = registries.subtypes.id_for(subtype).unwrap();
            assert!(current.type_line.subtypes.contains(&id));
        }
        let toxic: Vec<_> = current
            .abilities
            .iter()
            .flat_map(|id| catalog.toxic_values(catalog.ability(*id).unwrap()))
            .collect();
        assert_eq!(toxic, [1]);
        assert_eq!(has(token), corrupted);
    }
}

fn commit(game: &mut MagicEngine, id: &mut u64, actor: PlayerId, action: &MagicCommand) {
    let result = issued(game, id, actor, action);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn pass(game: &mut MagicEngine, id: &mut u64) {
    let result = crate::common::pass(game, id);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn advance(game: &mut MagicEngine, id: &mut u64, step: StepKind) {
    for _ in 0..32 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.step == Some(step) {
            return;
        }
        pass(game, id);
    }
    panic!("missing step {step:?}");
}

fn attack(game: &mut MagicEngine, id: &mut u64, actor: PlayerId, attackers: Vec<ObjectId>) {
    advance(game, id, StepKind::DeclareAttackers);
    commit(
        game,
        id,
        actor,
        &MagicCommand::DeclareAttackers {
            attackers,
            defender: if actor == A { B } else { A },
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
}

fn unblocked(game: &mut MagicEngine, id: &mut u64, defender: PlayerId) {
    advance(game, id, StepKind::DeclareBlockers);
    commit(
        game,
        id,
        defender,
        &MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    advance(game, id, StepKind::CombatDamage);
}

fn resolve_upkeep(game: &mut MagicEngine, id: &mut u64) {
    pass(game, id);
    pass(game, id);
    assert_eq!(life(game), [20, 19]);
    check_grant(game, false, 1);
}

fn reach_threshold(game: &mut MagicEngine, id: &mut u64) {
    let attackers = [SYPHONER, STALKER].map(|oracle| permanent(game, oracle));
    attack(game, id, B, attackers.to_vec());
    unblocked(game, id, A);
    assert_eq!(poison(game, A), 3);
    assert_eq!(life(game), [16, 19]);
    check_grant(game, true, 1);
}

fn play_corrupted(game: &mut MagicEngine, id: &mut u64) {
    check_grant(game, true, 1);
    let mite = mites(game)[0];
    let attacker = permanent(game, SKULLDWELLER);
    attack(game, id, A, vec![attacker]);
    advance(game, id, StepKind::DeclareBlockers);
    let before = game.state().canonical_hash();
    let illegal = MagicCommand::DeclareBlockers {
        blocks: vec![BlockAssignment {
            blocker: mite,
            attacker,
        }],
    };
    assert!(matches!(
        submit(game, id, B, illegal),
        MagicOutcome::Rejected(CommandRejection::IllegalBlocker)
    ));
    assert_eq!(game.state().canonical_hash(), before);
    // The legal block declaration has a new command payload.
    *id += 1;
    unblocked(game, id, B);
    assert_eq!(life(game), [16, 18]);
    assert_eq!(poison(game, B), 1);
    advance(game, id, StepKind::DeclareAttackers);
    assert_eq!(life(game), [16, 17]);
    check_grant(game, true, 2);
    let mut attackers = vec![mite];
    attackers.extend([STALKER, SYPHONER, BEAR].map(|oracle| permanent(game, oracle)));
    attack(game, id, B, attackers);
    unblocked(game, id, A);
    assert_eq!(life(game), [9, 22]);
    assert_eq!(poison(game, A), 7);
}

#[test]
fn upkeep_and_live_toxic_lifelink_continue_for_both_recipients() {
    let mut game = fixture();
    let mut id = 1;
    check_grant(&game, false, 0);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        check_grant(&copy, false, 0);
        attack(&mut copy, &mut 1, A, Vec::new());
    }
    attack(&mut game, &mut id, A, Vec::new());
    advance(&mut game, &mut id, StepKind::Upkeep);
    assert_eq!(life(&game), [20, 20]);
    assert!(mites(&game).is_empty());
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        resolve_upkeep(&mut copy, &mut 1);
    }
    resolve_upkeep(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        check_grant(&copy, false, 1);
        reach_threshold(&mut copy, &mut 1);
    }
    reach_threshold(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        play_corrupted(&mut copy, &mut 1);
    }
    play_corrupted(&mut game, &mut id);
}
