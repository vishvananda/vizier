use std::collections::BTreeMap;

use vizier_content_magic::{ManaColor, ProgramId};
use vizier_core::{
    CheckedI64, DeterministicRng, EventSeq, MatchId, PlayerId, RngSnapshot, ValidateDomain,
};

use super::{
    CharacteristicEffectOperation, CharacteristicRules, PowerToughnessDelta,
    derive_characteristics, derive_controller, derive_controller_since, duration_active,
};
use crate::CardPack;
use crate::state::{
    AffectedSetPolicy, CardLikeRepresentation, CardSubstrate, Color, ContinuousEffect,
    ContinuousLayer, CounterKindId, DamageState, Duration, EffectKind, EffectKindId, EffectState,
    FaceOrientation, FaceState, LayerPart, MagicState, ObjectLineageId, ObjectLocation,
    ObjectProvenance, ObjectReference, ObjectRole, ObjectState, PermanentState,
    PowerToughnessLayer, Representation, RuleTag, RulesSource, Timestamp, TypedValue,
    VirtualObjectKind, ZoneKind,
};

const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FLYER: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000099","name":"Test Flyer","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Bird","oracle_text":"Flying","power":"1","toughness":"1","keywords":["Flying"]}"#;

#[path = "characteristics_attached_controller_tests.rs"]
mod attached_controller_tests;

fn new_state(match_id: MatchId, rng: RngSnapshot) -> MagicState {
    MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("two-player state")
}

fn test_characteristic_rules(
    counter: CounterKindId,
    effect_kind: EffectKindId,
    set_kind: EffectKindId,
    color_kind: EffectKindId,
    keyword_kind: EffectKindId,
    controller_kind: EffectKindId,
) -> CharacteristicRules {
    let mut rules = CharacteristicRules::default();
    rules
        .register_counter_delta(
            counter,
            PowerToughnessDelta {
                power: CheckedI64::new(1),
                toughness: CheckedI64::new(1),
            },
        )
        .expect("counter rule");
    rules
        .register_effect_operation(
            effect_kind,
            CharacteristicEffectOperation::AddPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            },
        )
        .expect("effect rule");
    rules
        .register_effect_operation(
            set_kind,
            CharacteristicEffectOperation::SetPowerToughness {
                target_capture: 0,
                power_capture: Some(6),
                toughness_capture: Some(7),
            },
        )
        .expect("set effect rule");
    rules
        .register_effect_operation(
            color_kind,
            CharacteristicEffectOperation::SetColor {
                target_capture: 0,
                color_capture: 3,
            },
        )
        .expect("color rule");
    rules
        .register_effect_operation(
            keyword_kind,
            CharacteristicEffectOperation::GrantKeyword {
                target_capture: 0,
                keyword_capture: 4,
            },
        )
        .expect("keyword rule");
    rules
        .register_effect_operation(
            controller_kind,
            CharacteristicEffectOperation::SetController {
                target_capture: 0,
                controller_capture: 5,
            },
        )
        .expect("controller rule");
    rules
}

fn assert_static_contribution_contracts() {
    attached_controller_tests::quag_sickness_oracle_line_builds_into_the_engine_cardpack();
    attached_controller_tests::attached_controller_counts_the_enchanted_creatures_controller_not_the_aura_controller();
    attached_controller_tests::quag_sickness_counts_swamps_controlled_by_the_aura_controller();
    super::source_graveyard_count_tests::graveyard_card_count_follows_the_source_controller();
    super::permanent_condition::life_guard_tracks_current_controller_and_inclusive_threshold();
    super::selected_count::tests::subtype_count_uses_current_control_and_excludes_self_graveyard_and_phasing();
    super::vivid::tests::vivid_colors_use_current_controller_and_ignore_phased_or_nonpermanent_objects();
    crate::state::commander::tests::control_requires_own_designated_unphased_battlefield_card();
    crate::state::commander::tests::copying_a_commander_does_not_copy_its_designation();
    super::permanent_condition::hand_condition_tracks_control_and_current_zone_only();
    super::count_scaled::tests::artifact_count_uses_current_control_types_and_phasing();
    super::creature_count_tests::creature_count_uses_current_control_phasing_and_owner_outside_battlefield();
    super::land_count_tests::land_count_uses_current_control_types_phasing_and_owner_outside_battlefield();
    super::static_selector::tests::color_selector_cases_match();
    super::static_contribution::assert_graveyard_ability_copy_contract();
}

