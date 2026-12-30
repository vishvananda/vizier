//! A counter is chosen at resolution, after the trigger's target is announced.
use super::test_support::{
    Driver, engine_with_cardpack_and_opening, node_fixture_pack, object_in, play_land,
};
use crate::state::{DecisionValue, ZoneKind};
use crate::{MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, Target};
use vizier_content_magic::CounterKind;
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OPPONENT: PlayerId = PlayerId(2);
const COURIER: &str = "a01746f3-8e6f-47ce-a95b-e44556d1f73e";
const DONOR: &str = "00000000-0000-4000-8000-000000015291";
const RECIPIENT: &str = "00000000-0000-4000-8000-000000015292";
const INSTANT: &str = "00000000-0000-4000-8000-000000015293";
const OPP_DONOR: &str = "00000000-0000-4000-8000-000000015295";
const PLUS_INSTANT: &str = "00000000-0000-4000-8000-000000015296";
const LAND: &str = "00000000-0000-4000-8000-000000015294";

fn game(donor_counters: u32, recipient_counters: u32) -> (MagicEngine, Driver) {
    let cards = [
        serde_json::json!({"oracle_id": COURIER, "name": "Aven Courier", "layout": "normal", "mana_cost": "{1}{U}", "type_line": "Creature — Bird Advisor", "oracle_text": "Flying\nWhenever this creature attacks, choose a counter on a permanent you control. Put a counter of that kind on target permanent you control if it doesn't have a counter of that kind on it.", "power": "1", "toughness": "1", "keywords": ["Flying"]}),
        serde_json::json!({"oracle_id": DONOR, "name": "Donor", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Bear", "oracle_text": "", "power": "2", "toughness": "2", "keywords": []}),
        serde_json::json!({"oracle_id": RECIPIENT, "name": "Recipient", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Bear", "oracle_text": "", "power": "2", "toughness": "2", "keywords": []}),
        serde_json::json!({"oracle_id": INSTANT, "name": "Counter Placement", "layout": "normal", "mana_cost": "{0}", "type_line": "Instant", "oracle_text": "Put a flying counter on target creature.", "keywords": []}),
        serde_json::json!({"oracle_id": OPP_DONOR, "name": "Opponent Donor", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Bear", "oracle_text": "", "power": "2", "toughness": "2", "keywords": []}),
        serde_json::json!({"oracle_id": PLUS_INSTANT, "name": "Plus Counter Placement", "layout": "normal", "mana_cost": "{0}", "type_line": "Instant", "oracle_text": "Put a +1/+1 counter on target creature.", "keywords": []}),
        serde_json::json!({"oracle_id": LAND, "name": "Basic Island", "layout": "normal", "type_line": "Basic Land — Island", "oracle_text": "", "keywords": []}),
    ];
    let source = cards
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let pack = node_fixture_pack(&source);
    let mut first = vec![LAND; 10];
    first.extend([
        COURIER,
        DONOR,
        RECIPIENT,
        LAND,
        LAND,
        PLUS_INSTANT,
        PLUS_INSTANT,
        PLUS_INSTANT,
        INSTANT,
    ]);
    let mut second = vec![LAND; 10];
    second.extend([
        OPP_DONOR,
        PLUS_INSTANT,
        LAND,
        LAND,
        LAND,
        LAND,
        LAND,
        LAND,
        LAND,
    ]);
    let mut engine = engine_with_cardpack_and_opening(MatchId([152; 16]), pack, &first, &second, 9);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    play_land(&mut engine, &mut driver, PLAYER, LAND);
    for oracle in [DONOR, RECIPIENT] {
        let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, oracle);
        driver.commit(&mut engine, PLAYER, MagicCommand::CastSpell { object });
        driver.resolve(&mut engine);
    }
    for (oracle, amount) in [(DONOR, donor_counters), (RECIPIENT, recipient_counters)] {
        for _ in 0..amount {
            let object = battlefield(&engine, oracle);
            put_plus_counter(&mut engine, &mut driver, PLAYER, object);
        }
    }
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    play_land(&mut engine, &mut driver, OPPONENT, LAND);
    let object = object_in(&engine, Some(OPPONENT), ZoneKind::Hand, OPP_DONOR);
    driver.commit(&mut engine, OPPONENT, MagicCommand::CastSpell { object });
    driver.resolve(&mut engine);
    let opponent_donor = battlefield(&engine, OPP_DONOR);
    put_plus_counter(&mut engine, &mut driver, OPPONENT, opponent_donor);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    play_land(&mut engine, &mut driver, PLAYER, LAND);
    let lands: Vec<_> = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.owner(*object) == Some(PLAYER)
                && engine.card_definition(*object) == engine.card_pack().id_for_oracle(LAND)
        })
        .collect();
    assert_eq!(lands.len(), 2);
    for source in lands {
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        );
    }
    let courier = object_in(&engine, Some(PLAYER), ZoneKind::Hand, COURIER);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: courier },
    );
    driver.resolve(&mut engine);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    play_land(&mut engine, &mut driver, OPPONENT, LAND);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    (engine, driver)
}

