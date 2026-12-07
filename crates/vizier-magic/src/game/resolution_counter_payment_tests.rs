use super::*;
use crate::EngineFault;
use crate::game::test_support::structured_fixture_input;
use crate::state::{CardSubstrate, VariableId};
use vizier_content_magic_compiler::{AbilityAst, EffectSpec, NumberExpr, StructuredAbility};

const ORACLE: &str = "00000000-0000-4000-8000-000000000953";
const SOURCE: &str = include_str!("../../../../fixtures/cards/counter-payment-quantity.jsonl");

#[test]
fn counter_resolution_ignores_a_phased_out_source() {
    let pack = CardPack::from_json_lines(SOURCE).unwrap();
    let (engine, source, _, _) = pending_after_setup(pack, |engine, source, command| {
        let mutations = super::super::phasing::phase_out_mutations(engine, &[source]).unwrap();
        let outcome = engine.commit(
            meta(engine, PlayerId(1), *command),
            crate::state::RulesSource::Rule(crate::state::RuleTag(702_026)),
            mutations,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        *command += 1;
    });
    let snapshot = engine.serialization_record();
    let mut events = Vec::new();
    super::super::source_counter::change(
        &engine,
        &ObjectReference::Live(source),
        1,
        3,
        &mut events,
    )
    .expect("phased source is absent");
    assert!(events.is_empty());
    assert_eq!(
        super::super::source_counter::target_count(
            &engine,
            &crate::state::TargetRef::Object(source),
            1
        ),
        Some(0)
    );
    let restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), snapshot).expect("restore");
    assert_eq!(restored.state, engine.state);
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("replay"),
        engine.state
    );
}

#[test]
fn payment_state_queries_restore_after_errors_and_unwind() {
    let (mut engine, _, _, _) = pending();
    let original = engine.state.clone();
    let staged = engine.initial_state().clone();
    let staged_revision = staged.revision;
    let result: Result<(), EngineFault> = engine.query_staged_state(staged.clone(), |query| {
        assert_eq!(query.state.revision, staged_revision);
        Err(EngineFault::ProgramEvaluation)
    });
    assert!(result.is_err());
    assert_eq!(engine.state, original);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        engine.query_staged_state(staged, |_| panic!("query restoration test"));
    }));
    assert!(result.is_err());
    assert_eq!(engine.state, original);
    let original_cursor = engine.in_flight.clone();
    assert!(original_cursor.is_some());
    let initial = engine.initial_state().clone();
    let result: Result<(), EngineFault> =
        engine.query_staged_state_with_cursor(initial, None, |query| {
            assert!(query.in_flight.is_none());
            Err(EngineFault::ProgramEvaluation)
        });
    assert!(result.is_err());
    assert_eq!(engine.state, original);
    assert_eq!(engine.in_flight, original_cursor);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let initial = engine.initial_state().clone();
        engine.query_staged_state_with_cursor(initial, None, |_| panic!("cursor restoration test"));
    }));
    assert!(result.is_err());
    assert_eq!(engine.state, original);
    assert_eq!(engine.in_flight, original_cursor);
}

#[test]
fn counter_payment_rewards_read_post_cost_state_without_a_mid_resolution_state_based_check() {
    let source_text = include_str!("../../../../fixtures/cards/counter-payment-reward.jsonl");
    let (mut engine, source, mut command, choice) = pending_from_source(source_text);
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore payment choice");
    let mut restored_command = command;
    let answer = choice
        .choose(VariableId(1), 3_i64.into())
        .expect("all counters");
    submit(&mut engine, PlayerId(1), &mut command, answer.clone());
    submit(&mut restored, PlayerId(1), &mut restored_command, answer);
    assert_eq!(engine.state, restored.state);
    assert_eq!(engine.batches(), restored.batches());
    let changes = engine
        .batches()
        .last()
        .expect("payment batch")
        .events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ObjectCounterChanged {
                object,
                before,
                after,
                ..
            } if *object == source => Some((before.get(), after.get())),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(changes, [(3, 0), (0, 3)]);
    let source = engine
        .state
        .objects()
        .get(source)
        .expect("source survives temporary zero toughness");
    assert!(matches!(source.role, ObjectRole::Permanent(_)));
    assert_eq!(
        source
            .counters
            .get(&super::super::PLUS_ONE_PLUS_ONE_COUNTER)
            .copied(),
        Some(3_i64.into())
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("replay"),
        engine.state
    );
}

