//! Candidate counts must grow with relevant sources, not all source/target pairs.
use super::fixture;
use crate::CardPack;
use crate::state::{self, CharacteristicRules, MagicState, StaticContributionSourceScope};
use vizier_core::{MatchId, ObjectId, PlayerId};

const SELF: &str = "10000000-0000-4000-8000-000000000001";
const REMOVER: &str = "10000000-0000-4000-8000-000000000002";
const GLOBAL: &str = "10000000-0000-4000-8000-000000000003";
const CARDS: &str = r#"
{"oracle_id":"10000000-0000-4000-8000-000000000001","name":"Private Flyer","layout":"normal","mana_cost":"{W}","type_line":"Creature — Bird","oracle_text":"This creature gets +1/+1.\nThis creature has flying.","power":"1","toughness":"1"}
{"oracle_id":"10000000-0000-4000-8000-000000000002","name":"Grounding Field","layout":"normal","mana_cost":"{G}","type_line":"Enchantment","oracle_text":"All creatures lose flying."}
{"oracle_id":"10000000-0000-4000-8000-000000000003","name":"Public Guide","layout":"normal","mana_cost":"{W}","type_line":"Creature — Bird","oracle_text":"Creatures you control get +1/+1.","power":"1","toughness":"1"}
"#;

fn fixture(pack: &CardPack, count: usize) -> (MagicState, Vec<ObjectId>, CharacteristicRules) {
    let built = fixture::two_player_permanents(
        pack,
        SELF,
        MatchId([71; 16]),
        71,
        count,
        PlayerId(1),
        false,
    )
    .unwrap();
    (built.state, built.objects, CharacteristicRules::default())
}

fn warm(state: &MagicState, pack: &CardPack, rules: &CharacteristicRules) {
    state
        .static_contribution_source_candidates(
            state.root_game,
            pack.catalog(),
            rules,
            StaticContributionSourceScope::All,
        )
        .unwrap();
}

fn derive_all(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    objects: &[ObjectId],
) -> (
    Vec<state::CurrentCharacteristics>,
    state::profile::TransitionCounts,
) {
    state::forget_derived(state);
    state::profile::begin_transition_counts();
    let values = objects
        .iter()
        .map(|object| state::derive_characteristics(state, pack.catalog(), rules, *object).unwrap())
        .collect();
    (values, state::profile::finish_transition_counts())
}

fn replace(state: &mut MagicState, pack: &CardPack, object: ObjectId, oracle: &str) {
    let definition = pack.id_for_oracle(oracle).unwrap();
    let value = state.objects_mut().get_mut(object).unwrap();
    let state::Representation::CardLike(card) = &mut value.representation else {
        panic!("card");
    };
    card.substrate = state::CardSubstrate::Virtual {
        definition,
        owner: PlayerId(1),
        kind: state::VirtualObjectKind::RulesCreated,
        created_by: vizier_core::EventSeq(0),
    };
    card.face.face = pack.get(definition).unwrap().default_face;
}

#[test]
fn self_only_static_sources_scale_linearly_and_match_full_scan() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    for count in [8, 32, 128] {
        let (state, objects, rules) = fixture(&pack, count);
        warm(&state, &pack, &rules);
        let mut reference = state.clone();
        reference.use_full_static_source_scan_for_test();
        let (actual, counts) = derive_all(&state, &pack, &rules, &objects);
        let (expected, full) = derive_all(&reference, &pack, &rules, &objects);
        assert_eq!(actual, expected);
        assert!(actual.iter().all(|value| value.power.unwrap().get() == 2));
        assert!(
            counts.static_source_candidate_visits <= count * 4,
            "{counts:?}"
        );
        assert_eq!(counts.keyword_change_source_visits, 0);
        assert!(full.static_source_candidate_visits >= count * count);
        assert!(full.keyword_change_source_visits >= count * count);
        assert!(
            state
                .validate_static_contribution_source_index(pack.catalog(), &rules)
                .unwrap()
        );
        eprintln!(
            "{count} permanents: static visits {} -> {}; keyword visits {} -> {}",
            full.static_source_candidate_visits,
            counts.static_source_candidate_visits,
            full.keyword_change_source_visits,
            counts.keyword_change_source_visits
        );
    }
}

