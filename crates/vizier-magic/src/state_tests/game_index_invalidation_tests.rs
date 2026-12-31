use super::*;
use crate::state::event::journal::EventTransaction;

fn warm(f: &Fixture, state: &MagicState, game: GameInstanceId) {
    state
        .characteristic_effect_candidates(game, f.objects[1])
        .unwrap();
    state.conditional_duration_effect_candidates(game);
    state.proposal_effect_candidates(game, ProposalKind::LifeChange);
    state
        .static_contribution_source_candidates(
            game,
            f.pack.catalog(),
            &f.rules,
            crate::state::StaticContributionSourceScope::All,
        )
        .unwrap();
}

fn assert_warm(state: &MagicState, game: GameInstanceId) {
    assert_eq!(
        state.instances.runtime(game).unwrap().indexes.populated(),
        [true; 4]
    );
}

fn abort_after_query(
    state: &mut MagicState,
    mutation: MagicEventKind,
    query: impl FnOnce(&MagicState),
) {
    let before = state.clone();
    let hash = state.canonical_hash();
    let batch = events(
        state,
        vec![
            mutation,
            MagicEventKind::LifeChanged {
                game: state.root_game,
                player: PlayerId(1),
                before: 999_i64.into(),
                after: 0_i64.into(),
            },
        ],
    );
    let mut transaction = EventTransaction::new(state, 7);
    transaction.stage(&batch[0]).unwrap();
    query(transaction.state());
    assert_eq!(
        transaction.stage(&batch[1]),
        Err(EventApplyError::Precondition)
    );
    drop(transaction);
    assert_eq!(*state, before);
    assert_eq!(state.canonical_hash(), hash);
}

fn zone_move(f: &Fixture, destination: FlowAddress, zone: ZoneKind) -> ZoneChangeBatch {
    propose_zone_changes(
        &f.state,
        &ZoneChangeContext {
            catalog: f.pack.catalog(),
            characteristic_rules: &f.rules,
        },
        &[ZoneChangeRequest::move_to(
            f.objects[1],
            destination.game,
            f.state
                .flow_context(destination)
                .unwrap()
                .location(zone, Some(PlayerId(2)))
                .unwrap(),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )],
    )
    .unwrap()
}

#[test]
fn local_zone_changes_expire_cached_effects_without_cooling_the_parent() {
    let f = fixture();
    let child = f.games[1].game;
    let mutation = MagicEventKind::ZoneChanged(zone_move(&f, f.games[1], ZoneKind::Graveyard));
    let batch = events(&f.state, vec![mutation.clone()]);
    let mut checked = f.state.clone();
    let mut production = f.state.clone();
    for (state, validate) in [(&mut checked, true), (&mut production, false)] {
        assert_candidates(&f, state, 0);
        assert_candidates(&f, state, 1);
        if validate {
            apply_committed_batch(state, &batch).unwrap();
        } else {
            crate::state::event::apply_committed_batch_production(state, &batch).unwrap();
        }
        assert_warm(state, f.games[0].game);
        assert!(
            state
                .proposal_effect_candidates(child, ProposalKind::LifeChange)
                .is_empty()
        );
        assert!(
            state
                .conditional_duration_effect_candidates(child)
                .is_empty()
        );
        assert!(
            state
                .characteristic_effect_candidates(child, f.objects[1])
                .unwrap()
                .is_empty()
        );
        assert!(
            state
                .static_contribution_source_candidates(
                    child,
                    f.pack.catalog(),
                    &f.rules,
                    crate::state::StaticContributionSourceScope::All
                )
                .unwrap()
                .is_empty()
        );
        assert_candidates(&f, state, 0);
        assert_flat_restore(state);
    }
    assert_eq!(checked, production);
    assert_eq!(checked.canonical_hash(), production.canonical_hash());
    let mut state = f.state.clone();
    assert_candidates(&f, &state, 0);
    assert_candidates(&f, &state, 1);
    abort_after_query(&mut state, mutation, |state| {
        assert!(
            state
                .conditional_duration_effect_candidates(child)
                .is_empty()
        );
        assert!(
            state
                .proposal_effect_candidates(child, ProposalKind::LifeChange)
                .is_empty()
        );
        warm(&f, state, child);
        assert_warm(state, f.games[0].game);
    });
    assert_warm(&state, f.games[0].game);
    assert_candidates(&f, &state, 0);
    assert_candidates(&f, &state, 1);
}