fn pending() -> (MagicEngine, ObjectId, u64, crate::PendingVariableDecision) {
    pending_from_source(SOURCE)
}

fn pending_from_source(
    source_text: &str,
) -> (MagicEngine, ObjectId, u64, crate::PendingVariableDecision) {
    let pack = CardPack::from_json_lines(source_text).expect("quantity pack");
    pending_after_setup(pack, |_, _, _| {})
}

fn pending_after_setup(
    pack: CardPack,
    setup: impl FnOnce(&mut MagicEngine, ObjectId, &mut u64),
) -> (MagicEngine, ObjectId, u64, crate::PendingVariableDecision) {
    let card = pack.id_for_oracle(ORACLE).expect("source");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"counter-payment-"),
        [94; 32],
        pack,
        [(PlayerId(1), vec![card; 24]), (PlayerId(2), vec![card; 24])],
        1,
    )
    .expect("engine");
    let mut command = 1;
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ORACLE);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: spell },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let source = object_in(&engine, None, ZoneKind::Battlefield, ORACLE);
    super::resolution_number::advance_to_upkeep(&mut engine, &mut command);
    setup(&mut engine, source, &mut command);
    pass(&mut engine, PlayerId(1), &mut command);
    let outcome = engine.submit(
        meta(&engine, PlayerId(2), command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedVariables(choice) = outcome else {
        panic!("counter payment: {outcome:?}");
    };
    (engine, source, command, choice)
}

fn payment_effects(abilities: &mut [StructuredAbility]) -> &mut Vec<EffectSpec> {
    abilities
        .iter_mut()
        .find_map(|ability| match &mut ability.ast {
            AbilityAst::TriggeredEffects {
                trigger, effects, ..
            } if trigger.resolution_payment.is_some() => Some(effects),
            _ => None,
        })
        .expect("upkeep counter payment")
}

#[test]
fn counter_payment_quantity_commits_cost_before_tokens_and_restores_the_decision() {
    let (mut engine, source, mut command, choice) = pending();
    assert_eq!(
        choice.variables,
        [crate::PendingVariable {
            allowed_values: Vec::new(),
            id: VariableId(1),
            minimum: 0_i64.into(),
            maximum: 3_i64.into()
        }]
    );
    let before = engine.state.clone();
    for (player, quantity) in [(PlayerId(2), 2_i64), (PlayerId(1), -1), (PlayerId(1), 4)] {
        let outcome = engine.submit(
            meta(&engine, player, command),
            MagicCommand::ChooseVariables {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                variables: vec![crate::VariableSelection {
                    variable: VariableId(1),
                    value: quantity.into(),
                }],
            },
        );
        assert!(
            matches!(outcome, MagicOutcome::Rejected(_)),
            "illegal answer: {outcome:?}"
        );
        assert_eq!(engine.state, before);
    }
    assert!(engine.project(PlayerId(1)).variable.is_some());
    assert!(engine.project(PlayerId(2)).variable.is_none());
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore quantity choice");
    let answer = choice.choose(VariableId(1), 2_i64.into()).expect("two");
    let answer_meta = meta(&engine, PlayerId(1), command);
    let mut restored_command = command;
    submit(&mut engine, PlayerId(1), &mut command, answer.clone());
    submit(
        &mut restored,
        PlayerId(1),
        &mut restored_command,
        answer.clone(),
    );
    assert_eq!(engine.state, restored.state);
    assert_eq!(engine.batches(), restored.batches());
    let events = &engine.batches().last().expect("payment batch").events;
    let payment_index = events.iter().position(|event| matches!(event.kind, MagicEventKind::ObjectCounterChanged { object, before, after, .. } if object == source && before.get() == 3 && after.get() == 1)).expect("counter cost event");
    let creation_index = events.iter().position(|event| matches!(&event.kind, MagicEventKind::ObjectCreated { object, .. } if matches!(&object.representation, crate::state::Representation::CardLike(card) if matches!(card.substrate, CardSubstrate::Token { .. })))).expect("token creation event");
    assert!(payment_index < creation_index);
    assert!(engine.submit_tracked(answer_meta, answer).replayed);
    assert_eq!(
        engine
            .state
            .objects()
            .get(source)
            .expect("source")
            .counters
            .get(&super::super::PLUS_ONE_PLUS_ONE_COUNTER)
            .copied(),
        Some(1_i64.into())
    );
    let tokens = tokens(&engine);
    assert_eq!(tokens.len(), 2);
    for token in tokens {
        let object = engine.state.objects().get(token).expect("token");
        let crate::state::Representation::CardLike(card) = &object.representation else {
            panic!("token")
        };
        assert!(
            matches!(&card.substrate, CardSubstrate::Token { created_by: ObjectReference::Live(creator), .. } if *creator == source)
        );
    }
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("replay"),
        engine.state
    );
}

