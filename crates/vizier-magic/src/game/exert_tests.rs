use crate::CardPack;
use crate::game::test_support::{
    CARDS, Driver, FOREST, move_to_zone, setup_battlefield_with_pack, structured_fixture_input,
};
use crate::game::{AbilityActivation, MagicCommand, MagicEngine, share_state};
use crate::state::{EXERTED_DESIGNATION, ObjectRole, ZoneKind};
use vizier_content_magic_compiler::{
    AbilityAst, AdditionalCostExtension, AdditionalCostSpec, CardCompilerInput, EffectSpec,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000e702";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000e702","name":"Generic Exert Cost Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"{0}, Exert this creature: Untap this creature.","power":"2","toughness":"2","keywords":["Exert"]}"#;

fn setup() -> (MagicEngine, Driver, ObjectId) {
    setup_with_text("{0}, Exert this creature: Untap this creature.")
}

fn setup_with_text(text: &str) -> (MagicEngine, Driver, ObjectId) {
    let mut definition: serde_json::Value = serde_json::from_str(SOURCE).unwrap();
    definition["oracle_text"] = serde_json::Value::String(text.to_owned());
    setup_with_pack(CardPack::from_json_lines(&format!("{CARDS}\n{definition}")).unwrap())
}

fn setup_with_pack(pack: CardPack) -> (MagicEngine, Driver, ObjectId) {
    let (mut engine, _, driver, first, _) =
        setup_battlefield_with_pack(MatchId(*b"exert-rule-test1"), pack, &[SUBJECT], &[]);
    let subject = first[0];
    let lands = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|id| engine.card_definition(*id) == engine.pack.id_for_oracle(FOREST))
        .collect::<Vec<_>>();
    for (index, object) in lands.into_iter().enumerate() {
        let owner = engine.owner(object).unwrap();
        move_to_zone(
            &mut engine,
            object,
            ZoneKind::Library,
            Some(owner),
            ObjectRole::ZoneCard,
            index as u64 + 1,
        );
    }
    (engine, driver, subject)
}

fn tapped(engine: &MagicEngine, object: ObjectId) -> bool {
    matches!(&engine.state.objects().get(object).unwrap().role, ObjectRole::Permanent(value) if value.tapped)
}

pub(crate) fn repeated_exert_is_not_a_tap_and_skips_exactly_one_untap_with_replay() {
    let (mut engine, mut driver, object) = setup();
    driver.enter_main(&mut engine);
    for _ in 0..2 {
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: object,
                    ability_ordinal: 0,
                },
            },
        );
        assert!(!tapped(&engine, object), "exert cost is not a tap");
        driver.resolve(&mut engine);
    }
    assert_eq!(
        engine
            .state
            .objects()
            .get(object)
            .unwrap()
            .designations
            .iter()
            .filter(|designation| designation.kind == EXERTED_DESIGNATION)
            .count(),
        2
    );
    let timestamp = engine.state.next_timestamp;
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(object).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.set_tapped(true, timestamp);
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = share_state(engine.state.clone());
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    assert!(
        tapped(&engine, object),
        "both exerts skip the same next untap"
    );
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    assert!(!tapped(&engine, object), "the following untap is ordinary");
}

pub(crate) fn exert_remembers_its_player_and_a_new_incarnation_does_not_inherit_it() {
    let (mut engine, mut driver, object) = setup();
    driver.enter_main(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: 0,
            },
        },
    );
    driver.resolve(&mut engine);
    assert!(super::restricts_untap(engine.rules_query(), object));
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(object).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.base_controller = PlayerId(2);
    assert!(!super::restricts_untap(engine.rules_query(), object));
    move_to_zone(
        &mut engine,
        object,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        9,
    );
    assert!(!engine.state.objects().contains(object));
    let returned = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(
        engine
            .state
            .objects()
            .get(returned)
            .unwrap()
            .designations
            .iter()
            .all(|value| value.kind != EXERTED_DESIGNATION)
    );
}

pub(crate) fn typed_exert_action_executes_without_tapping() {
    let input = structured_fixture_input(SOURCE, |_, abilities| {
        let AbilityAst::ActivatedEffects {
            additional_costs,
            effects,
            ..
        } = &mut abilities[0].ast
        else {
            panic!("exert activation");
        };
        assert_eq!(
            *additional_costs,
            [AdditionalCostSpec::Extension(
                AdditionalCostExtension::ExertSource
            )]
        );
        additional_costs.clear();
        *effects = vec![EffectSpec::ExertObject];
    });
    let mut inputs = CARDS
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| CardCompilerInput::Oracle(serde_json::from_str(line).unwrap()))
        .collect::<Vec<_>>();
    inputs.push(input);
    let (mut engine, mut driver, object) =
        setup_with_pack(CardPack::from_compiler_inputs(inputs).unwrap());
    driver.enter_main(&mut engine);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: 0,
            },
        },
    );
    assert!(!super::restricts_untap(engine.rules_query(), object));
    driver.resolve(&mut engine);
    assert!(!tapped(&engine, object));
    assert!(super::restricts_untap(engine.rules_query(), object));
}

pub(crate) fn attack_exert_choice_is_optional_validated_and_replayed_before_triggers() {
    for exert in [false, true] {
        let text = "You may exert this creature as it attacks. When you do, draw a card.\nWhenever this creature attacks, it gets +2/+2 until end of turn.";
        let (mut engine, mut driver, object) = setup_with_text(text);
        driver.enter_main(&mut engine);
        driver.enter_attack_declaration(&mut engine);
        let outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers: vec![object],
                defender: PlayerId(2),
                bands: Vec::new(),
            },
            String::new(),
        );
        let crate::MagicOutcome::SuspendedObjectGroup(decision) = outcome else {
            panic!("exert decision: {outcome:?}");
        };
        assert_eq!(decision.candidates, vec![object]);
        assert!(!tapped(&engine, object));
        assert!(!super::restricts_untap(engine.rules_query(), object));
        driver.checkpoint(&engine);
        let invalid = MagicCommand::ChooseObjectGroup {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            objects: vec![object, object],
        };
        let before = engine.serialization_record();
        assert_eq!(
            driver.submit(&mut engine, PlayerId(1), invalid, String::new()),
            crate::MagicOutcome::Rejected(crate::CommandRejection::IllegalObjectDecision)
        );
        assert_eq!(engine.serialization_record(), before);
        driver.commit(
            &mut engine,
            PlayerId(1),
            decision
                .choose(if exert { vec![object] } else { Vec::new() })
                .unwrap(),
        );
        assert!(tapped(&engine, object));
        assert_eq!(super::restricts_untap(engine.rules_query(), object), exert);
        // Both ordinary attack and reflexive exert observations share one trigger transaction.
        driver.finish_turn(&mut engine);
    }
}
