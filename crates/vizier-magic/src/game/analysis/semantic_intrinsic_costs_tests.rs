use super::*;
use crate::state::MagicCost as _;
use crate::state::{CostAdjustment, ObjectReference, RuleTag};
use vizier_core::{MatchId, ObjectId, PlayerId};

#[test]
fn printed_affinity_grants_only_its_positive_precast_reduction() {
    check_printed_reduction("Affinity for artifacts");
}

#[test]
fn printed_raid_grants_only_its_positive_precast_reduction() {
    printed_graveyard_reduction_binds_only_its_positive_precast_adjustment();
    printed_tapped_target_reduction_grants_only_its_positive_precast_adjustment();
    printed_vivid_grants_only_its_positive_precast_reduction();
    check_printed_reduction("Raid — This spell costs {1} less to cast if you attacked this turn.");
}

fn printed_vivid_grants_only_its_positive_precast_reduction() {
    check_printed_reduction(
        "Vivid — This spell costs {1} less to cast for each color among permanents you control.",
    );
}

fn printed_tapped_target_reduction_grants_only_its_positive_precast_adjustment() {
    check_printed_reduction("This spell costs {2} less to cast if it targets a tapped creature.");
}

fn printed_graveyard_reduction_binds_only_its_positive_precast_adjustment() {
    check_printed_reduction(
        "This spell costs {1} less to cast for each creature card in your graveyard.",
    );
}

fn check_printed_reduction(oracle_text: &str) {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007281","name":"Printed Affinity Witness","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Golem","oracle_text":"Affinity for artifacts","power":"2","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-000000007282","name":"Ordinary Spell Witness","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Golem","oracle_text":"","power":"2","toughness":"2"}"#;
    let source = source.replace("Affinity for artifacts", oracle_text);
    let pack = CardPack::from_json_lines(&source).unwrap();
    let definition = pack.id_for_name("Printed Affinity Witness").unwrap();
    let engine = crate::MagicEngine::new_puzzle(
        MatchId([199; 16]),
        [199; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: vec![crate::PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: crate::state::ZoneKind::Hand,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    let object =
        engine.objects_in(engine.location(crate::state::ZoneKind::Hand, Some(PlayerId(1))))[0];
    let card = engine
        .state
        .objects()
        .get(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap();
    let profile = IntrinsicSpellCosts::for_card(&pack, card);
    assert!(profile.self_reduction);
    assert!(!profile.self_increase);
    let before = RulesSource::Object(ObjectReference::Live(object));
    let after = RulesSource::Object(ObjectReference::Live(ObjectId::from_parts(19, 1)));
    let external = RulesSource::Rule(RuleTag(104));
    let mut cost = LockedCost::mana(vec![crate::state::ManaRequirement::Generic(2.into())]);
    cost.reductions = vec![
        CostAdjustment {
            source: before.clone(),
            amount: 2.into(),
        },
        CostAdjustment {
            source: external,
            amount: 1.into(),
        },
        CostAdjustment {
            source: before.clone(),
            amount: GameInt::ZERO,
        },
    ];
    cost.increases = vec![CostAdjustment {
        source: before.clone(),
        amount: 1.into(),
    }];
    let bound = profile.export(&cost, &before, &after).unwrap();
    assert_eq!(bound.reductions[0].source, after);
    assert_eq!(bound.reductions[1..], cost.reductions[1..]);
    assert_eq!(bound.increases, cost.increases);
    assert!(
        profile
            .export(&cost, &RulesSource::Rule(RuleTag(999)), &after)
            .is_none()
    );
    let mut wrong_face = card.clone();
    wrong_face.face.face = pack
        .get(pack.id_for_name("Ordinary Spell Witness").unwrap())
        .unwrap()
        .default_face;
    assert!(
        IntrinsicSpellCosts::for_card(&pack, &wrong_face)
            .export(&cost, &before, &after)
            .is_none()
    );
    let mut face_down = card.clone();
    face_down.face.face_down = Some(RuleTag(70_236));
    assert!(
        IntrinsicSpellCosts::for_card(&pack, &face_down)
            .export(&cost, &before, &after)
            .is_none()
    );
    let mut unknown = card.clone();
    unknown.face.face = vizier_content_magic::FaceDefId::from_index(u32::MAX);
    assert!(
        IntrinsicSpellCosts::for_card(&pack, &unknown)
            .export(&cost, &before, &after)
            .is_none()
    );
    let mut copied = card.clone();
    copied.copy = Some(Box::new(crate::state::CopyState {
        copiable: crate::state::derive_copiable_values(
            &engine.state,
            pack.catalog(),
            &engine.characteristic_rules,
            object,
        )
        .unwrap(),
        copied_from: ObjectReference::Live(object),
        creator: None,
        established_at: crate::state::Timestamp(1),
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    }));
    assert!(
        IntrinsicSpellCosts::for_card(&pack, &copied)
            .export(&cost, &before, &after)
            .is_none()
    );
}

#[test]
fn graveyard_name_reduction_is_an_external_source() {
    let program = vizier_content_magic::spell_graveyard_name_reduction_program(1);
    assert!(printed_self_adjustment(&program).is_none());
}
