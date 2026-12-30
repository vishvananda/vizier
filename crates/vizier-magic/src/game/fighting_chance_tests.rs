//! Two called flips protect only against the winning blocker's combat damage.
use super::test_support::{Driver, node_fixture_pack, object_in};
use crate::state::{
    CREATED_DAMAGE_EFFECT_PREDICATE, DecisionValue, EffectKind, MagicEventKind, ObjectReference,
    ObjectRole, StepKind, TypedValue, ZoneKind,
};
use crate::{
    BlockAssignment, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard,
    PuzzleSetup,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CHANCE: &str = "fece632b-d8d5-4d3d-a4a7-643293b67538";
const SPIDER: &str = "e740ce2f-2134-473c-afa1-1b6d2d1e38ef";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const CARDS: &str = concat!(
    r#"{"oracle_id":"fece632b-d8d5-4d3d-a4a7-643293b67538","name":"Fighting Chance","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"For each blocking creature, flip a coin. If you win the flip, prevent all combat damage that would be dealt by that creature this turn."}"#,
    "\n",
    r#"{"oracle_id":"e740ce2f-2134-473c-afa1-1b6d2d1e38ef","name":"Giant Spider","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Spider","oracle_text":"Reach (This creature can block creatures with flying.)","power":"2","toughness":"4","keywords":["Reach"]}"#,
    "\n",
    r#"{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"342199e0-15b6-4824-83da-25caef2592b3","name":"Hill Giant","layout":"normal","mana_cost":"{3}{R}","type_line":"Creature — Giant","oracle_text":"","power":"3","toughness":"3"}"#,
    "\n",
    r#"{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","produced_mana":["R"]}"#,
);

fn combat() -> (MagicEngine, Driver, [ObjectId; 2], [ObjectId; 2]) {
    let pack = node_fixture_pack(CARDS);
    let mut rows = vec![
        (CHANCE, A, ZoneKind::Hand),
        (SPIDER, A, ZoneKind::Battlefield),
        (SPIDER, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (GIANT, B, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            6,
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
    let mut engine = MagicEngine::new_puzzle(
        MatchId([181; 16]),
        [181; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let spider = engine.card_pack().id_for_oracle(SPIDER).unwrap();
    let attackers: Vec<_> = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|id| engine.card_definition(*id) == Some(spider))
        .collect();
    let [first, second] = attackers.as_slice() else {
        panic!("two attackers")
    };
    let attackers = [*first, *second];
    let blockers = [
        object_in(&engine, None, ZoneKind::Battlefield, BEAR),
        object_in(&engine, None, ZoneKind::Battlefield, GIANT),
    ];
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        A,
        MagicCommand::DeclareAttackers {
            attackers: attackers.to_vec(),
            defender: B,
            bands: vec![],
            attacker_defenders: vec![],
        },
    );
    while engine.active_flow().turn.step != Some(StepKind::DeclareBlockers) {
        driver.pass_window(&mut engine);
    }
    driver.commit(
        &mut engine,
        B,
        MagicCommand::DeclareBlockers {
            blocks: vec![
                BlockAssignment {
                    attacker: attackers[0],
                    blocker: blockers[0],
                },
                BlockAssignment {
                    attacker: attackers[1],
                    blocker: blockers[1],
                },
            ],
        },
    );
    let mountain = object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN);
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: mountain,
                ability_ordinal: 0,
                mana_kind: None,
                counters_removed: None,
                sacrifice: None,
            },
        },
    );
    let spell = object_in(&engine, Some(A), ZoneKind::Hand, CHANCE);
    driver.commit(&mut engine, A, MagicCommand::CastSpell { object: spell });
    // The spell's resolution may cross more than one priority window before
    // the called-coin continuation is exposed. Stop exactly at the choice.
    for _ in 0..8 {
        if engine.pending_value_decision().is_some() {
            break;
        }
        assert_eq!(
            engine.active_flow().turn.step,
            Some(StepKind::DeclareBlockers)
        );
        let outcome = driver.pass_holder(&mut engine);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "priority before first called coin: {outcome:?}"
        );
    }
    assert!(
        engine.pending_value_decision().is_some(),
        "first called coin"
    );
    (engine, driver, attackers, blockers)
}

