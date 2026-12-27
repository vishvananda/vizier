use super::*;
use crate::state::{
    CauseRef, CommittedEvent, ContinuationId, CopyState, EventProvenance, FlowAddress, FlowStatus,
    GameInstanceId, GameInstanceState, MagicEventKind, RegionPlacement, RuleTag, RulesSource,
    SuspendedParent, TopologyDescriptor, VisibilityScope, ZoneChangeRequest,
};
use crate::{CardPack, MagicEngine};
use vizier_core::{MatchId, ValidateDomain};

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000930","name":"Scope Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000931","name":"Scope Copy Target","layout":"normal","mana_cost":"{R}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000932","name":"Scope Living Lands","layout":"normal","mana_cost":"{3}{G}","type_line":"Enchantment","oracle_text":"All Forests are 1/1 creatures that are still lands."}"#,
);

fn apply(engine: &mut MagicEngine, kind: MagicEventKind) {
    let event = CommittedEvent {
        sequence: engine.state.next_event,
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(729)),
            cause: CauseRef::Rule(RuleTag(729)),
            parent: None,
            transaction: engine.state.next_transaction,
        },
        visibility: VisibilityScope::Private,
        kind,
    };
    crate::state::apply_committed_batch(&mut engine.state, &[event]).unwrap();
}

fn child(engine: &mut MagicEngine) -> FlowAddress {
    let parent = engine.state.active_flow_address();
    let game = GameInstanceId::from_index(u32::try_from(engine.state.instances.len()).unwrap());
    let (mut child, flow) = GameInstanceState::new(
        game,
        &TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 20_i64.into()),
    )
    .unwrap();
    child.parent = Some(SuspendedParent {
        game: parent.game,
        flow: parent.flow,
        continuation: ContinuationId(1),
    });
    engine
        .state
        .instances
        .get_mut(parent.game)
        .unwrap()
        .flows
        .get_mut(parent.flow)
        .unwrap()
        .status = FlowStatus::SuspendedBySubgame { child: game };
    assert_eq!(engine.state.instances.insert(child).unwrap(), game);
    let address = FlowAddress { game, flow };
    engine.state.scheduler.active = address;
    engine.state.scheduler.runnable = [address].into();
    engine.state.scheduler.current = None;
    engine.state.validate().unwrap();
    address
}

#[test]
fn cross_game_observations_use_parent_lki_and_child_continuous_characteristics() {
    for (animate_child, phase_parent) in
        [(false, false), (true, false), (false, true), (true, true)]
    {
        let pack = CardPack::from_json_lines(CARDS).unwrap();
        let cards = [
            "00000000-0000-4000-8000-000000000930",
            "00000000-0000-4000-8000-000000000931",
            "00000000-0000-4000-8000-000000000932",
        ]
        .map(|oracle| pack.id_for_oracle(oracle).unwrap());
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"zone-scope-test1"),
            [31; 32],
            pack,
            [(PlayerId(1), cards.to_vec()), (PlayerId(2), cards.to_vec())],
            3,
        )
        .unwrap();
        let parent = engine.state.active_flow_address();
        let hand = cards.map(|definition| {
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
                .iter()
                .copied()
                .find(|object| engine.card_definition(*object) == Some(definition))
                .unwrap()
        });
        let copy = crate::state::derive_copiable_values(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            hand[1],
        )
        .unwrap();
        let old_colors = copy.colors;
        let creature_types = copy.type_line.card_types.to_vec();
        let batch = engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                hand[0],
                parent.game,
                engine.location(ZoneKind::Battlefield, None),
                RegionPlacement::Top,
                crate::game::actions::permanent(PlayerId(1), engine.state.next_timestamp, false),
            )
            .with_copy_state(CopyState {
                copiable: copy,
                copied_from: ObjectReference::Live(hand[1]),
                creator: None,
                established_at: engine.state.next_timestamp,
                beneath: Vec::new(),
                other_face: None,
                other_face_nonmodal: false,
            })])
            .unwrap();
        let old = batch.transitions[0].successors[0].object.id;
        apply(&mut engine, MagicEventKind::ZoneChanged(batch));
        if phase_parent {
            let ObjectRole::Permanent(permanent) =
                &mut engine.state.objects_mut().get_mut(old).unwrap().role
            else {
                panic!("copied permanent");
            };
            permanent.phased_out = true;
        }
        let child = child(&mut engine);
        if animate_child {
            let batch = engine
                .zone_batch(&[ZoneChangeRequest::move_to(
                    hand[2],
                    child.game,
                    engine.location(ZoneKind::Battlefield, None),
                    RegionPlacement::Top,
                    crate::game::actions::permanent(
                        PlayerId(1),
                        engine.state.next_timestamp,
                        false,
                    ),
                )])
                .unwrap();
            apply(&mut engine, MagicEventKind::ZoneChanged(batch));
        }
        let batch = engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                old,
                child.game,
                engine.location(ZoneKind::Battlefield, None),
                RegionPlacement::Top,
                crate::game::actions::permanent(PlayerId(1), engine.state.next_timestamp, false),
            )])
            .unwrap();
        apply(&mut engine, MagicEventKind::ZoneChanged(batch.clone()));
        let departing = zone_observations(
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            &batch,
            None,
        )
        .unwrap();
        let entering = zone_observations(engine.rules_query(), &batch, None).unwrap();
        assert_eq!(departing.len(), usize::from(!phase_parent));
        assert_eq!(entering.len(), 1);
        if !phase_parent {
            assert_eq!(departing[0].colors, old_colors);
            assert!(matches!(
                departing[0].reference,
                ObjectReference::LastKnown(_)
            ));
            assert!(object_matches(
                &departing[0],
                departing[0].to,
                &TargetPredicate::PermanentTypes(creature_types.clone())
            ));
            assert_eq!(departing[0].to, None);
        }
        assert!(matches!(entering[0].reference, ObjectReference::Live(_)));
        assert_ne!(entering[0].colors, old_colors);
        assert_eq!(
            object_matches(
                &entering[0],
                entering[0].to,
                &TargetPredicate::PermanentTypes(creature_types.clone())
            ),
            animate_child
        );
        assert_eq!(entering[0].from, None);

        // A bound "enchanted creature" reference still names this permanent
        // when it has ceased to be a creature before leaving the battlefield.
        let current = batch.transitions[0].successors[0].object.id;
        let death = engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                current,
                child.game,
                engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )])
            .unwrap();
        apply(&mut engine, MagicEventKind::ZoneChanged(death.clone()));
        let observed = zone_observations(engine.rules_query(), &death, None).unwrap();
        assert_eq!(observed.len(), 1);
        assert_eq!(observed[0].creature, animate_child);
        assert!(zone_change_filter_matches(
            vizier_content_magic::ZoneChangeReasonFilter::DiesOrExiled,
            &observed[0]
        ));
        // A fresh creature selection still refuses the noncreature departure.
        assert_eq!(
            object_matches(
                &observed[0],
                observed[0].to,
                &TargetPredicate::PermanentTypes(creature_types)
            ),
            animate_child
        );
    }
}
