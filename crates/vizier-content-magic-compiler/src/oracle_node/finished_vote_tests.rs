use super::bindings::Scope;
use super::context::Lowering;
use super::frame::NodeAbility;
use super::tests::audit;
use crate::TriggerEventKind;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::completed_vote::Comparison;

#[test]
fn completed_vote_observers_bind_only_the_sets_they_read() {
    for (text, shared) in [
        (
            "Whenever players finish voting, each opponent who voted for a choice you didn't vote for loses 2 life.",
            false,
        ),
        (
            "Whenever players finish voting, each opponent who voted for a choice you voted for creates a Treasure token. You scry X, where X is the number of opponents who voted for a choice you didn't vote for. Draw a card.",
            true,
        ),
    ] {
        let rows = audit("Enchantment", text);
        let Some(NodeAbility::Triggered(triggered)) = &rows[0].lowered else {
            panic!("vote lowering {:?}", rows[0].refusals)
        };
        assert_eq!(triggered.trigger.spec.event, TriggerEventKind::FinishVoting);
        let program = &triggered.body.program;
        let matching = Comparison::Shared.parameter(program);
        let different = Comparison::Different.parameter(program);
        assert_eq!(matching.is_some(), shared);
        assert!(different.is_some());
        assert_ne!(matching, different);
    }
}

#[test]
fn voted_as_requires_its_own_voter_and_a_completed_vote() {
    let set = |voter: u32| {
        serde_json::from_value::<ir::PlayerSet>(serde_json::json!({
            "kind": "Matching", "args": {
                "binding": 0,
                "condition": { "kind": "VotedAs", "args": {
                    "player": { "kind": "Bound", "args": voter },
                    "other": { "kind": "AbilityController" },
                    "same": true
                }}
            }
        }))
        .unwrap()
    };
    let accepts = |active: bool, voter| {
        let mut scope = Scope {
            voter_sets: active.then_some([None; 2]),
            ..Scope::default()
        };
        super::players::visited_players(&mut Lowering::default(), &mut scope, &set(voter)).is_ok()
    };
    assert!(!accepts(false, 0));
    assert!(!accepts(true, 1));
    assert!(accepts(true, 0));
}