#[test]
fn derives_power_toughness_in_sublayer_order() {
    super::mana_symbols::tests::count_tracks_costs_instead_of_colors_and_filters_zone_controller_and_phasing();
    super::permanent_condition::graveyard_count::tests::permanent_card_types_exclude_instant_sorcery_and_kindred_only();
    assert_static_contribution_contracts();
    let cards = format!("{CARDS}\n{FLYER}");
    let pack = CardPack::from_json_lines(&cards).expect("card pack");
    let definition = pack.id_for_oracle(BEARS).expect("Bears definition");
    let face = pack.get(definition).expect("Bears card").default_face;
    let rng = DeterministicRng::new(MatchId([1; 16]), [2; 32], 0).snapshot();
    let mut state = new_state(MatchId([1; 16]), rng);
    let game = state.root_game;
    let battlefield = state
        .instances
        .get(game)
        .expect("game")
        .regions
        .iter()
        .find_map(|(id, region)| (region.kind == ZoneKind::Battlefield).then_some(id))
        .expect("battlefield");
    let counter = CounterKindId(1);
    let object = state
        .objects_mut()
        .insert_with(|id| ObjectState {
            id,
            game,
            location: ObjectLocation {
                region: battlefield,
                container: None,
            },
            representation: Representation::CardLike(CardLikeRepresentation {
                substrate: CardSubstrate::Virtual {
                    definition,
                    owner: PlayerId(1),
                    kind: VirtualObjectKind::RulesCreated,
                    created_by: EventSeq(1),
                },
                face: FaceState {
                    face,
                    face_down: None,
                    orientation: FaceOrientation::Normal,
                    cast_method: None,
                    mask_payment: None,
                },
                copy: None,
            }),
            role: ObjectRole::Permanent(PermanentState {
                base_controller: PlayerId(1),
                controlled_since: Timestamp(1),
                tapped: false,
                tap_state_epoch: Timestamp(1),
                phased_out: false,
                damage: DamageState {
                    marked: CheckedI64::ZERO,
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                battlefield_timestamp: Timestamp(1),
                last_declared_attacker_turn: None,
            }),
            keyword_counter_stamps: None,
            counters: BTreeMap::from([(counter, CheckedI64::new(2))]),
            designations: Vec::new().into(),
            provenance: ObjectProvenance {
                created_by: EventSeq(1),
                prior_object: None,
                lineage: ObjectLineageId(1),
            },
            created_at: Timestamp(1),
            entered_location_at: Timestamp(1),
        })
        .expect("object");
    state
        .instances
        .get_mut(game)
        .expect("game")
        .regions
        .get_mut(battlefield)
        .expect("battlefield")
        .loose_objects
        .push(object);
    let effect_kind = EffectKindId(9);
    let set_kind = EffectKindId(13);
    let color_kind = EffectKindId(10);
    let keyword_kind = EffectKindId(11);
    let controller_kind = EffectKindId(12);
    let flying = pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .expect("Flying keyword");
    state
        .effects_mut()
        .insert_with(|id| EffectState {
            id,
            game,
            flow: None,
            source: RulesSource::Rule(RuleTag(9)),
            controller: Some(PlayerId(1)),
            created_at: Timestamp(2),
            duration: Duration::Permanent,
            program: ProgramId::from_index(0),
            kind: EffectKind::Continuous(ContinuousEffect {
                affected: AffectedSetPolicy::Locked(vec![ObjectReference::Live(object)]),
                duration_conditions: Vec::new(),
                parts: [
                    (ContinuousLayer::Control, controller_kind),
                    (
                        ContinuousLayer::PowerToughness(PowerToughnessLayer::Set),
                        set_kind,
                    ),
                    (
                        ContinuousLayer::PowerToughness(PowerToughnessLayer::Modify),
                        effect_kind,
                    ),
                    (ContinuousLayer::Color, color_kind),
                    (ContinuousLayer::Ability, keyword_kind),
                ]
                .map(|(layer, operation)| LayerPart {
                    layer,
                    operation,
                    capture_range: 0..8,
                    timestamp: Timestamp(2),
                    depends_on: Vec::new(),
                    reads: Vec::new(),
                    writes: Vec::new(),
                })
                .into(),
            }),
            captured: vec![
                TypedValue::Object(ObjectReference::Live(object)),
                TypedValue::Integer(CheckedI64::new(3)),
                TypedValue::Integer(CheckedI64::new(4)),
                TypedValue::Color(Color::Blue),
                TypedValue::KeywordAbility(flying),
                TypedValue::Player(PlayerId(2)),
                TypedValue::Integer(CheckedI64::ZERO),
                TypedValue::Integer(CheckedI64::new(2)),
            ],
        })
        .expect("effect");
    let rules = test_characteristic_rules(
        counter,
        effect_kind,
        set_kind,
        color_kind,
        keyword_kind,
        controller_kind,
    );

    let current = derive_characteristics(&state, pack.catalog(), &rules, object)
        .expect("current characteristics");

    assert_eq!(current.controller, Some(PlayerId(2)));
    assert_eq!(
        derive_controller(&state, pack.catalog(), &rules, object).expect("current controller"),
        current.controller
    );
    assert_eq!(
        derive_controller_since(&state, pack.catalog(), &rules, object)
            .expect("controller history"),
        (Some(PlayerId(2)), Some(Timestamp(2))),
    );
    assert_eq!(current.power.map(CheckedI64::get), Some(5));
    assert_eq!(current.toughness.map(CheckedI64::get), Some(8));
    assert!(current.colors.contains(ManaColor::Blue));
    assert!(!current.colors.contains(ManaColor::Green));
    assert_eq!(current.keywords, vec![flying]);
    assert!(!current.type_line.card_types.is_empty());
    assert_part_capture_ranges(&state, &pack, &rules, object);
    assert_earlier_layer_facts(&mut state, &pack, &rules, object, &current);
    assert_permanent_set_conditions(&mut state, &pack, &rules, object);

    let ObjectRole::Permanent(permanent) =
        &mut state.objects_mut().get_mut(object).expect("source").role
    else {
        panic!("permanent source")
    };
    permanent.phased_out = true;
    assert!(duration_active(
        &state,
        &Duration::WhileSource(ObjectReference::Live(object))
    ));
}

fn assert_part_capture_ranges(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    object: vizier_core::ObjectId,
) {
    let expected = derive_characteristics(state, pack.catalog(), rules, object).unwrap();
    let mut shifted = state.clone();
    let id = shifted.effects().iter().next().unwrap().0;
    let effect = shifted.effects_mut().get_mut(id).unwrap();
    let original = effect.captured.clone();
    effect.captured = vec![TypedValue::Bool(false), TypedValue::Integer(99.into())];
    let EffectKind::Continuous(continuous) = &mut effect.kind else {
        panic!("continuous effect")
    };
    for part in &mut continuous.parts {
        let start = u16::try_from(effect.captured.len()).unwrap();
        effect.captured.extend_from_slice(&original);
        part.capture_range = start..start + 8;
    }
    shifted.invalidate_characteristic_effect_index();
    shifted.validate().unwrap();
    assert_eq!(
        derive_characteristics(&shifted, pack.catalog(), rules, object).unwrap(),
        expected
    );
    let hash = shifted.canonical_hash();
    let EffectKind::Continuous(continuous) = &mut shifted.effects_mut().get_mut(id).unwrap().kind
    else {
        panic!("continuous effect")
    };
    continuous.parts[0].capture_range.start += 1;
    assert_ne!(
        shifted.canonical_hash(),
        hash,
        "start bound enters the hash"
    );
    let hash = shifted.canonical_hash();
    let EffectKind::Continuous(continuous) = &mut shifted.effects_mut().get_mut(id).unwrap().kind
    else {
        panic!("continuous effect")
    };
    continuous.parts[0].capture_range.end -= 1;
    assert_ne!(shifted.canonical_hash(), hash, "end bound enters the hash");
    let EffectKind::Continuous(continuous) = &mut shifted.effects_mut().get_mut(id).unwrap().kind
    else {
        panic!("continuous effect")
    };
    continuous.parts[0].capture_range = 0..u16::MAX;
    assert_eq!(
        shifted.validate(),
        Err(crate::state::StateValidationError::InvalidEffect)
    );
    assert_eq!(
        derive_characteristics(&shifted, pack.catalog(), rules, object),
        Err(super::CharacteristicError::InvalidEffectCaptureRange),
    );
}

fn assert_two_color_conditions(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    object: vizier_core::ObjectId,
    condition: &mut vizier_content_magic::PermanentSetCondition,
) {
    use vizier_content_magic::{PermanentSetColor, PermanentSetQuantifier};
    let holds = |condition: &vizier_content_magic::PermanentSetCondition| {
        super::CharacteristicQuery::reference(state, pack.catalog(), rules)
            .condition_holds(object, condition)
            .expect("two-color condition")
    };
    for colors in [
        (ManaColor::Green, ManaColor::Blue),
        (ManaColor::Blue, ManaColor::Green),
    ] {
        condition.predicate.color = Some(PermanentSetColor::AnyOfTwo(colors.0, colors.1));
        assert!(holds(condition), "either listed color matches");
    }
    condition.quantifier = PermanentSetQuantifier::CountAtLeast(1);
    assert!(holds(condition), "a matching object is counted");
    condition.quantifier = PermanentSetQuantifier::CountAtLeast(2);
    assert!(
        !holds(condition),
        "one matching object is never counted twice"
    );
    condition.quantifier = PermanentSetQuantifier::AnyPermanent;
    condition.predicate.color = Some(PermanentSetColor::AnyOfTwo(
        ManaColor::Black,
        ManaColor::Green,
    ));
    assert!(!holds(condition), "neither color matches");
    condition.negated = true;
    assert!(
        holds(condition),
        "negation observes the entire color alternative"
    );
    condition.negated = false;
    for (from, expected) in [
        (
            Color::Black,
            PermanentSetColor::AnyOfTwo(ManaColor::Blue, ManaColor::Green),
        ),
        (
            Color::Green,
            PermanentSetColor::AnyOfTwo(ManaColor::Black, ManaColor::Blue),
        ),
    ] {
        let substituted = super::condition_text::substitute_permanent_condition(
            pack.catalog(),
            condition,
            &[super::TextWordSubstitution::Color {
                from,
                to: Color::Blue,
            }],
        )
        .expect("substituted color condition");
        assert_eq!(substituted.predicate.color, Some(expected));
        assert!(holds(&substituted), "either color word can be substituted");
    }
    condition.predicate.color = Some(PermanentSetColor::AnyOfTwo(
        ManaColor::Black,
        ManaColor::Blue,
    ));
    let collapsed = super::condition_text::substitute_permanent_condition(
        pack.catalog(),
        condition,
        &[super::TextWordSubstitution::Color {
            from: Color::Black,
            to: Color::Blue,
        }],
    )
    .expect("collapsed color condition");
    assert_eq!(
        collapsed.predicate.color,
        Some(PermanentSetColor::Constant(ManaColor::Blue))
    );
    assert!(holds(&collapsed));
}

fn assert_permanent_set_conditions(
    state: &mut MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    object: vizier_core::ObjectId,
) {
    use vizier_content_magic::{
        CounterKind, PermanentSetColor, PermanentSetCondition, PermanentSetController,
        PermanentSetPredicate,
    };
    let mut condition = PermanentSetCondition {
        predicate: PermanentSetPredicate {
            controller: Some(PermanentSetController::SourceController),
            color: Some(PermanentSetColor::Constant(ManaColor::Blue)),
            nontoken: true,
            ..PermanentSetPredicate::default()
        },
        quantifier: vizier_content_magic::PermanentSetQuantifier::AnyPermanent,
        negated: false,
    };
    let holds = |state: &MagicState, condition: &PermanentSetCondition| {
        super::CharacteristicQuery::reference(state, pack.catalog(), rules)
            .condition_holds(object, condition)
            .expect("permanent set uses earlier-layer facts, even with P/T overflow")
    };
    assert!(
        holds(state, &condition),
        "current blue color and current control"
    );
    assert_two_color_conditions(state, pack, rules, object, &mut condition);
    condition.predicate = PermanentSetPredicate::default();
    condition.quantifier = vizier_content_magic::PermanentSetQuantifier::SourceCounterCountExact {
        counter: CounterKind::PlusOnePlusOne,
        count: 2,
    };
    assert!(
        holds(state, &condition),
        "the source reads its current counter count"
    );
    state
        .objects_mut()
        .get_mut(object)
        .expect("source")
        .counters
        .insert(crate::game::PLUS_ONE_PLUS_ONE_COUNTER, CheckedI64::new(3));
    assert!(
        !holds(state, &condition),
        "an exact source-counter condition changes when its count changes"
    );
    condition.quantifier =
        vizier_content_magic::PermanentSetQuantifier::SourceCounterCountAtLeast {
            counter: CounterKind::PlusOnePlusOne,
            count: 3,
        };
    assert!(
        holds(state, &condition),
        "the threshold sees the updated source count"
    );
    condition.quantifier =
        vizier_content_magic::PermanentSetQuantifier::SourceCounterCountAtLeast {
            counter: CounterKind::PlusOnePlusOne,
            count: 4,
        };
    assert!(
        !holds(state, &condition),
        "the threshold does not hold below its source-counter count"
    );
    condition.quantifier = vizier_content_magic::PermanentSetQuantifier::AnyPermanent;
    condition.predicate = PermanentSetPredicate {
        controller: Some(PermanentSetController::SourceController),
        color: Some(PermanentSetColor::Constant(ManaColor::Blue)),
        nontoken: true,
        ..PermanentSetPredicate::default()
    };
    condition.predicate.color = Some(PermanentSetColor::Constant(ManaColor::Green));
    assert!(
        !holds(state, &condition),
        "printed green color no longer applies"
    );
    condition.negated = true;
    assert!(holds(state, &condition), "absence negates the same set");
    condition.negated = false;
    condition.predicate.color = Some(PermanentSetColor::SourceChosenColor { slot: 1 });
    condition.predicate.controller = Some(PermanentSetController::SourceChosenPlayer { slot: 2 });
    for (index, kind, slot, value) in [
        (
            101,
            crate::state::CHOSEN_COLOR_DESIGNATION,
            1,
            TypedValue::Color(Color::Blue),
        ),
        (
            102,
            crate::state::CHOSEN_PLAYER_DESIGNATION,
            2,
            TypedValue::Player(PlayerId(2)),
        ),
    ] {
        state
            .objects_mut()
            .get_mut(object)
            .expect("source")
            .designations
            .push(crate::state::DesignationState {
                id: crate::state::DesignationOccurrenceId(index),
                kind,
                slot,
                value,
                source: RulesSource::Rule(RuleTag(48)),
                created_at: Timestamp(3),
                duration: Duration::Permanent,
            });
    }
    assert!(
        holds(state, &condition),
        "chosen slots use stored typed values"
    );
    // A color comparison reads the same chosen color, but asks whether it
    // leads the set alone instead of merely appearing in it.
    condition.quantifier = vizier_content_magic::PermanentSetQuantifier::UniqueMostCommonColor;
    assert!(
        holds(state, &condition),
        "the one permanent's color leads its set alone"
    );
    condition.predicate.color = Some(PermanentSetColor::Constant(ManaColor::Green));
    assert!(
        !holds(state, &condition),
        "a color no permanent of the set has never leads it"
    );
    condition.negated = true;
    assert!(
        holds(state, &condition),
        "the negated comparison answers for an absent color"
    );
    condition.negated = false;
    condition.predicate.color = Some(PermanentSetColor::SourceChosenColor { slot: 1 });
    condition.quantifier = vizier_content_magic::PermanentSetQuantifier::AnyPermanent;
    condition.predicate.color = Some(PermanentSetColor::SourceChosenColor { slot: 0 });
    assert!(
        !holds(state, &condition),
        "missing chosen value has no matching set"
    );
    condition.predicate.color = Some(PermanentSetColor::SourceChosenColor { slot: 1 });
    condition.predicate.exclude_source = true;
    assert!(!holds(state, &condition), "source exclusion");
    condition.predicate.exclude_source = false;

    let source_snapshot = state.objects().get(object).expect("source").clone();
    let opponent_region = source_snapshot.location.region;
    let opponent = state
        .objects_mut()
        .insert_with(|id| {
            let mut copy = source_snapshot.clone();
            copy.id = id;
            if let ObjectRole::Permanent(permanent) = &mut copy.role {
                permanent.base_controller = PlayerId(1);
                permanent.controlled_since = Timestamp(1);
            }
            copy
        })
        .expect("opponent permanent");
    state
        .instances
        .get_mut(source_snapshot.game)
        .expect("game")
        .regions
        .get_mut(opponent_region)
        .expect("battlefield")
        .loose_objects
        .push(opponent);
    condition.predicate.color = None;
    condition.predicate.controller = Some(PermanentSetController::OpponentOfSourceController);
    assert!(holds(state, &condition), "opponent-controlled permanent");

    condition.predicate.color = Some(PermanentSetColor::Constant(ManaColor::Blue));
    condition.predicate.controller = Some(PermanentSetController::SourceController);

    let ObjectRole::Permanent(permanent) =
        &mut state.objects_mut().get_mut(object).expect("source").role
    else {
        panic!("permanent")
    };
    permanent.phased_out = true;
    assert!(
        !holds(state, &condition),
        "phased-out permanents do not belong to the set"
    );
}

fn assert_earlier_layer_facts(
    state: &mut MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    object: vizier_core::ObjectId,
    current: &super::CurrentCharacteristics,
) {
    let before = super::derive_before_power_toughness(state, pack.catalog(), rules, object)
        .expect("earlier-layer facts");
    assert_eq!(before.name, current.name);
    assert_eq!(before.type_line, current.type_line);
    assert_eq!(before.colors, current.colors);
    assert_eq!(before.controller, current.controller);

    // A late-layer overflow must not affect the predicate query. This also
    // proves it does not derive the full record and simply discard its P/T.
    let effect = state.effects().iter().next().expect("effect").0;
    state
        .effects_mut()
        .get_mut(effect)
        .expect("effect")
        .captured[1] = TypedValue::Integer(CheckedI64::new(i64::MAX));
    assert_eq!(
        derive_characteristics(state, pack.catalog(), rules, object),
        Err(super::CharacteristicError::NumericOverflow),
    );
    assert_eq!(
        super::derive_before_power_toughness(state, pack.catalog(), rules, object)
            .expect("earlier layers do not evaluate P/T"),
        before,
    );
}
