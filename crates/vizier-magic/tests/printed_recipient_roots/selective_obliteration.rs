//! Public color answers use controller identity and effective colors.
use crate::collective_choices::{A, B, BEAR, CRAB, choose, start};
use crate::common::submit;
use crate::knight::{object_in, root, root_with_graph};
use vizier_magic_wire::state::{Color, DecisionValue, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome};

const SOURCE: &str = include_str!("selective_obliteration.jsonl");
const SPELL: &str = "9f95027a-5f04-48b4-99a0-8913be3a520a";
const LAND: &str = "05d24b0c-904a-46b6-b42a-96a4d91a0dd4";
const WOLF: &str = "a35c2e20-eb90-4132-b65f-be1fcb569819";
const METAL: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

fn check_result(game: &MagicEngine) {
    for name in [METAL, LAND, BEAR, CRAB] {
        object_in(game, None, ZoneKind::Battlefield, name);
    }
    for name in [BEAR, CRAB, WOLF] {
        object_in(game, None, ZoneKind::Exile, name);
    }
    object_in(game, Some(A), ZoneKind::Graveyard, SPELL);
    assert!(game.pending_value_decision().is_none());
}

#[test]
fn selective_obliteration_both_recipients_resume_public_colors_before_one_exile() {
    let mut game = start(
        SOURCE,
        SPELL,
        LAND,
        5,
        &[
            (BEAR, A, ZoneKind::Battlefield),
            (CRAB, A, ZoneKind::Battlefield),
            (WOLF, A, ZoneKind::Battlefield),
            (BEAR, B, ZoneKind::Battlefield),
            (CRAB, B, ZoneKind::Battlefield),
            (METAL, B, ZoneKind::Battlefield),
        ],
    );
    let green = DecisionValue::Color(Color::Green);
    let blue = DecisionValue::Color(Color::Blue);
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).unwrap();
        assert!(matches!(choose(&mut branch, A, green),
            MagicOutcome::SuspendedValueChoice(ref d) if d.player == B));
        object_in(&branch, None, ZoneKind::Battlefield, WOLF);
    }
    let question = game.pending_value_decision().unwrap();
    let mut forged = game.clone();
    let mut id = forged.pending_command_id().unwrap().0;
    let before = forged.state().canonical_hash();
    let outcome = submit(
        &mut forged,
        &mut id,
        A,
        MagicCommand::ChooseValue {
            decision_id: question.id,
            decision_revision: question.expected_revision,
            value: DecisionValue::Bool(false),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Rejected(_)));
    assert_eq!(forged.state().canonical_hash(), before);

    assert!(matches!(
        choose(&mut game, A, green),
        MagicOutcome::SuspendedValueChoice(_)
    ));
    for viewer in [A, B] {
        assert!(
            root_with_graph(&game, viewer, |graph| {
                let progress = graph.resolution_progress.as_mut().unwrap();
                assert_eq!(progress.answers, [green]);
                progress.answers[0] = DecisionValue::Bool(true);
            })
            .is_err()
        );
        assert!(
            root_with_graph(&game, viewer, |graph| {
                assert!(
                    graph
                        .pending_value_choice
                        .as_mut()
                        .unwrap()
                        .candidates
                        .pop()
                        .is_some()
                );
            })
            .is_err()
        );
        let mut branch = root(&game, viewer).unwrap();
        assert!(matches!(
            choose(&mut branch, B, blue),
            MagicOutcome::Committed(_)
        ));
        check_result(&branch);
    }
    assert!(matches!(
        choose(&mut game, B, blue),
        MagicOutcome::Committed(_)
    ));
    check_result(&game);
    for viewer in [A, B] {
        check_result(&root(&game, viewer).unwrap());
    }
}
