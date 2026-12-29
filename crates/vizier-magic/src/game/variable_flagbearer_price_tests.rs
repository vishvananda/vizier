//! X affordability must use a target that the caster is allowed to choose.
use super::test_support::{Driver, object_in};
use super::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard,
    PuzzleSetup, Target,
};
use crate::{
    CardPack,
    state::{ObjectRole, ZoneKind},
};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const RULE: &str = "00000000-0000-4000-8000-000000036201";
const FLAG_ZERO: &str = "00000000-0000-4000-8000-000000036202";
const FLAG_TWO: &str = "00000000-0000-4000-8000-000000036203";
const OTHER: &str = "00000000-0000-4000-8000-000000036204";
const SPELL: &str = "00000000-0000-4000-8000-000000036205";
const MILL: &str = "00000000-0000-4000-8000-000000036206";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn fixture(mana: usize) -> (MagicEngine, Driver) {
    let sources = [
        serde_json::json!({"oracle_id":RULE,"name":"Generic Target Requirement","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"While an opponent is choosing targets as part of casting a spell they control or activating an ability they control, that player must choose at least one Flagbearer on the battlefield if able."}),
        serde_json::json!({"oracle_id":FLAG_ZERO,"name":"Generic Zero Flagbearer","layout":"normal","mana_cost":"{0}","type_line":"Creature — Flagbearer","power":"2","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":FLAG_TWO,"name":"Generic Two Flagbearer","layout":"normal","mana_cost":"{2}","type_line":"Creature — Flagbearer","power":"2","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":OTHER,"name":"Generic Other Creature","layout":"normal","mana_cost":"{2}","type_line":"Creature","power":"2","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":SPELL,"name":"Generic Variable Control","layout":"normal","mana_cost":"{X}{U}{U}{U}","type_line":"Instant","oracle_text":"This spell costs {3} less to cast if it targets a creature whose controller has eight or more cards in their graveyard.\nGain control of target creature with mana value X."}),
        serde_json::json!({"oracle_id":MILL,"name":"Generic Mill","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Each opponent mills eight cards."}),
        serde_json::json!({"oracle_id":ISLAND,"name":"Island","layout":"normal","mana_cost":"","type_line":"Basic Land — Island","oracle_text":"({T}: Add {U}.)","produced_mana":["U"]}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    let pack = CardPack::from_json_lines(&sources).unwrap();
    let mut rows = vec![
        (RULE, A, ZoneKind::Battlefield),
        (FLAG_ZERO, A, ZoneKind::Battlefield),
        (FLAG_TWO, A, ZoneKind::Battlefield),
        (OTHER, B, ZoneKind::Battlefield),
        (MILL, A, ZoneKind::Hand),
        (SPELL, B, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n(
        (ISLAND, B, ZoneKind::Battlefield),
        mana,
    ));
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Library), 4));
    rows.extend(std::iter::repeat_n((ISLAND, B, ZoneKind::Library), 8));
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
        MatchId([62; 16]),
        [62; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let mill = object_in(&engine, Some(A), ZoneKind::Hand, MILL);
    driver.commit(&mut engine, A, MagicCommand::CastSpell { object: mill });
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(B)))
            .len(),
        8
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(A)))
            .len()
            < 8
    );
    driver.commit(&mut engine, A, MagicCommand::PassPriority);
    let islands = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.card_definition(*object) == engine.card_pack().id_for_oracle(ISLAND)
        })
        .collect::<Vec<_>>();
    assert_eq!(islands.len(), mana);
    for island in islands {
        driver.commit(
            &mut engine,
            B,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: island,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        );
    }
    (engine, driver)
}

#[test]
fn x_price_requires_a_payable_compulsory_target() {
    for mana in [3, 5] {
        let (mut engine, mut driver) = fixture(mana);
        let spell = object_in(&engine, Some(B), ZoneKind::Hand, SPELL);
        let outcome = driver.submit(
            &mut engine,
            B,
            MagicCommand::CastSpell { object: spell },
            String::new(),
        );
        let MagicOutcome::SuspendedVariables(variables) = outcome else {
            panic!("X announcement: {outcome:?}");
        };
        assert!(variables.choose_x(0_i64.into()).is_some());
        assert_eq!(variables.choose_x(2_i64.into()).is_some(), mana == 5);
        if mana == 3 {
            continue;
        }
        let outcome = driver.submit(
            &mut engine,
            B,
            variables.choose_x(2_i64.into()).unwrap(),
            String::new(),
        );
        let MagicOutcome::Suspended(targets) = outcome else {
            panic!("target announcement: {outcome:?}");
        };
        let other = object_in(&engine, None, ZoneKind::Battlefield, OTHER);
        let flag = object_in(&engine, None, ZoneKind::Battlefield, FLAG_TWO);
        let mut invalid = engine.clone();
        assert_eq!(
            invalid.submit(
                driver.meta(&engine, B),
                targets.choose_single(Target::Object(other)).unwrap()
            ),
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        );
        driver.commit(
            &mut engine,
            B,
            targets.choose_single(Target::Object(flag)).unwrap(),
        );
        let spell = object_in(&engine, None, ZoneKind::Stack, SPELL);
        let ObjectRole::Spell(spell) = &engine.state.objects().get(spell).unwrap().role else {
            panic!("expected the paid spell on the stack");
        };
        assert_eq!(
            spell
                .payment
                .payments
                .iter()
                .map(|p| p.amount.get())
                .sum::<i64>(),
            5
        );
        driver.resolve(&mut engine);
        assert_eq!(engine.controller(flag), Some(B));
        assert_eq!(engine.controller(other), Some(B));
    }
}
