use super::query::{TargetingContext, target_matches_with_context};
use super::test_support::{CARDS, setup_battlefield};
use crate::state::{ObjectReference, TargetRef};
use vizier_content_magic::{AbilityKind, TargetPredicate};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn player_hexproof_uses_spell_and_ability_controller_and_only_protects_player() {
    let ward = "00000000-0000-4000-8000-00000000f811";
    let plain = "00000000-0000-4000-8000-00000000f812";
    let cards = format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f811","name":"Generic Player Ward","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"You have hexproof.","power":"2","toughness":"3"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f812","name":"Generic Target Source","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"2","toughness":"3"}"#
    );
    let (mut engine, _, _, ours, theirs) =
        setup_battlefield(MatchId(*b"player-hexproof!"), &cards, &[ward], &[plain]);
    for kind in [
        AbilityKind::Spell,
        AbilityKind::Activated,
        AbilityKind::Triggered,
    ] {
        for source in [ours[0], theirs[0]] {
            for controller in [PlayerId(1), PlayerId(2)] {
                let context = TargetingContext {
                    ability_kind: Some(kind),
                    ..TargetingContext::default()
                };
                assert_eq!(
                    target_matches_with_context(
                        &engine,
                        &TargetPredicate::Player,
                        controller,
                        &ObjectReference::Live(source),
                        None,
                        &TargetRef::Player(PlayerId(1)),
                        context,
                    ),
                    controller == PlayerId(1)
                );
                assert!(target_matches_with_context(
                    &engine,
                    &TargetPredicate::Player,
                    controller,
                    &ObjectReference::Live(source),
                    None,
                    &TargetRef::Player(PlayerId(2)),
                    context,
                ));
                // Its controller has hexproof; the granting creature itself does not.
                assert!(engine.rules_query().allows_targeting(
                    ours[0],
                    &ObjectReference::Live(source),
                    TargetingContext {
                        source_controller: Some(controller),
                        ..context
                    },
                ));
            }
        }
    }
    // Characteristic queries follow control and phasing, rather than ownership.
    let crate::state::ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(ours[0]).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.base_controller = PlayerId(2);
    assert!(
        engine
            .rules_query()
            .allows_player_targeting(PlayerId(1), PlayerId(2))
    );
    assert!(
        !engine
            .rules_query()
            .allows_player_targeting(PlayerId(2), PlayerId(1))
    );
    let crate::state::ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(ours[0]).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    assert!(
        engine
            .rules_query()
            .allows_player_targeting(PlayerId(2), PlayerId(1))
    );
}
