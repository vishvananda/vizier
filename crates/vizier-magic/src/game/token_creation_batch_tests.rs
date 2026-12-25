use super::*;
use std::collections::BTreeSet;

pub(crate) fn assert_token_proposals_reserve_distinct_objects_within_one_resolution() {
    let (mut engine, subject) = fixture();
    let definitions = engine
        .pack
        .catalog()
        .tokens
        .iter()
        .map(|token| token.id)
        .collect::<Vec<_>>();
    let source = ObjectReference::Live(subject);
    let copy_creator = ObjectReference::Live(hand(&engine, PlayerId(1), 971));
    let effects = [
        ProgramEffect::CreateToken {
            definition: definitions[0],
            creation_colors: None,
            creation_x: None,
            creation_toughness: None,
            controller: PlayerId(1),
            count: 2,
            tapped: false,
            attacking: crate::game::evaluator::TokenAttack::Not,
        },
        ProgramEffect::CreateToken {
            definition: definitions[1],
            creation_colors: None,
            creation_x: None,
            creation_toughness: None,
            controller: PlayerId(1),
            count: 1,
            tapped: true,
            attacking: crate::game::evaluator::TokenAttack::Not,
        },
        ProgramEffect::CreateCopyToken {
            definition: definitions[0],
            controller: PlayerId(1),
            target: TargetRef::Object(subject),
        },
        ProgramEffect::JobSelect {
            definition: definitions[0],
            controller: PlayerId(1),
        },
        ProgramEffect::JobSelect {
            definition: definitions[1],
            controller: PlayerId(1),
        },
        ProgramEffect::TokenCreationAttached {
            definition: definitions[0],
            controller: PlayerId(1),
            target: TargetRef::Object(subject),
        },
    ];
    let mut events = Vec::new();
    for effect in effects {
        let creator = if matches!(effect, ProgramEffect::CreateCopyToken { .. }) {
            &copy_creator
        } else {
            &source
        };
        let next = crate::game::token_creation::plan_effect(&engine, creator, &effect, &events)
            .expect("token plan");
        events.extend(next);
    }
    let objects = events
        .iter()
        .filter_map(|event| match event {
            MagicEventKind::ObjectCreated { object, .. } => Some(object),
            _ => None,
        })
        .collect::<Vec<_>>();
    let ids = objects
        .iter()
        .map(|object| object.id)
        .collect::<BTreeSet<_>>();
    assert_eq!(objects.len(), 7);
    assert_eq!(ids.len(), 7);
    assert!(matches!(&objects[2].role, ObjectRole::Permanent(permanent) if permanent.tapped));
    assert!(
        matches!(&objects[3].representation, crate::state::Representation::CardLike(card) if card.copy.is_some())
    );
    let copied_token = objects[3].id;
    assert!(matches!(&objects[3].representation,
        crate::state::Representation::CardLike(card)
            if matches!(&card.substrate, crate::state::CardSubstrate::Token { created_by, .. } if created_by == &copy_creator)));
    let mut replay = engine.state.clone();
    for kind in events {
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
        crate::state::apply_committed_batch(&mut engine.state, std::slice::from_ref(&event))
            .expect("commit distinct creations");
        crate::state::apply_committed_batch(&mut replay, &[event]).expect("replay creations");
    }
    for id in ids {
        assert!(engine.state.objects().get(id).is_some());
        assert_eq!(engine.state.objects().get(id), replay.objects().get(id));
    }
    assert_eq!(
        crate::game::object_provenance::created_by(
            engine.rules_query(),
            &ObjectReference::Live(copied_token),
            &copy_creator,
        ),
        Some(true),
    );
    assert_eq!(
        crate::game::object_provenance::created_by(
            engine.rules_query(),
            &ObjectReference::Live(copied_token),
            &source,
        ),
        Some(false),
    );
    assert_eq!(
        engine.state.objects().next_ids(1),
        replay.objects().next_ids(1)
    );
}
