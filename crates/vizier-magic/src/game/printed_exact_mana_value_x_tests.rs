//! A printed exact-mana-value target bounds the X announcement to payable values.
use super::in_flight::InFlightSubject;
use super::test_support::{
    Driver, MOUNTAIN, engine_with_cardpack_and_opening, node_fixture_pack, object_in,
    pay_with_floating, play_land,
};
use super::{MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, Target};
use crate::state::{VariableId, ZoneKind};
use vizier_content_magic::{
    NumberExpr, NumberVariable, TargetChooser, TargetComparison, TargetNumericComparison,
    TargetNumericValue, TargetObjectRole, TargetPredicate,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const DETONATE: &str = "daa90a75-c600-41bd-9311-ec21cf51480b";
const ORNITHOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const MILLSTONE: &str = "3212e47a-5492-4c50-9d4a-6ea562f1a6e1";

fn mountains(engine: &MagicEngine) -> Vec<ObjectId> {
    let definition = engine.card_pack().id_for_oracle(MOUNTAIN);
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.owner(*object) == Some(PLAYER) && engine.card_definition(*object) == definition
        })
        .collect()
}

fn float_mountains(engine: &mut MagicEngine, driver: &mut Driver, sources: &[ObjectId]) {
    for &source in sources {
        driver.commit(
            engine,
            PLAYER,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: None,
                    counters_removed: None,
                    sacrifice: None,
                },
            },
        );
    }
}

fn next_own_main(engine: &mut MagicEngine, driver: &mut Driver) {
    driver.finish_turn(engine);
    driver.finish_turn(engine);
    driver.enter_main(engine);
    assert_eq!(engine.active_player(), Some(PLAYER));
}

fn board() -> (MagicEngine, Driver) {
    // Start both players with four cards. The next draws supply
    // Mountains while the opponent stays within the hand limit.
    let mut deck = vec![MOUNTAIN; 20];
    deck.extend([DETONATE, ORNITHOPTER, MILLSTONE, MOUNTAIN]);
    let mut engine = engine_with_cardpack_and_opening(
        MatchId([94; 16]),
        node_fixture_pack(include_str!("printed_exact_mana_value_x_sources.jsonl")),
        &deck,
        &[MOUNTAIN; 24],
        4,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    assert_eq!(engine.active_player(), Some(PLAYER));
    play_land(&mut engine, &mut driver, PLAYER, MOUNTAIN);
    let thopter = object_in(&engine, Some(PLAYER), ZoneKind::Hand, ORNITHOPTER);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: thopter },
    );
    driver.resolve(&mut engine);
    next_own_main(&mut engine, &mut driver);
    play_land(&mut engine, &mut driver, PLAYER, MOUNTAIN);
    next_own_main(&mut engine, &mut driver);
    play_land(&mut engine, &mut driver, PLAYER, MOUNTAIN);
    let sources = mountains(&engine);
    assert_eq!(sources.len(), 3);
    float_mountains(&mut engine, &mut driver, &sources);
    let millstone = object_in(&engine, Some(PLAYER), ZoneKind::Hand, MILLSTONE);
    // All three sources were named above; this cast spends exactly two floating mana.
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: millstone },
    );
    driver.resolve(&mut engine);
    (engine, driver)
}

