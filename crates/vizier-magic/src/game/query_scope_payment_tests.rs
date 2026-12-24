use super::*;
use crate::game::{resolution_payment_stage as stage, resolution_resource_payment as resource};
use crate::state::{StackChoices, VariableId};

const COUNTERS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000963","name":"Scope Counter Payment","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, you may remove two vitality counters from this enchantment. If you do, you gain 3 life."}"#;
const WIND: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000964","name":"Scope Prepared Payment","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, put a wind counter on this enchantment, then sacrifice this enchantment unless you pay {G} for each wind counter on it. If you pay, this enchantment deals damage equal to the number of wind counters on it to each creature and each player."}"#;

fn with_counters(
    source: &str,
    suffix: u16,
    kind: crate::state::CounterKindId,
) -> (stack::Board, [ObjectId; 2]) {
    let mut board = stack::board_from_source(source, suffix);
    let events = board
        .sources
        .into_iter()
        .zip([1, 3])
        .map(|(object, count)| MagicEventKind::ObjectCounterChanged {
            object,
            kind,
            before: 0.into(),
            after: count.into(),
            by: None,
        })
        .collect();
    committed(&board.engine.commit(
        meta(&board.engine, PlayerId(1), 8),
        RulesSource::Rule(RuleTag(998)),
        events,
    ));
    reset_history(&mut board.engine);
    let stack = stack::stack_objects(&mut board);
    (board, stack)
}

#[test]
fn source_counter_payment_queries_use_only_the_selected_game() {
    let (mut board, stack) = with_counters(COUNTERS, 963, crate::VITALITY_COUNTER);
    let parent = board.engine.state.root_instance().clone();
    let child = board.engine.state.active_flow_address();
    let parent_query = RulesQuery::for_engine_flow(&board.engine, board.parent).unwrap();
    assert_eq!(
        resource::choice(parent_query, stack[0]),
        Some((PlayerId(1), 2, vec![]))
    );
    assert_eq!(resource::choice(parent_query, stack[1]), None);
    assert_eq!(resource::choice(board.engine.rules_query(), stack[0]), None);
    assert_eq!(
        resource::choice(board.engine.rules_query(), stack[1]),
        Some((PlayerId(1), 2, vec![stack[1]]))
    );
    let before = board.engine.serialization_record();
    let mut command = 11;
    pass(&mut board.engine, PlayerId(1), &mut command);
    let outcome = board.engine.submit(
        meta(&board.engine, PlayerId(2), command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedObjectChoice(choice) = outcome else {
        panic!("counter choice: {outcome:?}")
    };
    let mut restored = MagicEngine::from_serialization_record(
        board.engine.pack.clone(),
        board.engine.serialization_record(),
    )
    .unwrap();
    let answer = choice.choose(stack[1]).unwrap();
    let meta = meta(&board.engine, PlayerId(1), command);
    let outcome = board.engine.submit(meta, answer.clone());
    committed(&outcome);
    assert_eq!(restored.submit(meta, answer), outcome);
    assert_eq!(
        board.engine.serialization_record(),
        restored.serialization_record()
    );
    assert_ne!(before, board.engine.serialization_record());
    assert_eq!(
        board
            .engine
            .rules_query()
            .object(board.sources[1])
            .unwrap()
            .counters[&crate::VITALITY_COUNTER],
        1.into()
    );
    assert_eq!(board.engine.player(PlayerId(1)).unwrap().life, 23.into());
    assert_eq!(board.engine.state.root_instance(), &parent);
    assert_eq!(board.engine.state.active_flow_address(), child);
    assert_eq!(
        MagicEngine::production_replay(
            board.engine.initial_state().clone(),
            board.engine.batches()
        )
        .unwrap(),
        board.engine.state
    );
}

#[test]
fn prepared_payment_counts_exclude_foreign_and_phased_sources() {
    let (mut board, stack) = with_counters(WIND, 964, crate::WIND_COUNTER);
    for (address, own, foreign, expected) in [
        (board.parent, stack[0], stack[1], 1),
        (
            board.engine.state.active_flow_address(),
            stack[1],
            stack[0],
            3,
        ),
    ] {
        let query = RulesQuery::for_engine_flow(&board.engine, address).unwrap();
        let own_ability = stack::ability(query, own);
        let definition = query
            .pack
            .catalog()
            .ability(own_ability.definition)
            .unwrap();
        let cost = &definition.resolution_payment.as_ref().unwrap().cost;
        let choices = stage::prepared_choices(query, &own_ability, cost).unwrap();
        assert_eq!(choices.variables[&VariableId(0)], expected.into());
        assert!(stage::valid_variables(query, own, &choices));
        assert!(!stage::valid_variables(query, foreign, &choices));
        let mut foreign_ability = own_ability.clone();
        foreign_ability.source = ObjectReference::Live(if address == board.parent {
            board.sources[1]
        } else {
            board.sources[0]
        });
        assert!(stage::prepared_choices(query, &foreign_ability, cost).is_none());
        assert!(!stage::valid_variables(
            query,
            own,
            &StackChoices::default()
        ));
    }
    let mutations =
        crate::game::phasing::phase_out_mutations(&board.engine, &[board.sources[1]]).unwrap();
    committed(&board.engine.commit(
        meta(&board.engine, PlayerId(1), 11),
        RulesSource::Rule(RuleTag(702_026)),
        mutations,
    ));
    let query = board.engine.rules_query();
    let ability = stack::ability(query, stack[1]);
    let cost = &query
        .pack
        .catalog()
        .ability(ability.definition)
        .unwrap()
        .resolution_payment
        .as_ref()
        .unwrap()
        .cost;
    assert_eq!(
        stage::prepared_choices(query, &ability, cost)
            .unwrap()
            .variables[&VariableId(0)],
        0.into()
    );
}
