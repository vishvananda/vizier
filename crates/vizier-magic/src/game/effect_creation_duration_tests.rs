use super::{Duration, ObjectReference, ObjectRole, admitted_duration};
use crate::game::test_support::{BEARS, CARDS, move_to_zone, setup_battlefield};
use crate::state::ZoneKind;
use vizier_core::{MatchId, PlayerId};
use vizier_rules::DurationKind;

#[test]
fn source_bound_intervals_refuse_departed_and_reentered_incarnations() {
    let (mut engine, _, _, allies, _) = setup_battlefield(
        MatchId(*b"duration-return!"), CARDS, &[BEARS, BEARS], &[],
    );
    let condition = DurationKind::WhileConditions(vec![vizier_rules::DurationCondition::ObjectControlledBy {
        object: vizier_rules::DurationObject::Source,
        player: vizier_rules::DurationPlayer::EffectController,
    }]);
    let source = ObjectReference::Live(allies[0]);
    let other = ObjectReference::Live(allies[1]);
    let controller = PlayerId(1);
    let role = engine.state.objects().get(allies[0]).unwrap().role.clone();
    let duration = admitted_duration(engine.rules_query(), &condition, &source, controller).unwrap();
    assert_eq!(duration, Duration::WhileSource(source.clone()));
    move_to_zone(&mut engine, allies[0], ZoneKind::Graveyard, Some(controller), ObjectRole::ZoneCard, 900);
    assert!(admitted_duration(engine.rules_query(), &condition, &source, controller).is_none());
    let lki = ObjectReference::LastKnown(engine.state.last_known.iter().find(|(_, record)| record.object.id == allies[0]).unwrap().0);
    assert!(admitted_duration(engine.rules_query(), &condition, &lki, controller).is_none());
    assert!(!engine.rules_query().duration_active(&duration));
    assert_eq!(admitted_duration(engine.rules_query(), &DurationKind::WhileSource, &lki, controller), Some(Duration::Permanent), "until-source-departure is an event deadline rather than a for-as-long-as condition");
    assert!(admitted_duration(engine.rules_query(), &condition, &other, controller).is_some());
    assert!(admitted_duration(engine.rules_query(), &DurationKind::UntilEndOfTurn, &lki, controller).is_some(), "ordinary deadlines still begin after source departure");
    let departed = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(controller)))[0];
    move_to_zone(&mut engine, departed, ZoneKind::Battlefield, None, role, 901);
    let returned = engine.objects_in(engine.location(ZoneKind::Battlefield, None)).iter().copied().find(|object| *object != allies[1]).unwrap();
    assert_ne!(returned, allies[0]);
    assert!(admitted_duration(engine.rules_query(), &condition, &lki, controller).is_none());
    assert!(!engine.rules_query().duration_active(&duration));
    assert_eq!(admitted_duration(engine.rules_query(), &condition, &ObjectReference::Live(returned), controller), Some(Duration::WhileSource(ObjectReference::Live(returned))));
}
