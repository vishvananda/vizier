//! Related players, counts of matching players and grouped attacks: the
//! printed readings and the near misses that stay refused.
use super::CompilePath;
use crate::{TriggerCapture, TriggerObservationCondition, TriggerSubject};
use vizier_content_magic::AttackGroupDefenders;
use vizier_rules::Operation;

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

/// The group condition and the captures of the first ability.
fn group(text: &str) -> (u16, bool, AttackGroupDefenders, Vec<TriggerCapture>) {
    let card = compile("Enchantment", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let ability = &card.abilities[0];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, TriggerSubject::SimultaneousMatching);
    let Some(TriggerObservationCondition::AttackGroup {
        minimum,
        planeswalkers,
        defenders,
    }) = trigger.observation_condition
    else {
        panic!("{text}: {trigger:?}");
    };
    (
        minimum,
        planeswalkers,
        defenders,
        ability.trigger_captures.clone().unwrap_or_default(),
    )
}

/// Rule 603.2c: one trigger for each attacked player.
#[test]
fn attacks_group_by_the_attacked_player() {
    assert_eq!(
        group("Whenever one or more creatures you control attack a player, draw a card."),
        (1, false, AttackGroupDefenders::Each, Vec::new())
    );
    assert_eq!(
        group("Whenever two or more creatures you control attack a player, you gain 1 life."),
        (2, false, AttackGroupDefenders::Each, Vec::new())
    );
    assert_eq!(
        group("Whenever one or more creatures attack you, you gain 1 life."),
        (1, false, AttackGroupDefenders::Controller, Vec::new())
    );
}

/// "That player" has one reading only for some groups.
#[test]
fn a_group_keeps_the_player_that_the_body_names() {
    assert_eq!(
        group("Whenever an opponent attacks you, that player loses 1 life.").3,
        vec![TriggerCapture::AttackingPlayer]
    );
    // The attacked opponent is the second player of the event.
    assert_eq!(
        group(
            "Whenever a player attacks one of your opponents, that attacking player draws a card."
        )
        .3,
        vec![TriggerCapture::AttackingPlayer]
    );
}

/// Rule 508.5: the count is one loop that adds into its own register.
fn adds_to_itself(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        if let Operation::CheckedAdd { out, left, .. } = operation {
            out == left
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            adds_to_itself(then_operations) || adds_to_itself(else_operations)
        } else {
            false
        }
    })
}

#[test]
fn a_count_of_matching_players_is_one_loop() {
    let card = compile(
        "Sorcery",
        "Draw a card for each opponent who has more cards in their hand than you.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let loops = card.abilities[0]
        .program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ForEach { operations, .. } = operation {
                Some(operations)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let [body] = loops.as_slice() else {
        panic!("{:?}", card.abilities[0].program);
    };
    assert!(adds_to_itself(body), "{body:?}");
}

/// Rules 122.6 and 603.2c: one trigger for each counter, or one for the
/// permanent that got them.
#[test]
fn counter_placement_keeps_its_multiplicity() {
    for (text, each) in [
        (
            "Whenever a +1/+1 counter is put on this creature, draw a card.",
            true,
        ),
        (
            "Whenever one or more +1/+1 counters are put on this creature, draw a card.",
            false,
        ),
    ] {
        let card = compile("Creature — Elf", text).unwrap_or_else(|error| panic!("{error}"));
        let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
        let counter = crate::CounterKind::PlusOnePlusOne;
        let expected = if each {
            crate::TriggerEventKind::CounterPlaced(counter)
        } else {
            crate::TriggerEventKind::CountersPlaced(counter)
        };
        assert_eq!(trigger.event, expected, "{text}");
        assert_eq!(trigger.subject, TriggerSubject::Source);
    }
    // The counter event records the player who puts the counters.
    let text = "Whenever you put one or more +1/+1 counters on this creature, draw a card.";
    let card = compile("Creature — Elf", text).unwrap_or_else(|error| panic!("{error}"));
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.event,
        crate::TriggerEventKind::CountersPlaced(crate::CounterKind::PlusOnePlusOne)
    );
    assert_eq!(trigger.subject, TriggerSubject::Source);
    assert_eq!(
        trigger.observation_condition,
        Some(crate::TriggerObservationCondition::CountersBy(
            crate::TriggerControllerScope::SourceController
        ))
    );
    // Counters of any kind have one event for each group of a change.
    let text = "Whenever one or more counters are put on this creature, draw a card.";
    let card = compile("Creature — Elf", text).unwrap_or_else(|error| panic!("{error}"));
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, TriggerSubject::Source, "{trigger:?}");
}

/// A group of other permanents is not the source, so it lowers through the
/// shared predicate.
#[test]
fn counter_placement_on_described_permanents() {
    let card = compile(
        "Artifact",
        "Whenever one or more -1/-1 counters are put on a creature, you gain 1 life.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, TriggerSubject::Any);
    assert!(trigger.object_filter.is_some(), "{trigger:?}");
}
