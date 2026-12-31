//! Aura packet recipient-impact review (base 8fa81030f4bc07f4b34895165e0d1cc223c4203f).
//! Adds `PermanentSetController::AttachedObjectController` in vizier-content-magic's
//! permanent-set model, codec and hash; Magic's layered condition evaluator
//! reads the attached object's current controller. The other clauses compose
//! existing attachment predicates, live characteristic counts, keywords,
//! entry captures and linked exile. No new action or payment continuation.
//! Positive native proof: `foundation.effects.attached_swamp_count_source_controller`,
//! `foundation.effects.attached_swamp_count_changes_with_land_departure`,
//! `foundation.effects.attached_lonely_intimidate_disabled_by_other`,
//! `foundation.effects.basic_land_aura_exiles_opposing_walker` and
//! `foundation.effects.attached_entry_tap_survives_aura_departure`.
//! Negative native proof: `foundation.effects.attached_lonely_intimidate_rejects_block`,
//! `foundation.effects.enchant_basic_land_rejects_opponent`,
//! `foundation.effects.enchant_without_flying_rechecks_resolution` and
//! `foundation.effects.basic_land_aura_early_departure_does_not_exile`.
//! These cover casting, attachment, pending triggers, control and zone changes;
//! the compiler contracts also round-trip all four compositions through artifacts.
//! Both recipient views, view serialization, independent roots and issued handles
//! remain unverified on this pre-handoff lane; native proof is not admission.
use super::*;
use vizier_content_magic::{
    PermanentSetCondition, PermanentSetController, PermanentSetPredicate, PermanentSetQuantifier,
};

pub(super) fn quag_sickness_oracle_line_builds_into_the_engine_cardpack() {
    let source = r#"{"oracle_id":"c7f2c629-0d3a-4556-951e-6bc5d74fd7bc","name":"Quag Sickness","layout":"normal","mana_cost":"{2}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets -1/-1 for each Swamp you control.","power":null,"toughness":null,"keywords":["Enchant"]}"#;
    let pack = CardPack::from_json_lines(source).expect("Quag Sickness engine cardpack");
    assert!(
        pack.id_for_oracle("c7f2c629-0d3a-4556-951e-6bc5d74fd7bc")
            .is_some()
    );
}

fn insert_creature(
    state: &mut MagicState,
    game: crate::state::GameInstanceId,
    battlefield: crate::state::RegionId,
    definition: crate::DefinitionId,
    pack: &CardPack,
    controller: PlayerId,
    lineage: u64,
) -> vizier_core::ObjectId {
    let face = pack.get(definition).expect("card definition").default_face;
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
                    owner: controller,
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
                base_controller: controller,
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
            counters: BTreeMap::new(),
            designations: Vec::new().into(),
            provenance: ObjectProvenance {
                created_by: EventSeq(1),
                prior_object: None,
                lineage: ObjectLineageId(lineage),
            },
            created_at: Timestamp(1),
            entered_location_at: Timestamp(1),
        })
        .expect("creature");
    state
        .instances
        .get_mut(game)
        .expect("game")
        .regions
        .get_mut(battlefield)
        .expect("battlefield")
        .loose_objects
        .push(object);
    object
}