#[test]
fn drawing_clears_expired_candidates_and_restores_them_on_abort() {
    let mut f = fixture();
    let library = zone_move(&f, f.games[1], ZoneKind::Library);
    f.objects[1] = library.transitions[0].successors[0].object.id;
    let batch = events(&f.state, vec![MagicEventKind::ZoneChanged(library)]);
    apply_committed_batch(&mut f.state, &batch).unwrap();
    let child = f.games[1].game;
    f.effects[1] = index_effects(&mut f.state, child, f.objects[1], PlayerId(2));
    let mutation = MagicEventKind::CardsDrawn {
        game: child,
        player: PlayerId(2),
        cards: zone_move(&f, f.games[1], ZoneKind::Hand),
    };
    let mut state = f.state.clone();
    for address in f.games {
        warm(&f, &state, address.game);
    }
    abort_after_query(&mut state, mutation.clone(), |state| {
        assert!(
            state
                .conditional_duration_effect_candidates(child)
                .is_empty()
        );
        assert!(
            state
                .proposal_effect_candidates(child, ProposalKind::LifeChange)
                .is_empty()
        );
        assert_warm(state, f.games[0].game);
    });
    assert_warm(&state, f.games[0].game);
    assert_eq!(
        state.conditional_duration_effect_candidates(child),
        vec![f.effects[1][0]]
    );
    assert_eq!(
        state.proposal_effect_candidates(child, ProposalKind::LifeChange),
        vec![f.effects[1][1]]
    );
    let batch = events(&state, vec![mutation]);
    apply_committed_batch(&mut state, &batch).unwrap();
    assert_warm(&state, f.games[0].game);
    assert!(
        state
            .conditional_duration_effect_candidates(child)
            .is_empty()
    );
    assert!(
        state
            .proposal_effect_candidates(child, ProposalKind::LifeChange)
            .is_empty()
    );
    assert_flat_restore(&state);
}

#[test]
fn cross_game_zone_rollback_restores_both_owners_but_preserves_the_third_game() {
    let mut f = fixture();
    let (begin, third) = child_events(&f.state);
    apply_committed_batch(&mut f.state, &begin).unwrap();
    let batch = zone_move(&f, f.games[0], ZoneKind::Library);
    assert_eq!(
        batch.entity_games(),
        f.games.map(|address| address.game).into()
    );
    let mut state = f.state.clone();
    for address in f.games.into_iter().chain([third]) {
        warm(&f, &state, address.game);
    }
    let allocation = std::ptr::from_ref(state.instances.runtime(third.game).unwrap());
    abort_after_query(
        &mut state,
        MagicEventKind::ZoneChanged(batch.clone()),
        |state| {
            for address in f.games {
                assert_eq!(
                    state
                        .instances
                        .runtime(address.game)
                        .unwrap()
                        .indexes
                        .populated(),
                    [false, false, false, true],
                    "static candidates remain available for mutation-log refresh"
                );
                warm(&f, state, address.game);
            }
            assert_warm(state, third.game);
        },
    );
    assert_warm(&state, third.game);
    assert_eq!(
        std::ptr::from_ref(state.instances.runtime(third.game).unwrap()),
        allocation
    );
    for index in 0..2 {
        assert_candidates(&f, &state, index);
    }
    let events = events(&state, vec![MagicEventKind::ZoneChanged(batch)]);
    apply_committed_batch(&mut state, &events).unwrap();
    assert_warm(&state, third.game);
    assert_flat_restore(&state);
}