fn tokens(engine: &MagicEngine) -> Vec<ObjectId> {
    engine.state.objects().iter().filter_map(|(id, object)| matches!(&object.representation, crate::state::Representation::CardLike(card) if matches!(card.substrate, CardSubstrate::Token { .. })).then_some(id)).collect()
}

#[test]
fn counter_payment_quantity_zero_and_decline_do_not_spend_counters_or_create_tokens() {
    for decline in [false, true] {
        let (mut engine, source, mut command, choice) = pending();
        let answer = if decline {
            MagicCommand::DecisionCancellation {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
            }
        } else {
            choice.choose(VariableId(1), 0_i64.into()).expect("zero")
        };
        submit(&mut engine, PlayerId(1), &mut command, answer);
        assert_eq!(
            engine
                .state
                .objects()
                .get(source)
                .expect("source")
                .counters
                .get(&super::super::PLUS_ONE_PLUS_ONE_COUNTER)
                .copied(),
            Some(3_i64.into())
        );
        assert!(tokens(&engine).is_empty());
        assert!(engine.project(PlayerId(1)).variable.is_none());
    }
}

#[test]
fn counter_payment_quantity_optional_zero_remains_a_payment_not_a_decline() {
    const LIFE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000953","name":"Counter Foundry","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"At the beginning of your upkeep, you may remove any number of vitality counters from this artifact. If you do, you gain 2 life."}"#;
    for decline in [false, true] {
        let (mut engine, _, mut command, choice) = pending_from_source(LIFE);
        assert_eq!(choice.variables[0].maximum, 0_i64.into());
        let before = engine.player(PlayerId(1)).expect("player").life;
        let answer = if decline {
            MagicCommand::DecisionCancellation {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
            }
        } else {
            choice.choose(VariableId(1), 0_i64.into()).expect("zero")
        };
        submit(&mut engine, PlayerId(1), &mut command, answer);
        assert_eq!(
            engine.player(PlayerId(1)).expect("player").life.get(),
            before.get() + if decline { 0 } else { 2 }
        );
    }
}

#[test]
fn counter_payment_quantity_is_not_truncated_to_the_constant_fixture_bound() {
    let quantity = i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1;
    let prefix = SOURCE
        .trim_end()
        .strip_suffix("\"}")
        .expect("fixture's final Oracle field");
    let source = format!(
        "{prefix}\\n{{0}}: Put a +1/+1 counter on this artifact. Activate only during your upkeep.\"}}"
    );
    let input = structured_fixture_input(&source, |_, abilities| {
        let entry_count = abilities
            .iter_mut()
            .find_map(|ability| match &mut ability.ast {
                AbilityAst::StaticEffects { effects, .. } => match effects.as_mut_slice() {
                    [EffectSpec::EntersWithCounters { count, .. }] => Some(count),
                    _ => None,
                },
                _ => None,
            })
            .expect("entry counters");
        *entry_count = vizier_content_magic_compiler::EntryCounterAmount::Expression(
            NumberExpr::Constant(quantity - 1),
        );
        let [EffectSpec::CreateToken { token, .. }] = payment_effects(abilities).as_mut_slice()
        else {
            panic!("token payment reward");
        };
        token.keywords.clear();
        token.abilities.clear();
        token.abilities_as_sentence = false;
    });
    let pack = CardPack::from_compiler_inputs(vec![input]).unwrap();
    let (mut engine, source, mut command, choice) =
        pending_after_setup(pack, |engine, source, command| {
            submit(
                engine,
                PlayerId(1),
                command,
                MagicCommand::ActivateAbility {
                    activation: crate::AbilityActivation {
                        source,
                        ability_ordinal: 2,
                    },
                },
            );
            pass(engine, PlayerId(1), command);
            pass(engine, PlayerId(2), command);
        });
    assert_eq!(choice.variables[0].maximum, quantity.into());
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        choice
            .choose(VariableId(1), quantity.into())
            .expect("all counters"),
    );
    assert_eq!(
        tokens(&engine).len(),
        usize::try_from(quantity).expect("bounded fixture quantity")
    );
    assert!(
        engine
            .state
            .objects()
            .get(source)
            .expect("source")
            .counters
            .is_empty()
    );
}