fn announce(engine: &mut MagicEngine, driver: &mut Driver) -> super::PendingVariableDecision {
    let spell = object_in(engine, Some(PLAYER), ZoneKind::Hand, DETONATE);
    let subject = InFlightSubject::Cast(spell);
    let ability = engine
        .ability_for_subject(subject)
        .expect("printed spell ability");
    assert!(ability.mode_choice.is_none());
    assert!(ability.additional_costs.is_empty());
    assert!(ability.variable_maximum.is_none());
    let [target] = ability.targets.as_slice() else {
        panic!("one target")
    };
    assert_eq!((target.minimum, target.maximum), (1, 1));
    assert_eq!(target.chooser, TargetChooser::AbilityController);
    assert!(target.maximum_source_counter.is_none());
    assert!(matches!(
        &target.predicate,
        TargetPredicate::ObjectNumericComparison(TargetNumericComparison {
            role: TargetObjectRole::Permanent,
            required_types,
            value: TargetNumericValue::ManaValue,
            comparison: TargetComparison::Equal,
            operand: NumberExpr::Variable(NumberVariable::ChosenX),
        }) if required_types.len() == 1
    ));
    assert!(engine.exact_mana_value_target(subject));
    let outcome = driver.submit(
        engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    let MagicOutcome::SuspendedVariables(choice) = outcome else {
        panic!("X decision: {outcome:?}")
    };
    assert_eq!(choice.authority, PLAYER);
    choice
}

#[test]
fn detonate_offers_only_payable_exact_values_and_resumes_each_choice() {
    let (mut engine, mut driver) = board();
    let limited = announce(&mut engine, &mut driver);
    assert_eq!(limited.variables.len(), 1);
    assert_eq!(limited.variables[0].allowed_values, vec![0_i64.into()]);
    assert!(limited.choose_x(2_i64.into()).is_none());
    // Cancel this announcement before making the full three mana available.
    let cancelled = driver.submit(&mut engine, PLAYER, limited.cancel(), String::new());
    assert!(matches!(cancelled, MagicOutcome::DecisionAborted));
    driver.next_command += 1;
    next_own_main(&mut engine, &mut driver);
    let sources = mountains(&engine);
    float_mountains(&mut engine, &mut driver, &sources);
    let choice = announce(&mut engine, &mut driver);
    assert_eq!(choice.variables.len(), 1);
    assert_eq!(choice.variables[0].id, VariableId(0));
    assert_eq!(
        choice.variables[0].allowed_values,
        vec![0_i64.into(), 2_i64.into()]
    );
    assert!(choice.choose_x(1_i64.into()).is_none());
    assert!(choice.choose_x(3_i64.into()).is_none());

    let mut forged_game = engine.clone();
    let mut forged_driver = Driver::new();
    forged_driver.next_command = driver.next_command;
    let forged = MagicCommand::ChooseVariables {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        variables: vec![crate::VariableSelection {
            variable: VariableId(0),
            value: 1_i64.into(),
        }],
    };
    let outcome = forged_driver.submit(&mut forged_game, PLAYER, forged, String::new());
    assert!(
        matches!(outcome, MagicOutcome::Rejected(_)),
        "forged gap: {outcome:?}"
    );

    for (x, target_name, other_name) in [
        (0_i64, ORNITHOPTER, MILLSTONE),
        (2_i64, MILLSTONE, ORNITHOPTER),
    ] {
        let mut branch = engine.clone();
        let mut branch_driver = Driver::new();
        branch_driver.next_command = driver.next_command;
        let outcome = branch_driver.submit(
            &mut branch,
            PLAYER,
            choice.choose_x(x.into()).unwrap(),
            String::new(),
        );
        let MagicOutcome::Suspended(targets) = outcome else {
            panic!("target decision: {outcome:?}")
        };
        let target = object_in(&branch, None, ZoneKind::Battlefield, target_name);
        let other = object_in(&branch, None, ZoneKind::Battlefield, other_name);
        assert!(targets.choose_single(Target::Object(other)).is_none());
        let land = mountains(&branch)[0];
        assert!(targets.choose_single(Target::Object(land)).is_none());
        let outcome = branch_driver.submit(
            &mut branch,
            PLAYER,
            targets.choose_single(Target::Object(target)).unwrap(),
            String::new(),
        );
        assert!(
            matches!(outcome, MagicOutcome::SuspendedPayment(_)),
            "payment: {outcome:?}"
        );
        let paid = pay_with_floating(&mut branch, outcome, |engine, command| {
            branch_driver.submit(engine, PLAYER, command, String::new())
        });
        assert!(
            matches!(paid, MagicOutcome::Committed(_)),
            "payment: {paid:?}"
        );
        branch_driver.next_command += 1;
        branch_driver.resolve(&mut branch);
        object_in(&branch, Some(PLAYER), ZoneKind::Graveyard, target_name);
        object_in(&branch, None, ZoneKind::Battlefield, other_name);
    }
}
