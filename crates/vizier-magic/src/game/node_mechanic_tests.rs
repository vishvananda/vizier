//! Node-lowered mechanics: a Vehicle's crew ability (rule 702.122a) and a
//! convoke spell, whose creatures help pay (rule 702.51a).

use super::damage_interception_policy::is_creature;
use super::in_flight::InFlightSubject;
use super::test_support::{BEARS, CARDS, FOREST, oracle_fixture_pack, setup_battlefield_with_pack};
use super::tests::instance_isolation::move_card;
use crate::state::{ObjectRole, StackChoices, ZoneKind};
use crate::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const VEHICLE: &str = "00000000-0000-4000-8000-00000000a201";
const SPELL: &str = "00000000-0000-4000-8000-00000000a202";

fn line(oracle: &str) -> &'static str {
    CARDS
        .lines()
        .find(|line| line.contains(oracle))
        .expect("fixture card")
}

fn tapped(engine: &MagicEngine, object: ObjectId) -> bool {
    matches!(
        &engine.state.objects().get(object).expect("object").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    )
}

/// Crew 2 taps a creature of power 2, and its Vehicle is an artifact
/// creature until end of turn (rule 702.122a, 611.2).
#[test]
fn crew_taps_creatures_and_makes_the_vehicle_a_creature() {
    let vehicle = serde_json::json!({
        "oracle_id": VEHICLE, "name": "Generic Node Vehicle", "layout": "normal",
        "mana_cost": "{0}", "type_line": "Artifact — Vehicle", "oracle_text": "Crew 2",
        "keywords": ["Crew"], "power": "3", "toughness": "3",
    });
    let pack = oracle_fixture_pack(&format!("{vehicle}\n{}\n{}", line(FOREST), line(BEARS)));
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield_with_pack(MatchId([61; 16]), pack, &[VEHICLE, BEARS], &[]);
    driver.enter_main(&mut engine);
    let (vehicle, bears) = (first[0], first[1]);
    assert!(!is_creature(&engine.rules_query(), vehicle).expect("vehicle"));
    pay_crew(&mut engine, &mut driver, vehicle, 0, vec![bears]);
    assert!(tapped(&engine, bears));
    driver.resolve(&mut engine);
    assert!(is_creature(&engine.rules_query(), vehicle).expect("vehicle"));
    driver.finish_turn(&mut engine);
    assert!(!is_creature(&engine.rules_query(), vehicle).expect("vehicle"));
}

fn pay_crew(
    engine: &mut MagicEngine,
    driver: &mut super::test_support::Driver,
    vehicle: ObjectId,
    ability_ordinal: u32,
    crew: Vec<ObjectId>,
) {
    let outcome = driver.submit(
        engine,
        PLAYER,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: vehicle,
                ability_ordinal,
            },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("crew payment: {outcome:?}");
    };
    driver.commit(
        engine,
        PLAYER,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sacrifices: crew,
                ..PaymentSelection::default()
            }),
        },
    );
}

