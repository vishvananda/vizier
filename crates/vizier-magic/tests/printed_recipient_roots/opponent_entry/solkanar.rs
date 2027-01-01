use super::*;
use vizier_magic_wire::state::ObjectRole;
use vizier_magic_wire::{Target, TargetSelection};

const SOURCE: &str = include_str!("solkanar.jsonl");
const ORACLE: &str = "4efcdefc-e49d-4bce-8581-69037bb48c0a";

#[test]
fn end_step_drain_then_exile_resets_modes() {
    transfer(SOURCE, ORACLE, PhaseKind::Ending, 5, [22, 18], 22, [20, 20]);
}

#[test]
fn end_step_draw_reaches_both_roots() {
    draw(SOURCE, ORACLE, PhaseKind::Ending, 20);
}

#[test]
fn damage_can_omit_another_creature_but_cannot_target_the_source() {
    let (mut game, mut id) = fixture(SOURCE, ORACLE);
    next_mode(&mut game, &mut id, A, PhaseKind::Ending);
    choose_mode(&mut game, &mut id, 3);
    match root(&game, B) {
        Ok(other) => assert!(
            other
                .pending_target_decision()
                .is_none_or(|q| q.authority == A)
        ),
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("target observer: {error:?}"),
    }
    for selected in [false, true] {
        let mut copy = root(&game, A).unwrap();
        let source = permanent(&copy, ORACLE, A, 5);
        let crab = object_in(&copy, None, ZoneKind::Battlefield, CRAB);
        let pending = copy.pending_target_decision().unwrap();
        let [group] = pending.groups.as_slice() else {
            panic!("expected one target group")
        };
        assert_eq!((group.minimum, group.maximum), (0, 1));
        assert!(!group.legal_targets.contains(&Target::Object(source)));
        assert!(!group.legal_targets.contains(&Target::Player(B)));
        assert!(group.legal_targets.contains(&Target::Object(crab)));
        let command = MagicCommand::ChooseTargets {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            groups: vec![TargetSelection {
                group_id: group.id,
                targets: selected
                    .then_some(Target::Object(crab))
                    .into_iter()
                    .collect(),
                divisions: Vec::new(),
            }],
        };
        let mut local = 900;
        answer(&mut copy, &mut local, A, &command);
        resolve(&mut copy, &mut local);
        for viewer in [A, B] {
            let observed = root(&copy, viewer).unwrap();
            let crab = object_in(&observed, None, ZoneKind::Battlefield, CRAB);
            let ObjectRole::Permanent(permanent) =
                &observed.state().objects().get(crab).unwrap().role
            else {
                panic!("surviving creature")
            };
            assert_eq!(permanent.damage.marked.get(), if selected { 3 } else { 0 });
        }
    }
}
