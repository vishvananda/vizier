use super::*;

pub(super) fn monster_modifies_only_its_host_and_replacement_removes_trample() {
    let (mut engine, subject) = fixture();
    create(&mut engine, subject, "Monster", PlayerId(1));
    let current = engine.current_characteristics(subject).unwrap();
    assert_eq!(
        (current.power, current.toughness),
        (Some(5.into()), Some(6.into()))
    );
    let keywords = &engine.pack.catalog().registries.keywords;
    let trample = keywords.id_for("Trample").unwrap();
    let flying = keywords.id_for("Flying").unwrap();
    assert!(current.keywords.contains(&trample));
    assert!(current.keywords.contains(&flying));
    create(&mut engine, subject, "Royal", PlayerId(1));
    let requests = state_based_requests(&engine.state, engine.query_environment(), true).unwrap();
    assert_eq!(requests.len(), 1);
    let batch = engine.zone_batch(&requests).unwrap();
    apply(&mut engine, MagicEventKind::ZoneChanged(batch));
    let current = engine.current_characteristics(subject).unwrap();
    assert_eq!(
        (current.power, current.toughness),
        (Some(5.into()), Some(6.into()))
    );
    assert!(!current.keywords.contains(&trample));
    assert!(current.keywords.contains(&flying));
}

pub(super) fn attached_token_batch_reserves_both_object_and_relation_ids() {
    let (mut engine, subject) = fixture();
    let definition = engine
        .pack
        .catalog()
        .tokens
        .iter()
        .find(|token| {
            engine
                .pack
                .catalog()
                .registries
                .card_names
                .id_for("Monster")
                == Some(token.name)
        })
        .unwrap()
        .id;
    let effect = ProgramEffect::TokenCreationAttached {
        definition,
        controller: PlayerId(1),
        target: TargetRef::Object(subject),
    };
    let source = ObjectReference::Live(subject);
    let mut events =
        crate::game::token_creation::plan_effect(&engine, &source, &effect, &[]).unwrap();
    let second =
        crate::game::token_creation::plan_effect(&engine, &source, &effect, &events).unwrap();
    events.extend(second);
    let relations = events
        .iter()
        .filter_map(|event| match event {
            MagicEventKind::RelationCreated(relation) => Some(relation),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(relations.len(), 2);
    assert_ne!(relations[0].id, relations[1].id);
    assert_ne!(relations[0].from, relations[1].from);
    assert_eq!(relations[0].to, relations[1].to);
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
            .unwrap();
        crate::state::apply_committed_batch(&mut replay, &[event]).unwrap();
    }
    assert_eq!(engine.state.relations().len(), 2);
    assert_eq!(
        engine.state.relations().next_ids(1),
        replay.relations().next_ids(1)
    );
}