#[test]
fn lumbering_worldwagon_counts_the_land_found_when_it_attacks() {
    use super::test_support::{assert_recipient_roots, node_fixture_pack, object_in};
    const WAGON: &str = "7e60a641-1f2d-45ff-b3f2-d389be938b22";
    let source = serde_json::json!({
        "oracle_id": WAGON, "name": "Lumbering Worldwagon", "layout": "normal",
        "mana_cost": "{2}{G}", "type_line": "Artifact — Vehicle",
        "oracle_text": "This Vehicle's power is equal to the number of lands you control.\nWhenever this Vehicle enters or attacks, you may search your library for a basic land card, put it onto the battlefield tapped, then shuffle.\nCrew 4",
        "keywords": ["Crew"], "power": "*", "toughness": "4",
    });
    let pack = node_fixture_pack(&format!("{source}\n{}\n{}", line(FOREST), line(BEARS)));
    let ordinal = pack
        .abilities(pack.id_for_oracle(WAGON).unwrap())
        .iter()
        .find(|ability| ability.activation.is_some())
        .unwrap()
        .ordinal;
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield_with_pack(MatchId([64; 16]), pack, &[WAGON, BEARS, BEARS], &[]);
    driver.enter_main(&mut engine);
    let wagon = first[0];
    // The setup also put the entry trigger on the stack. Leave the
    // Forest in the library so that the attack alone changes power.
    driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectChoice(entry) = driver.pass_holder(&mut engine) else {
        panic!("entry search");
    };
    assert_eq!(entry.candidates, [entry.source]);
    driver.commit(&mut engine, PLAYER, entry.cancel());
    pay_crew(
        &mut engine,
        &mut driver,
        wagon,
        ordinal,
        first[1..].to_vec(),
    );
    assert!(first[1..].iter().all(|creature| tapped(&engine, *creature)));
    driver.resolve(&mut engine);
    let power = |engine: &MagicEngine| {
        engine
            .current_characteristics(wagon)
            .unwrap()
            .power
            .unwrap()
            .get()
    };
    assert_eq!(power(&engine), 2);
    assert_recipient_roots(&engine);
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::DeclareAttackers {
            attackers: vec![wagon],
            defender: PlayerId(2),
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    assert_eq!(engine.stack_objects().len(), 1);
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    let prompt = engine
        .pending_object_choice_decision()
        .expect("optional search");
    driver.next_command = engine.pending_command_id().unwrap().0;
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        prompt.choose(prompt.source).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedObjectChoice(choice) = outcome else {
        panic!("{outcome:?}")
    };
    driver.checkpoint(&engine);
    let forest = object_in(&engine, Some(PLAYER), ZoneKind::Library, FOREST);
    assert_eq!(choice.candidates, vec![forest]);
    driver.commit(&mut engine, PLAYER, choice.choose(forest).unwrap());
    assert_eq!(power(&engine), 3);
    assert_recipient_roots(&engine);
}

/// A spell with convoke is paid by tapping untapped creatures, one for
/// each generic mana or one of the creature's colors (rule 702.51a).
#[test]
fn convoke_pays_with_untapped_creatures() {
    let spell = serde_json::json!({
        "oracle_id": SPELL, "name": "Generic Node Convoke", "layout": "normal",
        "mana_cost": "{2}{G}", "type_line": "Creature — Human", "oracle_text": "Convoke",
        "keywords": ["Convoke"], "power": "2", "toughness": "2",
    });
    let pack = oracle_fixture_pack(&format!("{spell}\n{}", line(BEARS)));
    let spell_definition = pack.id_for_oracle(SPELL).expect("spell definition");
    let bears_definition = pack.id_for_oracle(BEARS).expect("bears definition");
    assert!(pack.has_keyword(spell_definition, "Convoke"));
    let hand = vec![
        spell_definition,
        bears_definition,
        bears_definition,
        bears_definition,
    ];
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"node-convoke-001"),
        [41; 32],
        pack,
        [(PLAYER, hand.clone()), (PlayerId(2), hand)],
        4,
    )
    .expect("engine");
    let in_hand = |engine: &MagicEngine, definition| {
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PLAYER)))
            .iter()
            .copied()
            .filter(|object| engine.card_definition(*object) == Some(definition))
            .collect::<Vec<_>>()
    };
    let spell = in_hand(&engine, spell_definition)[0];
    let helpers = in_hand(&engine, bears_definition)
        .into_iter()
        .map(|helper| move_card(&mut engine, helper, ZoneKind::Battlefield))
        .collect::<Vec<_>>();
    let subject = InFlightSubject::Cast(spell);
    let requirements = engine
        .requirements_for_subject(subject, &StackChoices::default())
        .expect("cost");
    let plan = engine
        .auto_pay_plan_for_subject_with_selected(PLAYER, subject, &requirements, &[])
        .expect("convoke pays");
    assert_eq!(plan.len(), 3);
    assert!(plan.iter().all(|source| source.ability_ordinal == u32::MAX));
    assert!(plan.iter().all(|source| helpers.contains(&source.source)));
}
