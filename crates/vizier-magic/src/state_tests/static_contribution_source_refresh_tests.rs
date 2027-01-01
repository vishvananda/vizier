use super::*;
use crate::state::{CopyState, MemoVerification, ObjectReference, ZoneKind};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

fn fixture(library: usize) -> MagicEngine {
    let pack = CardPack::from_json_lines(
        r#"
{"oracle_id":"50000000-0000-4000-8000-000000000001","name":"Scope Blessing","layout":"normal","mana_cost":"{W}{W}","type_line":"Enchantment","oracle_text":"White creatures get +1/+1."}
{"oracle_id":"50000000-0000-4000-8000-000000000002","name":"Scope Silence","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature loses all abilities."}
{"oracle_id":"50000000-0000-4000-8000-000000000003","name":"Scope Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}
"#,
    ).unwrap();
    let cards = std::iter::repeat_n(("Scope Bear", ZoneKind::Library), library)
        .chain([
            ("Scope Blessing", ZoneKind::Battlefield),
            ("Scope Blessing", ZoneKind::Battlefield),
            ("Scope Silence", ZoneKind::Hand),
        ])
        .map(|(name, zone)| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([92; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn index(engine: &MagicEngine) -> StaticContributionSourceIndex {
    engine
        .state
        .with_static_source_index(
            engine.state.root_game,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            Clone::clone,
        )
        .unwrap()
}

fn copy_without_abilities(engine: &mut MagicEngine, object: ObjectId) {
    let mut values = crate::state::derive_copiable_values(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        object,
    )
    .unwrap();
    values.abilities.clear();
    let timestamp = engine.state.next_timestamp;
    set_copy(
        engine,
        object,
        CopyState {
            copiable: values,
            copied_from: ObjectReference::Live(object),
            creator: None,
            established_at: timestamp,
            beneath: Vec::new(),
            other_face: None,
            other_face_nonmodal: false,
        },
    );
}

fn set_copy(engine: &mut MagicEngine, object: ObjectId, copy: CopyState) {
    let crate::state::Representation::CardLike(card) = &mut engine
        .state
        .objects_mut()
        .get_mut(object)
        .unwrap()
        .representation
    else {
        panic!("card");
    };
    card.copy = Some(Box::new(copy));
}

#[test]
fn one_source_write_visits_one_object_at_each_library_size() {
    // Three non-library cards bring the largest setup to the 256-card limit.
    for library in [20, 200, 253] {
        let mut engine = fixture(library);
        let before = index(&engine);
        assert_eq!(before.sources.all.len(), 2);
        let object = before.sources.all[0];
        assert_eq!(engine.state.known_static_source(object), Some(true));
        copy_without_abilities(&mut engine, object);
        assert_eq!(engine.state.known_static_source(object), None);
        crate::state::profile::begin_transition_counts();
        let after = index(&engine);
        let counts = crate::state::profile::finish_transition_counts();
        assert_eq!(after.sources.all, vec![before.sources.all[1]]);
        assert_eq!(counts.static_source_index_builds, 0, "{counts:?}");
        assert_eq!(counts.static_source_incremental_refreshes, 1);
        assert_eq!(counts.static_source_incremental_objects_visited, 1);
        let _verify = MemoVerification::enter();
        assert_eq!(index(&engine), after);
        assert_eq!(engine.state.known_static_source(object), Some(false));
    }
}

#[test]
fn source_refresh_isolates_forks_and_restores_membership_order() {
    let _verify = MemoVerification::enter();
    let parent = fixture(20);
    let original = index(&parent);
    let object = original.sources.all[0];
    let mut child = parent.clone();
    copy_without_abilities(&mut child, object);
    assert_eq!(index(&child).sources.all, vec![original.sources.all[1]]);
    assert_eq!(index(&parent), original);
    *child.state.objects_mut().get_mut(object).unwrap() =
        parent.state.objects().get(object).unwrap().clone();
    assert_eq!(index(&child).sources, original.sources);
    assert_eq!(index(&parent), original);
}

#[test]
fn source_refresh_rebuilds_after_the_write_log_overflows() {
    let mut engine = fixture(20);
    let original = index(&engine);
    let object = original.sources.all[0];
    copy_without_abilities(&mut engine, object);
    for _ in 0..33 {
        let value = engine.state.objects_mut().get_mut(object).unwrap();
        let ObjectRole::Permanent(permanent) = &mut value.role else {
            panic!("permanent")
        };
        permanent.tapped = !permanent.tapped;
    }
    crate::state::profile::begin_transition_counts();
    let after = index(&engine);
    let counts = crate::state::profile::finish_transition_counts();
    assert_eq!(counts.static_source_index_builds, 1, "{counts:?}");
    assert_eq!(counts.static_source_incremental_refreshes, 0);
    assert_eq!(after.sources.all, vec![original.sources.all[1]]);
    let _verify = MemoVerification::enter();
    assert_eq!(index(&engine), after);
}

#[test]
fn removing_the_last_ability_removal_source_clears_the_candidate_flag() {
    let _verify = MemoVerification::enter();
    let mut engine = fixture(1);
    let original = index(&engine);
    let silence = engine
        .state
        .active_objects()
        .find_map(|(id, value)| {
            (value.representation.card_like().unwrap().card_definition()
                == engine.pack.id_for_name("Scope Silence"))
            .then_some(id)
        })
        .unwrap();
    let values = crate::state::derive_copiable_values(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        silence,
    )
    .unwrap();
    let timestamp = engine.state.next_timestamp;
    for object in &original.sources.all {
        set_copy(
            &mut engine,
            *object,
            CopyState {
                copiable: values.clone(),
                copied_from: ObjectReference::Live(silence),
                creator: None,
                established_at: timestamp,
                beneath: Vec::new(),
                other_face: None,
                other_face_nonmodal: false,
            },
        );
    }
    assert_eq!(index(&engine).ability_removal_sources, original.sources.all);
    for (position, object) in original.sources.all.iter().copied().enumerate() {
        copy_without_abilities(&mut engine, object);
        assert_eq!(
            index(&engine).ability_removal_sources,
            original.sources.all[position + 1..]
        );
        assert_eq!(
            !engine
                .state
                .static_ability_removal_sources(
                    engine.state.root_game,
                    engine.pack.catalog(),
                    &engine.characteristic_rules,
                )
                .unwrap()
                .is_empty(),
            position == 0
        );
    }
}

fn plain_bear() -> (MagicEngine, ObjectId) {
    let pack = fixture(0).pack;
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![PuzzleCard {
            definition: pack.id_for_name("Scope Bear").unwrap(),
            owner: PlayerId(1),
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }],
    };
    let engine = MagicEngine::new_puzzle(MatchId([91; 16]), [93; 32], pack, &setup).unwrap();
    let id = engine
        .state
        .active_objects()
        .find(|(_, object)| matches!(object.role, ObjectRole::Permanent(_)))
        .unwrap()
        .0;
    (engine, id)
}

fn stable(engine: &MagicEngine) -> bool {
    engine.state.has_stable_battlefield(
        engine.state.active_game_id(),
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )
}

#[test]
fn stable_battlefield_tracks_damage_copies_and_forks() {
    let _verify = MemoVerification::enter();
    let (engine, id) = plain_bear();
    assert!(stable(&engine));
    assert!(!stable(&fixture(0))); // The two printed static abilities require full derivation.
    let mut branch = engine.clone();
    let damage = |branch: &mut MagicEngine, n: i64| {
        let objects = branch.state.objects_mut();
        let ObjectRole::Permanent(permanent) = &mut objects.get_mut(id).unwrap().role else {
            panic!("permanent");
        };
        permanent.damage.marked = n.into();
    };
    damage(&mut branch, 1);
    assert!(stable(&branch));
    if let ObjectRole::Permanent(permanent) =
        &mut branch.state.objects_mut().get_mut(id).unwrap().role
    {
        permanent
            .damage
            .deathtouch_sources
            .push(ObjectReference::Live(id));
    }
    assert!(!stable(&branch));
    let mut branch = engine.clone();
    damage(&mut branch, 2);
    assert!(!stable(&branch));
    assert!(stable(&engine));
    damage(&mut branch, 0);
    assert!(stable(&branch));
    copy_without_abilities(&mut branch, id);
    assert!(!stable(&branch));
    assert!(stable(&engine));
}

#[test]
fn combat_history_preserves_stability_and_deadlines_follow_forks() {
    use crate::state::{
        COULD_ATTACK, DesignationOccurrenceId, DesignationState, Duration, RIOT_HASTE_DESIGNATION,
        RuleTag, RulesSource, TypedValue,
    };
    let _verify = MemoVerification::enter();
    let (mut history, id) = plain_bear();
    let mark = DesignationState {
        id: DesignationOccurrenceId(1),
        kind: COULD_ATTACK,
        slot: 0,
        value: TypedValue::Bool(true),
        source: RulesSource::Rule(RuleTag(508_010)),
        duration: Duration::Permanent,
        created_at: history.state.next_timestamp,
    };
    history
        .state
        .objects_mut()
        .get_mut(id)
        .unwrap()
        .designations
        .push(mark);
    assert!(stable(&history));
    let deadline = history.state.next_event;
    assert!(!history.state.has_object_designation_expiring_at(deadline));
    let mut timed = history.clone();
    timed.state.objects_mut().get_mut(id).unwrap().designations[0].duration =
        Duration::UntilEvent(deadline);
    assert!(timed.state.has_object_designation_expiring_at(deadline));
    assert!(!history.state.has_object_designation_expiring_at(deadline));
    timed
        .state
        .objects_mut()
        .get_mut(id)
        .unwrap()
        .designations
        .clear();
    assert!(!timed.state.has_object_designation_expiring_at(deadline));
    for kind in [
        crate::state::BLOCKED_THIS_TURN_DESIGNATION,
        crate::state::BLOCKED_SINCE_UPKEEP_DESIGNATION,
    ] {
        history
            .state
            .objects_mut()
            .get_mut(id)
            .unwrap()
            .designations[0]
            .kind = kind;
        assert!(stable(&history));
    }
    history
        .state
        .objects_mut()
        .get_mut(id)
        .unwrap()
        .designations[0]
        .kind = RIOT_HASTE_DESIGNATION;
    assert!(!stable(&history));
}

#[test]
fn battlefield_proofs_do_not_hold_beside_a_conspiracy() {
    let _verify = MemoVerification::enter();
    let pack = CardPack::from_json_lines(
        r#"
{"oracle_id":"50000000-0000-4000-8000-000000000003","name":"Scope Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}
{"oracle_id":"50000000-0000-4000-8000-000000000004","name":"Scope Plot","layout":"normal","mana_cost":"","type_line":"Conspiracy","oracle_text":"Creatures you control have haste."}
"#,
    )
    .unwrap();
    let proofs = |names: &[(&str, ZoneKind)]| {
        let setup = PuzzleSetup {
            life: [20, 20],
            cards: names
                .iter()
                .map(|(name, zone)| PuzzleCard {
                    definition: pack.id_for_name(name).unwrap(),
                    owner: PlayerId(1),
                    zone: *zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        };
        let engine =
            MagicEngine::new_puzzle(MatchId([90; 16]), [93; 32], pack.clone(), &setup).unwrap();
        let (game, catalog) = (engine.state.active_game_id(), engine.pack.catalog());
        let rules = &engine.characteristic_rules;
        // The second reading comes from the stored flags.
        [(); 2].map(|()| {
            [
                engine.state.has_stable_battlefield(game, catalog, rules),
                engine
                    .state
                    .has_observer_free_battlefield(game, catalog, rules),
                engine
                    .state
                    .has_static_free_battlefield(game, catalog, rules),
                engine
                    .state
                    .non_pt_observer_candidates(game, catalog, rules)
                    .is_some(),
            ]
        })
    };
    let bear = ("Scope Bear", ZoneKind::Battlefield);
    assert_eq!(proofs(&[bear]), [[true; 4]; 2]);
    assert_eq!(
        proofs(&[bear, ("Scope Plot", ZoneKind::Command)]),
        [[false; 4]; 2]
    );
}

#[test]
fn observer_free_battlefield_admits_pure_pt_anthem_and_rejects_observers() {
    let _verify = MemoVerification::enter();
    let pack = crate::bench_boards::pack();
    let lord = crate::bench_boards::engine(&pack, "lord");
    let game = lord.state.active_game_id();
    assert!(
        !stable(&lord),
        "Crusade is a static P/T modifier, not SBA-stable"
    );
    assert!(
        lord.state
            .has_observer_free_battlefield(game, pack.catalog(), &lord.characteristic_rules),
        "Crusade is a pure unconditional Layer-7 P/T anthem with no observers"
    );
    assert!(
        lord.state
            .validate_static_contribution_source_index(pack.catalog(), &lord.characteristic_rules)
            .unwrap()
    );
    // Boards with triggered abilities (Dingus Egg in t25) or keywords (Defender
    // in t26) are neither stable nor observer-free.
    for name in ["t25", "t26"] {
        let board = crate::bench_boards::engine(&pack, name);
        assert!(
            !board.state.has_observer_free_battlefield(
                board.state.active_game_id(),
                board.pack.catalog(),
                &board.characteristic_rules,
            ),
            "{name} has observers and must not be observer-free"
        );
    }
}
