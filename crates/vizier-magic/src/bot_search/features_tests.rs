//! The schema's invariants: buckets are monotone, families are separable,
//! and the fold is stable. Board encodings are checked by the search tests
//! that build real positions.

use super::{
    Encoder, Family, TOKEN_SLOTS, TokenKey, count_bucket, diff_bucket, life_bucket, size_bucket,
};

#[test]
fn composition_credits_a_stolen_permanent_to_its_owner() {
    use vizier_core::{MatchId, PlayerId};

    use crate::bot_search::SearchPosition;
    use crate::{
        MagicEngine, VisiblePermanent, VisiblePermanentDefinition, VisibleStackObject,
        VisibleStackObjectKind,
    };

    let pack = crate::bench_boards::pack();
    let forest = pack.id_for_name("Forest").expect("Forest");
    let bears = pack.id_for_name("Grizzly Bears").expect("Bears");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([19; 16]),
        [8; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![forest; 40]),
            (PlayerId(2), vec![bears; 40]),
        ],
        7,
    )
    .expect("engine");
    let mut view = SearchPosition::observe(&engine.omniscient_search_root(), PlayerId(1)).view;
    view.battlefield.push(VisiblePermanent {
        handle: 1,
        definition: VisiblePermanentDefinition::Card(bears),
        owner: PlayerId(2),
        controller: PlayerId(1),
        tapped: false,
        damage: 0,
        power: Some(2),
        toughness: Some(2),
        lineage: 1,
        face_down: false,
        colors: Vec::new(),
    });
    let encoder = Encoder::new(&pack);
    let stolen = encoder.composition(&view, PlayerId(1));
    view.battlefield[0].controller = PlayerId(2);
    assert_eq!(stolen, encoder.composition(&view, PlayerId(1)));
    view.battlefield[0].owner = PlayerId(1);
    assert_ne!(stolen, encoder.composition(&view, PlayerId(1)));

    view.battlefield.clear();
    view.stack.push(VisibleStackObject {
        split_face_index: None,
        entered_at: Some(1),
        handle: 2,
        owner: PlayerId(2),
        controller: PlayerId(1),
        definition: Some(bears),
        targets: Vec::new(),
        variables: Vec::new(),
        lineage: 2,
        face_down: false,
        rules_text: Vec::new(),
        rules_text_complete: false,
        colors: Vec::new(),
        object_kind: Some(VisibleStackObjectKind::Spell),
        source: None,
        source_definition: None,
    });
    let controlled_spell = encoder.composition(&view, PlayerId(1));
    view.stack[0].controller = PlayerId(2);
    assert_eq!(controlled_spell, encoder.composition(&view, PlayerId(1)));
    view.stack[0].object_kind = Some(VisibleStackObjectKind::ActivatedAbility);
    assert_ne!(controlled_spell, encoder.composition(&view, PlayerId(1)));
}

#[test]
fn family_indexes_and_labels_are_unique() {
    let mut indexes: Vec<u32> = Family::ALL.iter().map(|family| family.index()).collect();
    indexes.sort_unstable();
    indexes.dedup();
    assert_eq!(indexes.len(), Family::ALL.len());
    let mut labels: Vec<&str> = Family::ALL.iter().map(|family| family.label()).collect();
    labels.sort_unstable();
    labels.dedup();
    assert_eq!(labels.len(), Family::ALL.len());
}

#[test]
fn every_family_round_trips_through_its_label() {
    for family in Family::ALL {
        assert_eq!(Family::from_label(family.label()), Some(family));
    }
}

#[test]
fn buckets_are_monotone() {
    for life in -5..40 {
        assert!(life_bucket(life) <= life_bucket(life + 1), "life {life}");
    }
    for difference in -30..30 {
        assert!(
            diff_bucket(difference) <= diff_bucket(difference + 1),
            "difference {difference}"
        );
    }
    for count in 0..40 {
        assert!(
            count_bucket(count) <= count_bucket(count + 1),
            "count {count}"
        );
    }
    for size in -3..30 {
        assert!(size_bucket(size) <= size_bucket(size + 1), "size {size}");
    }
}

#[test]
fn life_buckets_separate_the_last_points() {
    // A point of life near zero decides games, so those buckets are singletons.
    for life in 1..=5 {
        assert_ne!(life_bucket(life), life_bucket(life + 1), "life {life}");
    }
    // Far from zero the model does not need the resolution.
    assert_eq!(life_bucket(30), life_bucket(40));
}

#[test]
fn a_slot_depends_on_every_part_and_the_family() {
    let base = TokenKey::new(Family::Permanent, [0, 0, 0, 0]);
    for index in 0..4 {
        let mut parts = [0_u32; 4];
        parts[index] = 1;
        assert_ne!(
            base.slot(),
            TokenKey::new(Family::Permanent, parts).slot(),
            "part {index} does not reach the slot"
        );
    }
    assert_ne!(
        base.slot(),
        TokenKey::new(Family::Graveyard, [0, 0, 0, 0]).slot()
    );
}

#[test]
fn the_fold_spreads_keys_as_well_as_chance_allows() {
    // A hash into a fixed table collides; the question is whether it
    // collides more than a uniform fold would. For n keys in m slots the
    // expected number is about n^2 / 2m, and a fold that clusters shows up
    // as a large multiple of that.
    let mut slots = std::collections::BTreeSet::new();
    let mut keys = 0_u64;
    for family in Family::ALL {
        for a in 0..2 {
            for b in 0..40 {
                for c in 0..13 {
                    keys += 1;
                    slots.insert(TokenKey::new(family, [a, b, c, 0]).slot());
                }
            }
        }
    }
    let collisions = keys - u64::try_from(slots.len()).expect("slot count");
    let expected = keys * keys / (2 * u64::try_from(TOKEN_SLOTS).expect("table size"));
    assert!(
        collisions <= expected * 2,
        "{collisions} collisions in {keys} keys against about {expected} expected"
    );
}
