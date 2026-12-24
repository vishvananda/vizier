//! A trigger body reads the player or object of its event beside its other
//! inputs, each by one role (CR 603.2).

use super::CompilePath;

fn creature(text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000ea01",
        "name":"Event Value Probe","layout":"normal","mana_cost":"{2}{R}",
        "type_line":"Creature — Human Wizard","power":"2","toughness":"2",
        "oracle_text":text
    }))
    .expect("card source")
}

/// The resolution program of a card that lowers and links into a catalog.
fn admitted(text: &str) -> vizier_rules::Program {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&creature(text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let compiled = result.unwrap();
    let program = compiled.abilities[0].program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    program
}

#[test]
fn a_source_read_beside_the_event_player_names_the_player_by_role() {
    let program = admitted(
        "Whenever an opponent casts a noncreature spell, this creature deals damage equal to its power to that player.",
    );
    let event = vizier_content_magic::event_parameter(&program, crate::EventRole::Player)
        .expect("tagged event player");
    assert_eq!(event.value_type, vizier_rules::ValueType::Player);
    assert_eq!(
        vizier_content_magic::trigger_controller_parameter(&program)
            .filter(|controller| *controller == event),
        None
    );
}

#[test]
fn a_body_of_players_keeps_its_program_without_roles() {
    let program = admitted(
        "Whenever a land an opponent controls enters, that player loses 1 life and you gain 1 life.",
    );
    assert!(!vizier_content_magic::reads_event_values(&program));
}

#[test]
fn a_counter_on_the_source_follows_the_event_player_effect() {
    admitted(
        "Whenever a land an opponent controls enters, that player loses 1 life. Put a +1/+1 counter on this creature.",
    );
}

#[test]
fn an_event_without_the_value_still_refuses() {
    // A schedule cannot carry the event player to its later resolution.
    let text = "Whenever this creature deals combat damage to a player, that player discards a card at the beginning of the next end step.";
    let audit = super::tests::audit("Creature — Human Wizard", text);
    assert!(!audit[0].admitted(), "{text}");
}

#[test]
fn the_player_of_a_block_controls_the_blocked_creature() {
    let program = admitted("Whenever this creature blocks, that player loses 1 life.");
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::Query {
            kind: vizier_rules::QueryKind::TargetController,
            inputs,
            ..
        } if inputs == &[program.parameters[0]]
    )));
}

#[test]
fn a_defending_payer_is_named_beside_the_source() {
    admitted(
        "Whenever this creature attacks, defending player may pay {U}. If that player does, prevent all combat damage that would be dealt by this creature this turn.",
    );
}
