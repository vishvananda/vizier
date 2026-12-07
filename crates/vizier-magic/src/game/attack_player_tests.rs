use super::*;
use crate::game::{
    rule_query_effect::{self, QueryEffectRequest, Subject},
    test_support::{BEARS, CARDS, setup_battlefield},
};
use crate::state::{MagicEventKind, ObjectReference, RulesSource};
use vizier_core::MatchId;
use vizier_rules::{CapturedRuleKind, DurationKind};

pub(crate) fn directed_attack_requires_its_defender_only_when_able() {
    super::requirements::tests::conflicting_directed_requirements_maximize_satisfied_instances();
    let (mut engine, _, mut driver, objects, _) =
        setup_battlefield(MatchId(*b"directedattack01"), CARDS, &[BEARS], &[BEARS]);
    let player = PlayerId(1);
    let opponent = PlayerId(2);
    driver.enter_attack_declaration(&mut engine);
    let object = objects[0];
    let id = engine
        .state
        .effects()
        .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .unwrap()[0];
    let mutation = rule_query_effect::create(
        &engine,
        QueryEffectRequest {
            id,
            source: &ObjectReference::Live(object),
            controller: player,
            program: crate::game::query::CORE_SPELL_PROGRAM,
            subject: Subject::DirectedAttack(ObjectReference::Live(object), opponent),
            duration: DurationKind::UntilEndOfTurn,
            rule: CapturedRuleKind::AttackIfAble,
        },
    )
    .unwrap()
    .unwrap();
    assert!(matches!(mutation, MagicEventKind::EffectCreated(_)));
    assert!(matches!(
        engine.commit(
            driver.meta(&engine, player),
            RulesSource::Rule(ATTACK_IF_ABLE),
            vec![mutation]
        ),
        crate::MagicOutcome::Committed(_)
    ));
    assert!(!satisfied(&engine, player, opponent, &BTreeSet::new()));
    assert!(satisfied(
        &engine,
        player,
        opponent,
        &BTreeSet::from([object])
    ));
    // The target player is locked: another declared defender cannot satisfy it.
    assert!(!satisfied(
        &engine,
        player,
        player,
        &BTreeSet::from([object])
    ));
    // An opponent's creature cannot be required to attack its own controller.
    assert!(satisfied(&engine, opponent, player, &BTreeSet::new()));
}
