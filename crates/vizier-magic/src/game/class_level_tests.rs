use super::*;
use crate::game::test_support::{Driver, move_to_zone};
use crate::{AbilityActivation, CardPack, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};
const SOURCE: &str = "00000000-0000-4000-8000-000000000716";
const CREATURE: &str = "00000000-0000-4000-8000-000000000717";
const CARDS: &str = include_str!("../../../../fixtures/cards/class-foundation.jsonl");

fn setup() -> (
    MagicEngine,
    Driver,
    vizier_core::ObjectId,
    vizier_core::ObjectId,
) {
    setup_with_classes(1)
}

fn setup_with_classes(
    count: usize,
) -> (
    MagicEngine,
    Driver,
    vizier_core::ObjectId,
    vizier_core::ObjectId,
) {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let class = pack.id_for_oracle(SOURCE).unwrap();
    let creature = pack.id_for_oracle(CREATURE).unwrap();
    let engine = MagicEngine::new_puzzle(
        MatchId([71; 16]),
        [16; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: std::iter::repeat_n(class, count)
                .chain(std::iter::once(creature))
                .map(|definition| PuzzleCard {
                    definition,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let objects = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let (source, creature) = (objects[0], objects[count]);
    (engine, Driver::new(), source, creature)
}
fn upgrade(source: vizier_core::ObjectId, ordinal: u32) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: ordinal,
        },
    }
}
fn stats(engine: &MagicEngine, creature: vizier_core::ObjectId) -> (i64, i64) {
    let current = engine.current_characteristics(creature).unwrap();
    (
        current.power.unwrap().get(),
        current.toughness.unwrap().get(),
    )
}

pub(crate) fn levels_gate_static_abilities_and_survive_checkpoints() {
    let (mut engine, mut driver, source, creature) = setup();
    driver.enter_main(&mut engine);
    assert_eq!(stats(&engine, creature), (2, 3));
    driver.rejected(
        &mut engine,
        PlayerId(1),
        upgrade(source, 3),
        super::super::CommandRejection::CannotPay,
    );
    driver.commit(&mut engine, PlayerId(1), upgrade(source, 1));
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert_eq!(stats(&engine, creature), (3, 4));
    driver.checkpoint(&engine);
    driver.rejected(
        &mut engine,
        PlayerId(1),
        upgrade(source, 1),
        super::super::CommandRejection::CannotPay,
    );
    driver.commit(&mut engine, PlayerId(1), upgrade(source, 3));
    driver.resolve(&mut engine);
    assert_eq!(stats(&engine, creature), (4, 4));
    assert_eq!(
        crate::state::class_level::level(engine.state.active_object(source).unwrap()),
        3
    );
}

pub(crate) fn a_new_incarnation_loses_levels_and_an_old_activation_cannot_level_it() {
    let (mut engine, mut driver, source, creature) = setup();
    driver.enter_main(&mut engine);
    driver.commit(&mut engine, PlayerId(1), upgrade(source, 1));
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    driver.resolve(&mut engine);
    assert_eq!(stats(&engine, creature), (2, 2));
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert_eq!(
        crate::state::class_level::level(engine.state.active_object(source).unwrap()),
        1
    );
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: source },
    );
    driver.resolve(&mut engine);
    assert_eq!(stats(&engine, creature), (2, 3));
    let source = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| *object != creature)
        .unwrap();
    driver.commit(&mut engine, PlayerId(1), upgrade(source, 1));
    driver.resolve(&mut engine);
    assert_eq!(stats(&engine, creature), (3, 4));
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    assert_eq!(stats(&engine, creature), (2, 2));
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert_eq!(
        crate::state::class_level::level(engine.state.active_object(source).unwrap()),
        1
    );
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: source },
    );
    driver.resolve(&mut engine);
    assert_eq!(stats(&engine, creature), (2, 3));
}

#[test]
fn concurrent_classes_and_monstrosity_keep_independent_designations() {
    super::super::draw_trigger_attached_controller::tests::attached_scope_matches_draws_by_the_attached_player();
    let (mut engine, mut driver, first, creature) = setup_with_classes(2);
    let second = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[1];
    driver.enter_main(&mut engine);
    assert_eq!(stats(&engine, creature), (2, 4));
    driver.commit(&mut engine, PlayerId(1), upgrade(first, 1));
    driver.resolve(&mut engine);
    assert_eq!(stats(&engine, creature), (3, 5));
    assert_eq!(
        crate::state::class_level::level(engine.state.active_object(second).unwrap()),
        1
    );

    let mut changes = Vec::new();
    crate::game::monstrosity::plan(
        (&engine).into(),
        &crate::state::TargetRef::Object(first),
        0,
        &mut changes,
    )
    .unwrap();
    let meta = crate::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(driver.next_command),
        actor: vizier_core::ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    assert!(matches!(
        engine.commit_plan(
            meta,
            crate::state::RulesSource::Rule(crate::state::RuleTag(70137)),
            crate::game::command::BoundaryPlan {
                reveal_grants: Vec::new(),
                before: changes,
                ..crate::game::command::BoundaryPlan::default()
            }
        ),
        crate::MagicOutcome::Committed(_)
    ));
    driver.next_command += 1;
    driver.checkpoint(&engine);
    let object = engine.state.active_object(first).unwrap();
    assert_eq!(crate::state::class_level::level(object), 2);
    assert!(
        object
            .designations
            .iter()
            .any(|d| d.kind == crate::state::MONSTROUS_DESIGNATION)
    );
    assert_eq!(stats(&engine, creature), (3, 5));
    driver.commit(&mut engine, PlayerId(1), upgrade(second, 1));
    driver.resolve(&mut engine);
    assert_eq!(stats(&engine, creature), (4, 6));
    assert_eq!(
        crate::state::class_level::level(engine.state.active_object(first).unwrap()),
        2
    );
    assert_eq!(
        crate::state::class_level::level(engine.state.active_object(second).unwrap()),
        2
    );
}