#[test]
fn type_layer_rematches_selectors_after_animation() {
    const ANIMATION: &str = r#"
{"oracle_id":"10000000-0000-4000-8000-000000000004","name":"Living Plane","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"World Enchantment","oracle_text":"All lands are 1/1 creatures that are still lands."}
{"oracle_id":"10000000-0000-4000-8000-000000000005","name":"Levitation","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Enchantment","oracle_text":"Creatures you control have flying."}
{"oracle_id":"10000000-0000-4000-8000-000000000006","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":""}
"#;
    let pack = CardPack::from_json_lines(&format!("{CARDS}{ANIMATION}")).unwrap();
    let flying = pack.catalog().registries.keywords.id_for("Flying").unwrap();
    for sources in [[4, 5], [5, 4]] {
        let (mut state, objects, rules) = fixture(&pack, 4);
        for (object, suffix) in objects.iter().zip([sources[0], sources[1], 3, 6]) {
            replace(
                &mut state,
                &pack,
                *object,
                &format!("10000000-0000-4000-8000-{suffix:012}"),
            );
        }
        warm(&state, &pack, &rules);
        let mut reference = state.clone();
        reference.use_full_static_source_scan_for_test();
        let (actual, _) = derive_all(&state, &pack, &rules, &objects);
        let (expected, _) = derive_all(&reference, &pack, &rules, &objects);
        assert_eq!(actual, expected);
        // The land did not match either creature selector on entry to layer 4.
        // Both the later flying grant and power/toughness modifier must see it.
        assert!(actual[3].keywords.contains(&flying));
        assert_eq!(actual[3].power.unwrap().get(), 2);
        assert_eq!(actual[3].toughness.unwrap().get(), 2);
        let animator = objects[usize::from(sources[0] != 4)];
        let state::ObjectRole::Permanent(permanent) =
            &mut state.objects_mut().get_mut(animator).unwrap().role
        else {
            panic!("permanent");
        };
        permanent.phased_out = true;
        let (without_animation, _) = derive_all(&state, &pack, &rules, &objects);
        assert!(!without_animation[3].keywords.contains(&flying));
        assert_eq!(without_animation[3].power, None);
        assert_eq!(without_animation[3].toughness, None);
    }
}

#[test]
fn global_sources_and_keyword_removal_survive_candidate_narrowing() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let (mut state, objects, rules) = fixture(&pack, 16);
    replace(&mut state, &pack, objects[0], GLOBAL);
    replace(&mut state, &pack, objects[1], REMOVER);
    warm(&state, &pack, &rules);
    let mut reference = state.clone();
    reference.use_full_static_source_scan_for_test();
    let (actual, counts) = derive_all(&state, &pack, &rules, &objects);
    let (expected, full) = derive_all(&reference, &pack, &rules, &objects);
    assert_eq!(actual, expected);
    assert!(counts.keyword_change_source_visits > 0);
    assert!(counts.keyword_change_source_visits <= objects.len() * 2);
    assert!(full.keyword_change_source_visits >= (objects.len() - 2) * objects.len());
    let flying = pack.catalog().registries.keywords.id_for("Flying").unwrap();
    assert!(
        actual[2..]
            .iter()
            .all(|value| value.power.unwrap().get() == 3 && !value.keywords.contains(&flying))
    );
    assert!(
        state
            .validate_static_contribution_source_index(pack.catalog(), &rules)
            .unwrap()
    );
    // A fixture may begin phased out without pre-game information. Real phase-in
    // events then exercise the warm candidates without fabricating phase-out LKI.
    for &object in &objects[..2] {
        let state::ObjectRole::Permanent(permanent) =
            &mut state.objects_mut().get_mut(object).unwrap().role
        else {
            panic!("permanent");
        };
        permanent.phased_out = true;
    }
    let (phased, _) = derive_all(&state, &pack, &rules, &objects);
    assert!(
        phased[2..]
            .iter()
            .all(|value| value.power.unwrap().get() == 2 && value.keywords.contains(&flying))
    );
    for &object in &objects[..2] {
        let state::ObjectRole::Permanent(before) =
            state.objects().get(object).unwrap().role.clone()
        else {
            panic!("permanent");
        };
        let mut after = before.clone();
        after.phased_out = false;
        commit(
            &mut state,
            state::MagicEventKind::PermanentChanged {
                object,
                before,
                after,
                tapped_by: None,
            },
        );
    }
    let (returned, _) = derive_all(&state, &pack, &rules, &objects);
    assert_eq!(returned, actual);
}

