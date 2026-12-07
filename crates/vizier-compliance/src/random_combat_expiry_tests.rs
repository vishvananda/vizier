//! Durable facts outside the portable random-combat case's observation schema.

use crate::{CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input};
use vizier_magic::state::{Duration, MagicEventKind, TypedValue};

#[test]
fn sampled_attack_requirement_expires_at_combat_end() {
    let source = include_str!(
        "../../../compliance/cases/foundation/random-combat-attacker/ruhan-sampled-defender.mtg"
    );
    let parsed = parse_input(source, "ruhan-sampled-defender.mtg").expect("case parses");
    let compiler =
        CasePackCompiler::for_named_cards(&["Ruhan of the Fomori"]).expect("printed card source");
    let pack = compiler.compile_fixture(&parsed).expect("case pack");
    let input = elaborate_input(parsed, &pack).expect("typed input");
    let executed = execute_fixture(build_fixture(&input, pack).expect("fixture"), &input)
        .expect("execute combat");
    let engine = &executed.fixture.engine;
    let mut events = engine.batches().iter().flat_map(|batch| &batch.events);
    let draw = events
        .find_map(|event| match &event.kind {
            MagicEventKind::RandomOutcome(outcome) => Some(outcome.draw),
            _ => None,
        })
        .expect("committed opponent sample");
    assert_eq!(draw.domain, 2);
    let index = usize::try_from(draw.result).expect("bounded result");
    let winner = engine.players()[index + 1];
    let requirement = events
        .find_map(|event| match &event.kind {
            MagicEventKind::EffectCreated(effect)
                if matches!(effect.captured.as_slice(), [TypedValue::Object(_), TypedValue::Player(player)]
                    if *player == winner) =>
            {
                Some(effect)
            }
            _ => None,
        })
        .expect("sampled directed attack");
    assert!(matches!(
        requirement.duration,
        Duration::UntilEndOfCombat(_)
    ));
    assert!(
        events.any(|event| matches!(
            &event.kind,
            MagicEventKind::EffectRemoved { effect, .. } if *effect == requirement.id
        )),
        "the sampled requirement expires when the same turn leaves combat"
    );
    assert_eq!(engine.state().active_effects().count(), 0);
    assert_eq!(
        engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .filter(|event| matches!(event.kind, MagicEventKind::RandomOutcome(_)))
            .count(),
        1
    );
}