fn call(engine: &mut MagicEngine, driver: &mut Driver, heads: bool) {
    let choice = engine.pending_value_decision().expect("called coin");
    assert_eq!(choice.authority, A);
    assert_eq!(choice.player, A);
    driver.next_command = engine.pending_command_id().unwrap().0;
    let outcome = driver.submit(
        engine,
        A,
        MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Bool(heads),
        },
        String::new(),
    );
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "coin continuation: {outcome:?}"
    );
    if matches!(outcome, MagicOutcome::Committed(_)) {
        driver.next_command += 1;
    }
}

fn marked(engine: &MagicEngine, object: ObjectId) -> i64 {
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(object).unwrap().role else {
        panic!("surviving attacker")
    };
    permanent.damage.marked.get()
}

#[test]
fn fighting_chance_uses_each_called_coin_for_its_own_blocker() {
    let (waiting, _, attackers, blockers) = combat();
    let mut saw_first_win = false;
    let mut saw_second_win = false;
    for calls in [[false, false], [false, true], [true, false], [true, true]] {
        let mut engine = waiting.clone();
        let mut driver = Driver::new();
        call(&mut engine, &mut driver, calls[0]);
        assert!(
            engine.pending_value_decision().is_some(),
            "second independent call"
        );
        driver.checkpoint(&engine);
        call(&mut engine, &mut driver, calls[1]);
        assert!(engine.pending_value_decision().is_none());
        let flips: Vec<_> = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .filter_map(|event| match &event.kind {
                MagicEventKind::CalledCoinFlip(flip) => Some(**flip),
                _ => None,
            })
            .collect();
        assert_eq!(flips.len(), 2);
        assert_eq!([flips[0].call_heads, flips[1].call_heads], calls);
        // Each blocker starts a separate one-coin instruction.
        assert_eq!([flips[0].ordinal, flips[1].ordinal], [1, 1]);
        assert_ne!(flips[0].random, flips[1].random);
        assert!(flips.iter().all(|flip| flip.player == A));
        if flips[0].won() == flips[1].won() {
            continue;
        }
        saw_first_win |= flips[0].won();
        saw_second_win |= flips[1].won();
        let mut last_flip = None;
        let mut winning_sources = Vec::new();
        for event in engine.batches().iter().flat_map(|batch| &batch.events) {
            match &event.kind {
                MagicEventKind::CalledCoinFlip(flip) => last_flip = Some(flip.won()),
                MagicEventKind::EffectCreated(effect)
                    if matches!(&effect.kind, EffectKind::Prevention(prevention)
                        if prevention.predicate == Some(CREATED_DAMAGE_EFFECT_PREDICATE)) =>
                {
                    assert_eq!(last_flip, Some(true));
                    // A described damage effect binds its source after four tags.
                    assert_eq!(effect.captured.len(), 10);
                    let TypedValue::Object(ObjectReference::Live(source)) = &effect.captured[4]
                    else {
                        panic!("one exact blocker source")
                    };
                    winning_sources.push(*source);
                }
                _ => {}
            }
        }
        let [winner] = winning_sources.as_slice() else {
            panic!("one winning blocker shield")
        };
        assert!(blockers.contains(winner));
        for _ in 0..10 {
            if engine.active_flow().turn.step == Some(StepKind::EndOfCombat) {
                break;
            }
            driver.pass_window(&mut engine);
        }
        assert_eq!(engine.active_flow().turn.step, Some(StepKind::EndOfCombat));
        if *winner == blockers[0] {
            assert_eq!(
                [marked(&engine, attackers[0]), marked(&engine, attackers[1])],
                [0, 3]
            );
        } else {
            assert_eq!(
                [marked(&engine, attackers[0]), marked(&engine, attackers[1])],
                [2, 0]
            );
        }
        assert_eq!(engine.player(A).unwrap().life.get(), 20);
        assert_eq!(engine.player(B).unwrap().life.get(), 20);
    }
    assert!(
        saw_first_win && saw_second_win,
        "both independent win/loss orders"
    );
}