fn put_plus_counter(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    player: PlayerId,
    target: ObjectId,
) {
    let spell = object_in(engine, Some(player), ZoneKind::Hand, PLUS_INSTANT);
    driver.cast_target(engine, player, spell, Target::Object(target));
    driver.resolve(engine);
}

fn battlefield(engine: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(engine, None, ZoneKind::Battlefield, oracle)
}

fn counters(engine: &MagicEngine, object: ObjectId, kind: CounterKind) -> i64 {
    engine
        .state
        .objects()
        .get(object)
        .expect("object")
        .counters
        .get(&super::counter_kind::kind_id(kind))
        .map_or(0, |count| count.get())
}

fn attack_and_announce(engine: &mut MagicEngine, driver: &mut Driver, target: ObjectId) {
    driver.enter_main(engine);
    let courier = object_in(engine, None, ZoneKind::Battlefield, COURIER);
    driver.enter_attack_declaration(engine);
    let outcome = driver.submit(
        engine,
        PLAYER,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![courier],
            defender: OPPONENT,
            bands: Vec::new(),
        },
        String::new(),
    );
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ),
        "{outcome:?}"
    );
    let target_choice = engine
        .pending_target_decision()
        .expect("target during trigger placement");
    assert_eq!(
        (target_choice.player, target_choice.authority),
        (PLAYER, PLAYER)
    );
    assert!(
        target_choice
            .choose_single(Target::Object(battlefield(engine, OPP_DONOR)))
            .is_none()
    );
    assert!(engine.pending_object_group_decision().is_none());
    assert!(engine.pending_value_decision().is_none());
    let answer = target_choice
        .choose_single(Target::Object(target))
        .expect("controlled permanent");
    driver.next_command = engine.pending_command_id().expect("placement command").0;
    driver.commit(engine, PLAYER, answer);
    assert_eq!(engine.stack_objects().len(), 1);
}

fn begin_resolution(engine: &mut MagicEngine, driver: &mut Driver) -> MagicOutcome {
    for _ in 0..4 {
        let result = driver.pass_holder(engine);
        if !matches!(result, MagicOutcome::Committed(_)) || engine.stack_objects().is_empty() {
            return result;
        }
    }
    panic!("resolution did not finish or request a choice")
}

fn choose_counter(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    donor: ObjectId,
    kind: CounterKind,
) {
    let donor_choice = engine
        .pending_object_group_decision()
        .expect("choose a donor");
    assert_eq!(
        (donor_choice.player, donor_choice.authority),
        (PLAYER, PLAYER)
    );
    assert_eq!((donor_choice.minimum, donor_choice.maximum), (1, 1));
    assert!(donor_choice.choose(Vec::new()).is_none());
    assert!(donor_choice.candidates.contains(&donor));
    assert!(
        !donor_choice
            .candidates
            .contains(&battlefield(engine, OPP_DONOR))
    );
    assert!(engine.project(PLAYER).object_group.is_some());
    assert!(engine.project(OPPONENT).object_group.is_none());
    driver.next_command = engine.pending_command_id().expect("resolution command").0;
    let answer = donor_choice.choose(vec![donor]).expect("offered donor");
    driver.checkpoint(engine);
    let rejected = driver.submit(engine, OPPONENT, answer.clone(), String::new());
    assert!(
        matches!(rejected, MagicOutcome::Rejected(_)),
        "{rejected:?}"
    );
    assert_eq!(engine.pending_object_group_decision(), Some(donor_choice));
    let outcome = driver.submit(engine, PLAYER, answer, String::new());
    assert!(
        matches!(outcome, MagicOutcome::SuspendedValueChoice(_))
            || engine.pending_value_decision().is_some(),
        "{outcome:?}"
    );
    let choice = engine
        .pending_value_decision()
        .expect("choose the counter kind");
    assert_eq!((choice.player, choice.authority), (PLAYER, PLAYER));
    assert!(engine.project(PLAYER).value_choice.is_some());
    assert!(engine.project(OPPONENT).value_choice.is_none());
    let value = DecisionValue::CounterKind(super::counter_kind::kind_id(kind));
    assert!(choice.candidates.contains(&value));
    if counters(engine, donor, CounterKind::Flying) > 0 {
        assert!(choice.candidates.contains(&DecisionValue::CounterKind(
            super::counter_kind::kind_id(CounterKind::Flying),
        )));
    }
    if counters(engine, donor, CounterKind::PlusOnePlusOne) > 0 {
        assert!(choice.candidates.contains(&DecisionValue::CounterKind(
            super::counter_kind::kind_id(CounterKind::PlusOnePlusOne),
        )));
    }
    let answer = MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value,
    };
    driver.checkpoint(engine);
    let rejected = driver.submit(engine, OPPONENT, answer.clone(), String::new());
    assert!(
        matches!(rejected, MagicOutcome::Rejected(_)),
        "{rejected:?}"
    );
    assert_eq!(engine.pending_value_decision(), Some(choice));
    driver.commit(engine, PLAYER, answer);
    assert!(engine.pending_object_group_decision().is_none());
    assert!(engine.pending_value_decision().is_none());
}