#[test]
fn temporary_static_ability_grants_expand_warm_candidates_until_removed() {
    use state::{
        AffectedSetPolicy, CharacteristicEffectOperation, ContinuousEffect, ContinuousLayer,
        Duration, EffectKind, EffectKindId, EffectState, LayerPart, ObjectReference, RuleTag,
        RulesSource, Timestamp, TypedValue,
    };
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let (mut state, objects, mut rules) = fixture(&pack, 16);
    let operation = EffectKindId(55001);
    rules
        .register_effect_operation(
            operation,
            CharacteristicEffectOperation::GrantAbility {
                target_capture: 0,
                ability_capture: 1,
            },
        )
        .unwrap();
    let definition = pack.get(pack.id_for_oracle(GLOBAL).unwrap()).unwrap();
    let ability = pack
        .catalog()
        .face(definition.default_face)
        .unwrap()
        .abilities[0];
    warm(&state, &pack, &rules);
    let mut values =
        state::derive_copiable_values(&state, pack.catalog(), &rules, objects[0]).unwrap();
    values.abilities.clear();
    let established_at = state.next_timestamp;
    commit(
        &mut state,
        state::MagicEventKind::CopyStateChanged {
            object: objects[0],
            before: None,
            after: Some(Box::new(state::CopyState {
                copiable: values,
                copied_from: ObjectReference::Live(objects[0]),
                creator: None,
                established_at,
                beneath: Vec::new(),
                other_face: None,
                other_face_nonmodal: false,
            })),
        },
    );
    warm(&state, &pack, &rules);
    assert!(
        !state
            .static_contribution_source_candidates(
                state.root_game,
                pack.catalog(),
                &rules,
                StaticContributionSourceScope::All
            )
            .unwrap()
            .contains(&objects[0])
    );
    let (before, _) = derive_all(&state, &pack, &rules, &objects);
    assert_eq!(before[1].power.unwrap().get(), 2);
    let game = state.root_game;
    let effect = EffectState {
        id: state.effects().next_ids(1).unwrap()[0],
        game,
        flow: None,
        source: RulesSource::Rule(RuleTag(55001)),
        controller: Some(PlayerId(1)),
        created_at: Timestamp(2),
        duration: Duration::Permanent,
        program: vizier_content_magic::ProgramId::from_index(0),
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![ObjectReference::Live(objects[0])]),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::Ability,
                operation,
                capture_range: 0..2,
                timestamp: Timestamp(2),
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: vec![
            TypedValue::Object(ObjectReference::Live(objects[0])),
            TypedValue::AbilityDefinition(ability),
        ],
    };
    commit(
        &mut state,
        state::MagicEventKind::EffectCreated(Box::new(effect.clone())),
    );
    let (granted, _) = derive_all(&state, &pack, &rules, &objects);
    assert_eq!(granted[0].power.unwrap().get(), 2);
    assert!(
        granted[1..]
            .iter()
            .all(|value| value.power.unwrap().get() == 3)
    );
    assert!(
        state
            .validate_static_contribution_source_index(pack.catalog(), &rules)
            .unwrap()
    );
    assert!(state.validate_characteristic_effect_index().unwrap());
    commit(
        &mut state,
        state::MagicEventKind::EffectRemoved {
            effect: effect.id,
            before: Box::new(effect),
        },
    );
    let (restored, counts) = derive_all(&state, &pack, &rules, &objects);
    assert_eq!(before, restored);
    assert!(counts.static_source_candidate_visits <= objects.len() * 12);
    assert!(state.validate_characteristic_effect_index().unwrap());
}

fn commit(state: &mut MagicState, kind: state::MagicEventKind) {
    let event = state::CommittedEvent {
        sequence: state.next_event,
        provenance: state::EventProvenance {
            source: state::RulesSource::Rule(state::RuleTag(55001)),
            cause: state::CauseRef::Rule(state::RuleTag(55001)),
            parent: None,
            transaction: state.next_transaction,
        },
        visibility: state::VisibilityScope::Private,
        kind,
    };
    state::apply_committed_batch_production(state, &[event]).unwrap();
}
