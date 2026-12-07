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
            established_at: timestamp,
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
    for _ in 0..9 {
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
                established_at: timestamp,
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