#[test]
fn resolution_uses_current_donor_and_does_not_prefilter_kinds() {
    for (same, already_present, chosen) in [
        (false, false, CounterKind::Flying),
        (false, true, CounterKind::PlusOnePlusOne),
        (true, false, CounterKind::PlusOnePlusOne),
    ] {
        let (mut engine, mut driver) = game(1, u32::from(already_present));
        let donor = battlefield(&engine, DONOR);
        let recipient = if same {
            donor
        } else {
            battlefield(&engine, RECIPIENT)
        };
        attack_and_announce(&mut engine, &mut driver, recipient);
        let instant = object_in(&engine, Some(PLAYER), ZoneKind::Hand, INSTANT);
        driver.cast_target(&mut engine, PLAYER, instant, Target::Object(donor));
        driver.resolve(&mut engine);
        assert_eq!(counters(&engine, donor, CounterKind::Flying), 1);
        let before = counters(&engine, recipient, chosen);
        let outcome = begin_resolution(&mut engine, &mut driver);
        assert!(
            matches!(outcome, MagicOutcome::SuspendedObjectGroup(_))
                || engine.pending_object_group_decision().is_some(),
            "{outcome:?}"
        );
        if before > 0 {
            assert!(
                engine
                    .pending_object_group_decision()
                    .expect("donor choice")
                    .candidates
                    .contains(&recipient)
            );
        }
        choose_counter(&mut engine, &mut driver, donor, chosen);
        assert_eq!(
            counters(&engine, recipient, chosen),
            before + i64::from(before == 0)
        );
        assert_eq!(counters(&engine, donor, CounterKind::Flying), 1);
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("replay"),
            engine.state
        );
    }
}

#[test]
fn empty_controlled_pool_has_no_resolution_decisions() {
    let (mut engine, mut driver) = game(0, 0);
    let recipient = battlefield(&engine, RECIPIENT);
    attack_and_announce(&mut engine, &mut driver, recipient);
    let outcome = begin_resolution(&mut engine, &mut driver);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.pending_object_group_decision().is_none());
    assert!(engine.pending_value_decision().is_none());
    assert!(engine.stack_objects().is_empty());
    assert_eq!(counters(&engine, recipient, CounterKind::PlusOnePlusOne), 0);
}

#[test]
fn donor_eligibility_is_evaluated_after_trigger_placement() {
    let (mut engine, mut driver) = game(0, 0);
    let donor = battlefield(&engine, DONOR);
    let recipient = battlefield(&engine, RECIPIENT);
    attack_and_announce(&mut engine, &mut driver, recipient);
    assert_eq!(counters(&engine, donor, CounterKind::PlusOnePlusOne), 0);
    let instant = object_in(&engine, Some(PLAYER), ZoneKind::Hand, PLUS_INSTANT);
    driver.cast_target(&mut engine, PLAYER, instant, Target::Object(donor));
    driver.resolve(&mut engine);
    assert_eq!(counters(&engine, donor, CounterKind::PlusOnePlusOne), 1);
    let outcome = begin_resolution(&mut engine, &mut driver);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectGroup(_))
            || engine.pending_object_group_decision().is_some(),
        "{outcome:?}"
    );
    choose_counter(&mut engine, &mut driver, donor, CounterKind::PlusOnePlusOne);
    assert_eq!(counters(&engine, recipient, CounterKind::PlusOnePlusOne), 1);
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("replay"),
        engine.state
    );
}
