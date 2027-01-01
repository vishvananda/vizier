//! Tests of loss causes that do not need a second printed ability.

use vizier_core::{MatchId, PlayerId};

use super::test_support::{Driver, node_fixture_pack, object_in};
use super::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, POISON_COUNTER, PuzzleCard,
    PuzzleSetup, loss, loss_replacement,
};
use crate::state::{
    EndReason, MagicEventKind, PlayerParticipation, RuleTag, RulesSource, ZoneKind,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const REVERSAL: &str = "3db00947-d568-45d7-82cd-b54b4fcb1312";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn armed() -> (MagicEngine, Driver) {
    let pack = node_fixture_pack(include_str!(
        "../../tests/printed_recipient_roots/stunning_reversal.jsonl"
    ));
    let card = |oracle, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![card(REVERSAL, A, ZoneKind::Hand)];
    cards.extend((0..4).map(|_| card(SWAMP, A, ZoneKind::Battlefield)));
    cards.extend((0..7).map(|_| card(SWAMP, A, ZoneKind::Library)));
    cards.push(card(SWAMP, B, ZoneKind::Library));
    let mut engine = MagicEngine::new_puzzle(
        MatchId([109; 16]),
        [109; 32],
        pack,
        &PuzzleSetup {
            cards,
            life: [12, 20],
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    let lands = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    for source in lands {
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: None,
                    counters_removed: None,
                    sacrifice: None,
                },
            },
        );
    }
    let object = object_in(&engine, Some(A), ZoneKind::Hand, REVERSAL);
    driver.commit(&mut engine, A, MagicCommand::CastSpell { object });
    driver.resolve(&mut engine);
    assert_eq!(
        loss_replacement::rules(engine.rules_query(), A)
            .unwrap()
            .len(),
        1
    );
    assert!(
        loss_replacement::rules(engine.rules_query(), B)
            .unwrap()
            .is_empty()
    );
    (engine, driver)
}

#[test]
fn directed_loss_uses_the_rule_once_and_lowers_positive_life() {
    let (mut engine, driver) = armed();
    let mut events = Vec::new();
    loss_replacement::directed(engine.rules_query(), A, &mut events).unwrap();
    assert!(matches!(
        engine.commit(
            driver.meta(&engine, A),
            RulesSource::Rule(loss::DIRECTED_LOSS_RULE),
            events
        ),
        MagicOutcome::Committed(_)
    ));
    let player = &engine.state.active_instance().players[&A];
    assert_eq!(player.life.get(), 1);
    assert_eq!(player.participation, PlayerParticipation::Playing);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(A)))
            .len(),
        7
    );
    let mut second = Vec::new();
    loss_replacement::directed(engine.rules_query(), A, &mut second).unwrap();
    assert!(matches!(
        second.as_slice(),
        [MagicEventKind::ParticipationChanged {
            player: A,
            after: PlayerParticipation::Lost {
                reason: EndReason::Rule(loss::DIRECTED_LOSS_RULE),
                ..
            },
            ..
        }]
    ));
}

#[test]
fn poison_is_still_lethal_on_the_following_check() {
    let (mut engine, driver) = armed();
    let event = MagicEventKind::PlayerCounterChanged {
        game: engine.state.active_game_id(),
        player: A,
        kind: POISON_COUNTER,
        before: 0_i64.into(),
        after: 10_i64.into(),
    };
    assert!(matches!(
        engine.commit(
            driver.meta(&engine, A),
            RulesSource::Rule(RuleTag(704)),
            vec![event]
        ),
        MagicOutcome::Committed(_)
    ));
    let player = &engine.state.active_instance().players[&A];
    assert_eq!(player.life.get(), 1);
    assert_eq!(player.counters[&POISON_COUNTER].get(), 10);
    assert!(matches!(
        player.participation,
        PlayerParticipation::Lost {
            reason: EndReason::Rule(_),
            ..
        }
    ));
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(A)))
            .len(),
        7
    );
}

#[test]
fn concession_bypasses_the_rule_after_checkpoint_restore() {
    let (mut engine, mut driver) = armed();
    driver.checkpoint(&engine);
    driver.commit(&mut engine, A, MagicCommand::Concede);
    let player = &engine.state.active_instance().players[&A];
    assert!(matches!(
        player.participation,
        PlayerParticipation::Conceded { .. }
    ));
    assert_eq!(player.life.get(), 12);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(A)))
            .is_empty()
    );
}