pub(super) fn attached_controller_counts_the_enchanted_creatures_controller_not_the_aura_controller()
 {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let definition = pack.id_for_oracle(BEARS).expect("Bears definition");
    let rng = DeterministicRng::new(MatchId([41; 16]), [42; 32], 0).snapshot();
    let mut state = new_state(MatchId([41; 16]), rng);
    let game = state.root_game;
    let battlefield = state
        .instances
        .get(game)
        .expect("game")
        .regions
        .iter()
        .find_map(|(id, region)| (region.kind == ZoneKind::Battlefield).then_some(id))
        .expect("battlefield");
    let aura = insert_creature(
        &mut state,
        game,
        battlefield,
        definition,
        &pack,
        PlayerId(1),
        101,
    );
    let enchanted = insert_creature(
        &mut state,
        game,
        battlefield,
        definition,
        &pack,
        PlayerId(2),
        102,
    );
    state
        .relations_mut()
        .insert_with(|id| crate::state::RelationState {
            id,
            game,
            kind: crate::state::RelationKind::Attachment,
            from: crate::state::RelationEndpoint::Object(aura),
            to: crate::state::RelationEndpoint::Object(enchanted),
            source: RulesSource::Rule(RuleTag(1)),
            created_at: Timestamp(2),
            duration: Duration::Permanent,
        })
        .expect("Aura attachment");
    let creature = pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .expect("Creature type");
    let mut condition = PermanentSetCondition {
        predicate: PermanentSetPredicate {
            card_types: vec![creature],
            controller: Some(PermanentSetController::AttachedObjectController),
            ..PermanentSetPredicate::default()
        },
        quantifier: PermanentSetQuantifier::CountAtLeast(2),
        negated: false,
    };
    let rules = CharacteristicRules::default();
    let holds = |state: &MagicState, condition: &PermanentSetCondition| {
        super::super::permanent_condition::evaluate_condition(
            state,
            pack.catalog(),
            &rules,
            aura,
            condition,
        )
        .expect("attached-controller permanent count")
    };
    assert!(
        !holds(&state, &condition),
        "one enchanted-controller creature"
    );

    let other = insert_creature(
        &mut state,
        game,
        battlefield,
        definition,
        &pack,
        PlayerId(2),
        103,
    );
    assert!(
        holds(&state, &condition),
        "second creature controlled by the enchanted creature's controller"
    );

    let ObjectRole::Permanent(other_state) = &mut state.objects_mut().get_mut(other).unwrap().role
    else {
        panic!("permanent")
    };
    other_state.base_controller = PlayerId(1);
    assert!(
        !holds(&state, &condition),
        "a creature of the Aura controller is not counted"
    );
    condition.negated = true;
    assert!(
        holds(&state, &condition),
        "no other creatures enables the negated count"
    );
}

pub(super) fn quag_sickness_counts_swamps_controlled_by_the_aura_controller() {
    const QUAG: &str = r#"{"oracle_id":"c7f2c629-0d3a-4556-951e-6bc5d74fd7bc","name":"Quag Sickness","layout":"normal","mana_cost":"{2}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets -1/-1 for each Swamp you control.","power":null,"toughness":null,"keywords":["Enchant"]}"#;
    let pack =
        CardPack::from_json_lines(&format!("{CARDS}{QUAG}")).expect("card pack with Quag Sickness");
    let aura_definition = pack
        .id_for_oracle("c7f2c629-0d3a-4556-951e-6bc5d74fd7bc")
        .expect("Quag Sickness definition");
    let creature_definition = pack.id_for_oracle(BEARS).expect("Bears definition");
    let swamp = pack
        .id_for_oracle("56719f6a-1a6c-4c0a-8d21-18f7d7350b68")
        .expect("Swamp definition");
    let rng = DeterministicRng::new(MatchId([43; 16]), [44; 32], 0).snapshot();
    let mut state = new_state(MatchId([43; 16]), rng);
    let game = state.root_game;
    let battlefield = state
        .instances
        .get(game)
        .expect("game")
        .regions
        .iter()
        .find_map(|(id, region)| (region.kind == ZoneKind::Battlefield).then_some(id))
        .expect("battlefield");
    let aura = insert_creature(
        &mut state,
        game,
        battlefield,
        aura_definition,
        &pack,
        PlayerId(1),
        201,
    );
    let host = insert_creature(
        &mut state,
        game,
        battlefield,
        creature_definition,
        &pack,
        PlayerId(2),
        202,
    );
    state
        .relations_mut()
        .insert_with(|id| crate::state::RelationState {
            id,
            game,
            kind: crate::state::RelationKind::Attachment,
            from: crate::state::RelationEndpoint::Object(aura),
            to: crate::state::RelationEndpoint::Object(host),
            source: RulesSource::Rule(RuleTag(2)),
            created_at: Timestamp(2),
            duration: Duration::Permanent,
        })
        .expect("Aura attachment");
    for (controller, lineage) in [(PlayerId(1), 203), (PlayerId(1), 204), (PlayerId(2), 205)] {
        insert_creature(
            &mut state,
            game,
            battlefield,
            swamp,
            &pack,
            controller,
            lineage,
        );
    }
    let count = super::super::static_contribution::object_characteristic_count(
        &state,
        pack.catalog(),
        &CharacteristicRules::default(),
        aura,
        vizier_content_magic::CharacteristicCount::SourceControllerSwamps,
    )
    .expect("source-controller Swamp count");
    assert_eq!(count, CheckedI64::new(2));
    let current = derive_characteristics(
        &state,
        pack.catalog(),
        &CharacteristicRules::default(),
        host,
    )
    .expect("Quag Sickness host characteristics");
    assert_eq!(current.power.map(CheckedI64::get), Some(0));
    assert_eq!(current.toughness.map(CheckedI64::get), Some(0));
}
