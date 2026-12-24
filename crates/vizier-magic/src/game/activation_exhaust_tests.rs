use super::{CommandRejection, MagicEngine, MatchId, PlayerId, ZoneKind};
use crate::game::test_support::{CARDS, setup_battlefield};
use crate::{AbilityActivation, MagicCommand};

const SOURCE: &str = "00000000-0000-4000-8000-000000009177";
fn cards(text: &str) -> String {
    format!(
        "{CARDS}\n{}",
        serde_json::json!({
            "oracle_id": SOURCE, "name": "Generic Exhaust Subject", "layout": "normal",
            "type_line": "Creature", "mana_cost": "{0}", "power": "2", "toughness": "3",
            "oracle_text": text, "keywords": ["Exhaust"]
        })
    )
}
fn activation(source: vizier_core::ObjectId, ordinal: u32) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: ordinal,
        },
    }
}

pub(super) fn exhaust_tracks_ability_and_object_before_resolution_across_turns_and_reentry() {
    let text = "Exhaust — {0}: Put two +1/+1 counters on this creature.\nExhaust — {0}: Put a double strike counter on this creature.\n{0}: Return this creature to its owner's hand.";
    let (mut engine, initial, mut driver, subjects, _) =
        setup_battlefield(MatchId([177; 16]), &cards(text), &[SOURCE, SOURCE], &[]);
    let player = PlayerId(1);
    let subject = subjects[0];
    let face = engine
        .state
        .active_object(subject)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .face
        .face;
    driver.commit(&mut engine, player, activation(subject, 0));
    driver.rejected(
        &mut engine,
        player,
        activation(subject, 0),
        CommandRejection::CannotPay,
    );
    assert_eq!(
        engine.activation_refusal(
            player,
            AbilityActivation {
                source: subject,
                ability_ordinal: 0,
            },
        ),
        Some("activation_limit")
    );
    driver.resolve(&mut engine);
    driver.commit(&mut engine, player, activation(subject, 1));
    driver.resolve(&mut engine);
    assert!(
        engine
            .current_characteristics(subject)
            .unwrap()
            .keywords
            .contains(
                &engine
                    .card_pack()
                    .catalog()
                    .registries
                    .keywords
                    .id_for("Double strike")
                    .unwrap()
            )
    );
    assert_eq!(
        engine
            .current_characteristics(subject)
            .unwrap()
            .power
            .unwrap()
            .get(),
        4
    );
    driver.commit(&mut engine, player, activation(subjects[1], 0));
    driver.resolve(&mut engine);
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.rejected(
        &mut engine,
        player,
        activation(subject, 0),
        CommandRejection::CannotPay,
    );
    driver.rejected(
        &mut engine,
        player,
        activation(subject, 1),
        CommandRejection::CannotPay,
    );
    driver.commit(&mut engine, player, activation(subject, 2));
    driver.resolve(&mut engine);
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)));
    let returned = *hand
        .iter()
        .find(|id| {
            engine.state.active_object(**id).is_some_and(|object| {
                object
                    .representation
                    .card_like()
                    .is_some_and(|card| card.face.face == face)
            })
        })
        .unwrap();
    while engine.active_flow().turn.phase != crate::state::PhaseKind::PrecombatMain {
        driver.pass_window(&mut engine);
    }
    driver.commit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: returned },
    );
    driver.resolve(&mut engine);
    let fresh = *engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|id| {
            **id != subjects[1]
                && engine.state.active_object(**id).is_some_and(|object| {
                    object
                        .representation
                        .card_like()
                        .is_some_and(|card| card.face.face == face)
                })
        })
        .unwrap();
    assert_ne!(fresh, subject);
    assert!(
        !engine
            .current_characteristics(fresh)
            .unwrap()
            .keywords
            .contains(
                &engine
                    .card_pack()
                    .catalog()
                    .registries
                    .keywords
                    .id_for("Double strike")
                    .unwrap()
            )
    );
    driver.commit(&mut engine, player, activation(fresh, 0));
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(fresh)
            .unwrap()
            .power
            .unwrap()
            .get(),
        4
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}

pub(super) fn exhaust_mana_ability_is_unavailable_after_untapping_and_next_turn() {
    let (mut engine, initial, mut driver, subjects, _) = setup_battlefield(
        MatchId([178; 16]),
        &cards("Exhaust — {T}: Add {C}.\n{0}: Untap this creature."),
        &[SOURCE],
        &[],
    );
    let player = PlayerId(1);
    let source = subjects[0];
    let ability = *engine
        .available_mana_abilities(player)
        .iter()
        .find(|ability| ability.source == source)
        .unwrap();
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ActivateManaAbility {
            activation: ability,
        },
    );
    driver.commit(&mut engine, player, activation(source, 1));
    driver.resolve(&mut engine);
    assert!(
        !engine
            .available_mana_abilities(player)
            .iter()
            .any(|ability| ability.source == source)
    );
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    assert!(
        !engine
            .available_mana_abilities(player)
            .iter()
            .any(|ability| ability.source == source)
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}