#[test]
fn representation_rollback_discards_speculatively_rebuilt_static_candidates() {
    let mut f = fixture();
    let object = f.objects[1];
    let mut values = derive_copiable_values(&f.state, f.pack.catalog(), &f.rules, object).unwrap();
    values.abilities.clear();
    let face_rule = RuleTag(990);
    f.rules
        .register_face_down_values(face_rule, values.clone())
        .unwrap();
    let before = f
        .state
        .objects()
        .get(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .face
        .clone();
    let mut after = before.clone();
    after.face_down = Some(face_rule);
    let mutations = [
        MagicEventKind::FaceStateChanged {
            object,
            before,
            after,
        },
        MagicEventKind::CopyStateChanged {
            object,
            before: None,
            after: Some(Box::new(CopyState {
                copiable: values,
                copied_from: ObjectReference::Live(object),
                creator: None,
                established_at: f.state.next_timestamp,
                beneath: Vec::new(),
                other_face: None,
                other_face_nonmodal: false,
            })),
        },
    ];
    for mutation in mutations {
        let mut state = f.state.clone();
        for index in 0..2 {
            assert_candidates(&f, &state, index);
        }
        abort_after_query(&mut state, mutation, |state| {
            assert!(
                state
                    .static_contribution_source_candidates(
                        f.games[1].game,
                        f.pack.catalog(),
                        &f.rules,
                        crate::state::StaticContributionSourceScope::All
                    )
                    .unwrap()
                    .is_empty()
            );
            assert_warm(state, f.games[0].game);
        });
        assert_warm(&state, f.games[0].game);
        assert_candidates(&f, &state, 1);
        assert!(
            state
                .validate_static_contribution_source_index(f.pack.catalog(), &f.rules)
                .unwrap()
        );
    }
}

fn extra_card(f: &Fixture, zone: ZoneKind) -> ObjectState {
    let mut object = f.state.objects().get(f.objects[1]).unwrap().clone();
    object.id = f.state.objects().next_ids(1).unwrap()[0];
    object.location = f
        .state
        .flow_context(f.games[1])
        .unwrap()
        .location(zone, (zone != ZoneKind::Battlefield).then_some(PlayerId(2)))
        .unwrap();
    if zone != ZoneKind::Battlefield {
        object.role = ObjectRole::ZoneCard;
    }
    let Representation::CardLike(card) = &mut object.representation else {
        panic!("card")
    };
    card.substrate = CardSubstrate::Virtual {
        definition: card.card_definition().unwrap(),
        owner: PlayerId(2),
        kind: VirtualObjectKind::RulesCreated,
        created_by: f.state.next_event,
    };
    object
}

fn add_card(f: &mut Fixture, zone: ZoneKind) -> ObjectId {
    let object = extra_card(f, zone);
    let id = object.id;
    let batch = events(
        &f.state,
        vec![MagicEventKind::ObjectCreated {
            object: Box::new(object),
            placement: RegionPlacement::Top,
        }],
    );
    apply_committed_batch(&mut f.state, &batch).unwrap();
    id
}

#[test]
fn relation_rollback_restores_attachment_candidates_after_intermediate_queries() {
    let mut f = fixture();
    let target = add_card(&mut f, ZoneKind::Battlefield);
    let effect = f.effects[1][0];
    let before = f.state.effects().get(effect).unwrap().clone();
    let mut after = before.clone();
    let EffectKind::Continuous(continuous) = &mut after.kind else {
        panic!("continuous")
    };
    continuous.affected = AffectedSetPolicy::Dynamic(SOURCE_ATTACHMENT_SELECTOR);
    let batch = events(
        &f.state,
        vec![MagicEventKind::EffectChanged {
            effect,
            before: Box::new(before),
            after: Box::new(after),
        }],
    );
    apply_committed_batch(&mut f.state, &batch).unwrap();
    let relation = RelationState {
        id: f.state.relations().next_ids(1).unwrap()[0],
        game: f.games[1].game,
        kind: RelationKind::Attachment,
        from: RelationEndpoint::Object(f.objects[1]),
        to: RelationEndpoint::Object(target),
        source: RulesSource::Rule(RuleTag(729)),
        created_at: f.state.next_timestamp,
        duration: Duration::Permanent,
    };
    let mut state = f.state.clone();
    for game in f.games {
        warm(&f, &state, game.game);
    }
    let candidates = |state: &MagicState| {
        let parts = state
            .characteristic_effect_candidates(f.games[1].game, target)
            .unwrap();
        let sources = state.attachment_sources(f.games[1].game, target).unwrap();
        if parts.is_empty() {
            assert!(sources.is_empty());
        } else {
            assert_eq!(sources, &[f.objects[1]]);
        }
        assert!(
            state
                .attachment_sources(f.games[0].game, target)
                .unwrap()
                .is_empty()
        );
        parts
    };
    assert!(candidates(&state).is_empty());
    abort_after_query(
        &mut state,
        MagicEventKind::RelationCreated(relation.clone()),
        |state| {
            assert_eq!(candidates(state), vec![(effect, 0)]);
            assert_warm(state, f.games[0].game);
        },
    );
    assert!(candidates(&state).is_empty());
    assert_warm(&state, f.games[0].game);
    let batch = events(
        &state,
        vec![MagicEventKind::RelationCreated(relation.clone())],
    );
    apply_committed_batch(&mut state, &batch).unwrap();
    assert_eq!(candidates(&state), vec![(effect, 0)]);
    abort_after_query(
        &mut state,
        MagicEventKind::RelationRemoved {
            relation: relation.id,
            before: relation,
        },
        |state| {
            assert!(candidates(state).is_empty());
        },
    );
    assert_eq!(candidates(&state), vec![(effect, 0)]);
    assert_warm(&state, f.games[0].game);
    assert!(state.validate_characteristic_effect_index().unwrap());
}

#[test]
fn effect_and_object_event_rollback_only_cool_their_own_game() {
    let f = fixture();
    let before = f.state.effects().get(f.effects[1][0]).unwrap().clone();
    let mut created = before.clone();
    created.id = f.state.effects().next_ids(1).unwrap()[0];
    let mut changed = before.clone();
    changed.kind = f.state.effects().get(f.effects[1][1]).unwrap().kind.clone();
    let mutations = [
        MagicEventKind::EffectCreated(Box::new(created)),
        MagicEventKind::EffectRemoved {
            effect: before.id,
            before: Box::new(before.clone()),
        },
        MagicEventKind::EffectChanged {
            effect: before.id,
            before: Box::new(before),
            after: Box::new(changed),
        },
        MagicEventKind::ObjectCreated {
            object: Box::new(extra_card(&f, ZoneKind::Battlefield)),
            placement: RegionPlacement::Top,
        },
    ];
    for mutation in mutations {
        let mut state = f.state.clone();
        for index in 0..2 {
            assert_candidates(&f, &state, index);
        }
        abort_after_query(&mut state, mutation, |state| {
            assert_warm(state, f.games[0].game);
            warm(&f, state, f.games[1].game);
        });
        assert_warm(&state, f.games[0].game);
        for index in 0..2 {
            assert_candidates(&f, &state, index);
        }
        assert!(state.validate_characteristic_effect_index().unwrap());
        assert!(state.validate_conditional_duration_effect_index());
    }
}

#[test]
fn shuffle_and_reorder_rollback_preserve_all_entity_indexes() {
    let mut f = fixture();
    let card = add_card(&mut f, ZoneKind::Library);
    add_card(&mut f, ZoneKind::Library);
    let game = f.games[1].game;
    let mut grants = events(
        &f.state,
        vec![MagicEventKind::ObjectKnowledgeGranted {
            observation: None,
            game,
            viewer: PlayerId(1),
            grants: vec![ObjectKnowledgeGrant {
                id: KnowledgeGrantId(990),
                game,
                object: card,
                facts: KnowledgeMask(3),
                source: RulesSource::Rule(RuleTag(729)),
                created_at: f.state.next_timestamp,
                duration: Duration::Permanent,
            }],
        }],
    );
    grants[0].visibility = VisibilityScope::Players(vec![PlayerId(1)]);
    apply_committed_batch(&mut f.state, &grants).unwrap();
    let region = f
        .state
        .instances
        .get(game)
        .unwrap()
        .regions
        .get(f.state.objects().get(card).unwrap().location.region)
        .unwrap();
    let before = region.loose_objects.to_vec();
    let mut after = before.clone();
    after.reverse();
    let mut rng = vizier_core::DeterministicRng::from_snapshot(f.state.rng);
    let draw = rng.uniform_index(2).unwrap();
    let mut shuffled = before.clone();
    shuffled.swap(1, usize::try_from(draw.result).unwrap());
    let mutations = [
        MagicEventKind::RegionReordered(RegionReorderEvent {
            game,
            region: region.id,
            before: before.clone(),
            after,
            affected: before.clone(),
            before_identity_epoch: region.identity_epoch,
            after_identity_epoch: region.identity_epoch + 1,
        }),
        MagicEventKind::RegionShuffled(Box::new(RegionShuffleEvent {
            game,
            region: region.id,
            before,
            after: shuffled,
            before_identity_epoch: region.identity_epoch,
            after_identity_epoch: region.identity_epoch + 1,
            excluded: Vec::new(),
            rng_before: f.state.rng,
            rng_after: rng.snapshot(),
            draws: vec![draw],
        })),
    ];
    for mutation in mutations {
        let mut state = f.state.clone();
        for index in 0..2 {
            assert_candidates(&f, &state, index);
        }
        abort_after_query(&mut state, mutation, |state| {
            assert!(
                state.instances.get(game).unwrap().knowledge.viewers[&PlayerId(1)]
                    .object_grants
                    .is_empty()
            );
            for address in f.games {
                assert_warm(state, address.game);
            }
        });
        for address in f.games {
            assert_warm(&state, address.game);
        }
        assert_flat_restore(&state);
    }
}

#[test]
fn physical_retirement_undo_restores_the_current_owners_root_pool_without_cooling_it() {
    for owner in [PlayerId(2), PlayerId(1)] {
        let mut f = fixture();
        let child = f.games[1].game;
        let parent = f.games[0].game;
        let component = f
            .state
            .objects()
            .get(f.objects[1])
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .components()[0];
        if owner != PlayerId(2) {
            let batch = events(
                &f.state,
                vec![MagicEventKind::ComponentOwnerChanged {
                    component,
                    before: ComponentOwner::Player(PlayerId(2)),
                    after: ComponentOwner::Player(owner),
                }],
            );
            apply_committed_batch(&mut f.state, &batch).unwrap();
        }
        let batch = propose_zone_changes(
            &f.state,
            &ZoneChangeContext {
                catalog: f.pack.catalog(),
                characteristic_rules: &f.rules,
            },
            &[ZoneChangeRequest::retire(f.objects[1])],
        )
        .unwrap();
        assert_eq!(batch.entity_games(), [child].into());
        assert_eq!(batch.outside_pool_games(&f.state), [parent].into());
        let mutation = MagicEventKind::ZoneChanged(batch);
        let mut state = f.state.clone();
        for index in 0..2 {
            assert_candidates(&f, &state, index);
        }
        abort_after_query(&mut state, mutation.clone(), |state| {
            assert_eq!(
                state.instances.get(parent).unwrap().players[&owner].outside_game,
                vec![component]
            );
            assert!(state.objects().get(f.objects[1]).is_none());
            assert_warm(state, parent);
            warm(&f, state, child);
        });
        assert_warm(&state, parent);
        assert_candidates(&f, &state, 0);
        assert_candidates(&f, &state, 1);
        let mut production = state.clone();
        let batch = events(&state, vec![mutation]);
        apply_committed_batch(&mut state, &batch).unwrap();
        crate::state::event::apply_committed_batch_production(&mut production, &batch).unwrap();
        assert_eq!(production, state);
        assert_eq!(production.canonical_hash(), state.canonical_hash());
        assert_eq!(
            state.instances.get(parent).unwrap().players[&owner].outside_game,
            vec![component]
        );
        assert_warm(&state, parent);
        assert_flat_restore(&state);
    }
}

#[test]
fn unknown_ordering_games_preserve_errors_and_warm_runtimes() {
    let f = fixture();
    let game = GameInstanceId::from_index(99);
    let region = f
        .state
        .flow_context(f.games[1])
        .unwrap()
        .location(ZoneKind::Library, Some(PlayerId(2)))
        .unwrap()
        .region;
    let mutations = [
        (
            MagicEventKind::RegionReordered(RegionReorderEvent {
                game,
                region,
                before: Vec::new(),
                after: Vec::new(),
                affected: Vec::new(),
                before_identity_epoch: 0,
                after_identity_epoch: 1,
            }),
            EventApplyError::InvalidReorder,
        ),
        (
            MagicEventKind::RegionShuffled(Box::new(RegionShuffleEvent {
                game,
                region,
                before: Vec::new(),
                after: Vec::new(),
                before_identity_epoch: 0,
                after_identity_epoch: 1,
                excluded: Vec::new(),
                rng_before: f.state.rng,
                rng_after: f.state.rng,
                draws: Vec::new(),
            })),
            EventApplyError::InvalidShuffle,
        ),
    ];
    for (mutation, error) in mutations {
        let mut state = f.state.clone();
        for address in f.games {
            warm(&f, &state, address.game);
        }
        let batch = events(&state, vec![mutation]);
        assert_eq!(apply_committed_batch(&mut state, &batch), Err(error));
        assert_eq!(state, f.state);
        assert_eq!(state.canonical_hash(), f.state.canonical_hash());
        for address in f.games {
            assert_warm(&state, address.game);
        }
    }
}

#[test]
fn zone_changes_do_not_write_unreferenced_objects_in_other_games() {
    let _verification = crate::state::MemoVerification::enter();
    let f = fixture();
    let parent = f.games[0].game;
    let version = f
        .state
        .instances
        .runtime(parent)
        .unwrap()
        .objects
        .mutation();
    let mut state = f.state.clone();
    let mutation = MagicEventKind::ZoneChanged(zone_move(&f, f.games[1], ZoneKind::Graveyard));
    let batch = events(&state, vec![mutation]);
    apply_committed_batch(&mut state, &batch).unwrap();
    assert_eq!(
        state.instances.runtime(parent).unwrap().objects.mutation(),
        version
    );
    assert_eq!(
        state.objects().get(f.objects[0]),
        f.state.objects().get(f.objects[0])
    );
    assert_flat_restore(&state);
}

#[test]
fn designation_markers_follow_writes_and_keep_parent_forks_unchanged() {
    let _verification = crate::state::MemoVerification::enter();
    let f = fixture();
    assert!(f.state.objects_with_designations().is_empty());
    let mut child = f.state.clone();
    let id = f.objects[1];
    child
        .objects_mut()
        .get_mut(id)
        .unwrap()
        .designations
        .push(crate::state::DesignationState {
            id: crate::state::DesignationOccurrenceId(1),
            kind: crate::state::DesignationKindId(99),
            slot: 0,
            value: crate::state::TypedValue::Object(ObjectReference::Live(id)),
            source: RulesSource::Object(ObjectReference::Live(id)),
            created_at: f.state.next_timestamp,
            duration: crate::state::Duration::Permanent,
        });
    assert_eq!(child.objects_with_designations(), vec![id]);
    assert!(f.state.objects_with_designations().is_empty());
    child
        .objects_mut()
        .get_mut(id)
        .unwrap()
        .designations
        .clear();
    assert!(child.objects_with_designations().is_empty());
}

#[test]
fn token_markers_follow_mutable_access_and_stay_isolated_between_forks_and_games() {
    let f = fixture();
    for address in f.games {
        assert!(f.state.token_objects_in(address.game).is_empty());
    }
    let mut child = f.state.clone();
    let id = f.objects[1];
    let original = child.objects().get(id).unwrap().representation.clone();
    let Representation::CardLike(card) =
        &mut child.objects_mut().get_mut(id).unwrap().representation
    else {
        panic!("fixture card");
    };
    card.substrate = CardSubstrate::Token {
        definition: vizier_content_magic::TokenDefId::from_index(0),
        owner: PlayerId(2),
        created_by: ObjectReference::Live(f.objects[0]),
        creation_colors: None,
        creation_x: None,
    };
    assert_eq!(child.token_objects_in(f.games[1].game), vec![id]);
    assert_eq!(child.object_information_reference_candidates(), vec![id]);
    assert!(f.state.object_information_reference_candidates().is_empty());
    assert!(child.token_objects_in(f.games[0].game).is_empty());
    assert!(f.state.token_objects_in(f.games[1].game).is_empty());
    child.objects_mut().get_mut(id).unwrap().representation = original;
    assert!(child.token_objects_in(f.games[1].game).is_empty());
    assert!(child.object_information_reference_candidates().is_empty());
}

#[test]
fn face_down_marker_changes_are_local_to_each_fork() {
    let f = fixture();
    let rule = crate::state::RuleTag(1234);
    assert!(!f.state.has_face_down_rule(rule));
    let mut child = f.state.clone();
    let id = f.objects[1];
    let Representation::CardLike(card) =
        &mut child.objects_mut().get_mut(id).unwrap().representation
    else {
        panic!("fixture card");
    };
    card.face.face_down = Some(rule);
    assert!(child.has_face_down_rule(rule));
    assert!(!f.state.has_face_down_rule(rule));
    let Representation::CardLike(card) =
        &mut child.objects_mut().get_mut(id).unwrap().representation
    else {
        panic!("fixture card");
    };
    card.face.face_down = None;
    assert!(!child.has_face_down_rule(rule));
}

#[test]
fn object_marker_updates_survive_log_wrap_removal_and_forking() {
    let f = fixture();
    let rule = RuleTag(1234);
    assert!(!f.state.has_face_down_rule(rule));
    let mut child = f.state.clone();
    let id = f.objects[1];
    let _verification = MemoVerification::enter();
    // More writes than the bounded log can retain must rebuild from live data.
    for version in 0..24 {
        let Representation::CardLike(card) =
            &mut child.objects_mut().get_mut(id).unwrap().representation
        else {
            panic!("fixture card");
        };
        card.face.face_down = Some(rule);
        card.face.cast_method = Some(RuleTag(2000 + version));
    }
    assert!(child.has_face_down_rule(rule));
    assert_eq!(child.objects_cast_with(RuleTag(2023)), vec![id]);
    assert!(child.objects_cast_with(RuleTag(2000)).is_empty());
    // Individual subsequent writes take the incremental path, including removal.
    let Representation::CardLike(card) =
        &mut child.objects_mut().get_mut(id).unwrap().representation
    else {
        panic!("fixture card");
    };
    card.face.cast_method = Some(RuleTag(3000));
    assert_eq!(child.objects_cast_with(RuleTag(3000)), vec![id]);
    assert!(child.objects_cast_with(RuleTag(2023)).is_empty());
    child.objects_mut().remove(id).unwrap();
    assert!(!child.has_face_down_rule(rule));
    assert!(child.objects_cast_with(RuleTag(3000)).is_empty());
    assert!(!f.state.has_face_down_rule(rule));
    assert!(f.state.objects().get(id).is_some());
}
