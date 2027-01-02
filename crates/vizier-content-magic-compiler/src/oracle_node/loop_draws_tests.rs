//! A trigger of each card that the players of a loop draw.
use super::whole_visits_tests::{applies, loops, programs, refused};
use vizier_rules::{ActionKind, Operation, PERFORMED_DRAWS_CAPTURE};

/// How often the block reads the number of drawn cards.
fn reads_draws(operations: &[Operation]) -> usize {
    super::whole_visits_tests::all(operations)
        .into_iter()
        .filter(|operation| {
            matches!(operation, Operation::LoadCapture { capture_tag, .. }
                if *capture_tag == PERFORMED_DRAWS_CAPTURE)
        })
        .count()
}

/// The controller draws first. Then each player who accepted draws and
/// triggers the same ability (rule 603.12a), if a card was drawn.
#[test]
fn each_drawn_card_of_a_loop_triggers_one_shared_ability() {
    let programs = programs(
        "Sorcery",
        "Draw a card, then each other player may draw a card. Whenever a card is drawn this \
         way, this spell deals 5 damage to target opponent chosen at random from among your \
         opponents.",
    )
    .unwrap();
    let [program, _] = programs.as_slice() else {
        panic!("the spell and one created ability: {}", programs.len());
    };
    let triggers =
        |operations: &[Operation]| applies(operations, ActionKind::CreateDelayedTriggeredAbility);
    assert_eq!(triggers(&program.operations), 2);
    assert_eq!(reads_draws(&program.operations), 4);
    let loops = loops(program);
    let [(_, asks), (_, draws)] = loops.as_slice() else {
        panic!("one loop of answers and one of draws: {loops:?}");
    };
    assert_eq!(triggers(asks), 0);
    assert_eq!(triggers(draws), 1);
    assert_eq!(reads_draws(draws), 2);
}

/// One program holds one definition of a created trigger.
#[test]
fn a_second_trigger_with_another_body_stays_refused() {
    refused(
        "Sorcery",
        "Draw a card. When you do, this spell deals 2 damage to any target.\nDraw a card. When \
         you do, you gain 3 life.",
        "second created ability",
    );
}
