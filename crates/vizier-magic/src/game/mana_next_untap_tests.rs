use crate::game::test_support::{CARDS, Driver, FOREST, move_to_zone, setup_battlefield};
use crate::game::{AbilityActivation, MagicCommand, MagicEngine, ManaAbilityActivation};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, ObjectId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000a701";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a701","name":"Generic Resting Land","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {C}.\n{T}: Add {B} or {R}. This land doesn't untap during your next untap step.\n{0}: Untap this land."}"#;

fn setup() -> (MagicEngine, Driver, Vec<ObjectId>) {
    let (mut engine, _, driver, first, _) = setup_battlefield(
        MatchId([171; 16]),
        &format!("{CARDS}\n{SOURCE}"),
        &[SUBJECT, SUBJECT],
        &[],
    );
    // Put setup-only lands back in the libraries for the multi-turn proof.
    let filler = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == engine.pack.id_for_oracle(FOREST))
        .collect::<Vec<_>>();
    for (index, object) in filler.into_iter().enumerate() {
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
    (engine, driver, first)
}

fn tapped(engine: &MagicEngine, object: ObjectId) -> bool {
    matches!(&engine.state.objects().get(object).unwrap().role, ObjectRole::Permanent(permanent) if permanent.tapped)
}

fn activate(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    source: ObjectId,
    color: Option<crate::state::ManaKind>,
) {
    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source,
                ability_ordinal: u32::from(color.is_some()),
                mana_kind: color.map(Into::into),
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
}

pub(crate) fn chosen_mana_skips_one_untap_while_colorless_recovers_with_replay() {
    for color in [crate::state::ManaKind::Black, crate::state::ManaKind::Red] {
        let (mut engine, mut driver, sources) = setup();
        driver.enter_main(&mut engine);
        driver.checkpoint(&engine);
        activate(&mut engine, &mut driver, sources[0], Some(color));
        activate(&mut engine, &mut driver, sources[1], None);
        crate::game::test_support::assert_recipient_roots(&engine);
        assert!(tapped(&engine, sources[0]));
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Stack, None))
                .is_empty()
        );
        assert_eq!(
            engine
                .player(PlayerId(1))
                .unwrap()
                .mana
                .iter()
                .filter(|unit| unit.kind == color)
                .map(|unit| unit.amount.get())
                .sum::<i64>(),
            1
        );
        driver.finish_turn(&mut engine);
        driver.finish_turn(&mut engine);
        driver.enter_main(&mut engine);
        assert!(tapped(&engine, sources[0]));
        assert!(!tapped(&engine, sources[1]));
        crate::game::test_support::assert_recipient_roots(&engine);
        driver.finish_turn(&mut engine);
        driver.finish_turn(&mut engine);
        driver.enter_main(&mut engine);
        assert!(!tapped(&engine, sources[0]));
    }
}

pub(crate) fn other_untaps_work_and_repeated_activations_skip_the_same_step() {
    let (mut engine, mut driver, sources) = setup();
    driver.enter_main(&mut engine);
    driver.checkpoint(&engine);
    let source = sources[0];
    for color in [crate::state::ManaKind::Black, crate::state::ManaKind::Red] {
        activate(&mut engine, &mut driver, source, Some(color));
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 2,
                },
            },
        );
        driver.resolve(&mut engine);
        assert!(
            !tapped(&engine, source),
            "the restriction permits untapping outside the untap step"
        );
    }
    // Tapping by the ordinary ability neither consumes nor extends either restriction.
    activate(&mut engine, &mut driver, source, None);
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    assert!(tapped(&engine, source));
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    assert!(
        !tapped(&engine, source),
        "both activations skip the same next step"
    );
}

pub(crate) fn next_untap_restriction_stays_with_the_activating_player() {
    let (mut engine, mut driver, sources) = setup();
    driver.enter_main(&mut engine);
    let source = sources[0];
    activate(
        &mut engine,
        &mut driver,
        source,
        Some(crate::state::ManaKind::Black),
    );
    assert!(crate::state::untap_step_restricted(&engine.state, source, PlayerId(1), true).unwrap());
    assert!(
        !crate::state::untap_step_restricted(&engine.state, source, PlayerId(2), true).unwrap()
    );
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(source).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.base_controller = PlayerId(2);
    assert_eq!(engine.controller(source), Some(PlayerId(2)));
    assert!(
        !crate::state::untap_step_restricted(
            &engine.state,
            source,
            engine.controller(source).unwrap(),
            true
        )
        .unwrap()
    );
}

#[test]
fn concurrent_restrictions_do_not_follow_a_reentered_land() {
    let (mut engine, mut driver, sources) = setup();
    driver.enter_main(&mut engine);
    for (source, color) in sources
        .iter()
        .zip([crate::state::ManaKind::Black, crate::state::ManaKind::Red])
    {
        activate(&mut engine, &mut driver, *source, Some(color));
        assert!(
            crate::state::untap_step_restricted(&engine.state, *source, PlayerId(1), true).unwrap()
        );
    }
    let role = engine.state.objects().get(sources[0]).unwrap().role.clone();
    move_to_zone(
        &mut engine,
        sources[0],
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        800,
    );
    let hand =
        crate::game::test_support::object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    move_to_zone(&mut engine, hand, ZoneKind::Battlefield, None, role, 801);
    let returned = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| *id != sources[1])
        .unwrap();
    assert_ne!(returned, sources[0]);
    assert!(
        !crate::state::untap_step_restricted(&engine.state, returned, PlayerId(1), true).unwrap()
    );
    assert!(
        crate::state::untap_step_restricted(&engine.state, sources[1], PlayerId(1), true).unwrap()
    );
}
