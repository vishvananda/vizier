//! A printed energy cost is paid atomically when its ability is activated.
use super::test_support::{
    CARDS, Driver, FOREST, assert_recipient_roots, node_fixture_pack, setup_battlefield_with_pack,
};
use crate::state::{ObjectRole, RuleTag, RulesSource, TargetRef};
use crate::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, Target};
use vizier_core::{MatchId, ObjectId, PlayerId};

const TURRET: &str = "14d71432-c2e6-4c81-92ef-cf98e1fcf5f8";
const PLAYER: PlayerId = PlayerId(1);
const OPPONENT: PlayerId = PlayerId(2);

fn game(amount: i64, seed: u8) -> (MagicEngine, Driver, ObjectId) {
    let card = serde_json::json!({
        "oracle_id": TURRET, "name":"Consulate Turret", "layout":"normal", "mana_cost":"{3}",
        "type_line":"Artifact", "keywords":[],
        "oracle_text":"{T}: You get {E} (an energy counter).\n{T}, Pay {E}{E}{E}: This artifact deals 2 damage to target player or planeswalker."
    });
    let forest = CARDS.lines().find(|line| line.contains(FOREST)).unwrap();
    let pack = node_fixture_pack(&format!("{card}\n{forest}"));
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield_with_pack(MatchId([seed; 16]), pack, &[TURRET], &[]);
    driver.enter_main(&mut engine);
    let mut events = Vec::new();
    super::source_counter::change_target(
        &engine,
        &TargetRef::Player(PLAYER),
        vizier_content_magic::CounterKind::Energy.runtime_tag(),
        amount,
        &mut events,
    )
    .unwrap();
    assert!(matches!(
        engine.commit(
            driver.meta(&engine, PLAYER),
            RulesSource::Rule(RuleTag(999)),
            events
        ),
        MagicOutcome::Committed(_)
    ));
    driver.next_command += 1;
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    (engine, driver, first[0])
}

fn activate(source: ObjectId) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 1,
        },
    }
}
fn energy(engine: &MagicEngine) -> i64 {
    engine
        .player(PLAYER)
        .unwrap()
        .counters
        .get(&super::counter_kind::ENERGY_COUNTER)
        .map_or(0, |value| value.get())
}
fn tapped(engine: &MagicEngine, source: ObjectId) -> bool {
    matches!(&engine.state.objects().get(source).unwrap().role, ObjectRole::Permanent(permanent) if permanent.tapped)
}

#[test]
fn printed_energy_activation_is_atomic_and_restores_for_both_recipients() {
    let (mut short, mut short_driver, short_source) = game(2, 0xb1);
    let before = short.state().canonical_hash();
    let first = short_driver.submit(&mut short, PLAYER, activate(short_source), String::new());
    let outcome = match first {
        MagicOutcome::Suspended(decision) => short_driver.submit(
            &mut short,
            PLAYER,
            decision.choose_single(Target::Player(OPPONENT)).unwrap(),
            String::new(),
        ),
        other => other,
    };
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    assert_eq!(short.state().canonical_hash(), before);
    assert_eq!(energy(&short), 2);
    assert!(!tapped(&short, short_source));
    assert_recipient_roots(&short);

    let (mut engine, mut driver, source) = game(4, 0xb2);
    let MagicOutcome::Suspended(decision) =
        driver.submit(&mut engine, PLAYER, activate(source), String::new())
    else {
        panic!("target selection")
    };
    driver.commit(
        &mut engine,
        PLAYER,
        decision.choose_single(Target::Player(OPPONENT)).unwrap(),
    );
    assert!(tapped(&engine, source));
    assert_eq!(energy(&engine), 1);
    assert_eq!(engine.player(OPPONENT).unwrap().life.get(), 20);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(engine.player(OPPONENT).unwrap().life.get(), 18);
    assert_recipient_roots(&engine);
}

#[test]
fn energy_cost_respects_earlier_planned_payments() {
    let (engine, _, _) = game(4, 0xb3);
    let mut earlier = Vec::new();
    super::source_counter::change_target(
        &engine,
        &TargetRef::Player(PLAYER),
        vizier_content_magic::CounterKind::Energy.runtime_tag(),
        -2,
        &mut earlier,
    )
    .unwrap();
    assert!(
        super::player_counter_cost::plan(
            &engine,
            PLAYER,
            vizier_content_magic::CounterKind::Energy,
            &[3],
            &earlier
        )
        .is_none()
    );
    let paid = super::player_counter_cost::plan(
        &engine,
        PLAYER,
        vizier_content_magic::CounterKind::Energy,
        &[2],
        &earlier,
    )
    .unwrap();
    assert!(
        matches!(paid.as_slice(), [crate::state::MagicEventKind::PlayerCounterChanged { before, after, .. }] if before.get() == 2 && after.get() == 0)
    );
}

#[test]
fn energy_cost_on_mana_ability_is_paid_before_mana_is_added() {
    const SERVANT: &str = "df1a8846-b4da-4e9b-8cf3-ee687e4c606b";
    let card = serde_json::json!({
        "oracle_id":SERVANT, "name":"Servant of the Conduit", "layout":"normal", "mana_cost":"{1}{G}",
        "type_line":"Creature — Elf Druid", "power":"2", "toughness":"2", "keywords":[],
        "oracle_text":"When this creature enters, you get {E}{E} (two energy counters).\n{T}, Pay {E}: Add one mana of any color."
    });
    let forest = CARDS.lines().find(|line| line.contains(FOREST)).unwrap();
    let pack = node_fixture_pack(&format!("{card}\n{forest}"));
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield_with_pack(MatchId([0xb4; 16]), pack, &[SERVANT], &[]);
    driver.enter_main(&mut engine);
    let mut events = Vec::new();
    super::source_counter::change_target(
        &engine,
        &TargetRef::Player(PLAYER),
        vizier_content_magic::CounterKind::Energy.runtime_tag(),
        1,
        &mut events,
    )
    .unwrap();
    assert!(matches!(
        engine.commit(
            driver.meta(&engine, PLAYER),
            RulesSource::Rule(RuleTag(999)),
            events
        ),
        MagicOutcome::Committed(_)
    ));
    driver.next_command += 1;
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source: first[0],
                ability_ordinal: 1,
                mana_kind: Some(crate::state::ManaKind::Green.into()),
                counters_removed: None,
                sacrifice: None,
            },
        },
    );
    assert!(tapped(&engine, first[0]));
    assert_eq!(energy(&engine), 0);
    assert!(
        engine
            .player(PLAYER)
            .unwrap()
            .mana
            .iter()
            .any(|unit| unit.kind == crate::state::ManaKind::Green)
    );
    assert_recipient_roots(&engine);
}
