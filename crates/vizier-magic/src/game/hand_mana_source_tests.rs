//! A mana ability of a card in a hand: it is a source for its owner only,
//! in a priority window and in a payment (rules 113.6 and 605.3a).
use super::test_support::{
    Driver, assert_recipient_roots, engine_with_card_source, move_to_zone, object_in,
};
use super::{MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation};
use crate::state::{DamageState, ObjectRole, PermanentState, ZoneKind};
use vizier_core::{CheckedI64, MatchId, PlayerId};

const GUIDE: &str = "00000000-0000-4000-8000-000000000971";
const ELF: &str = "00000000-0000-4000-8000-000000000972";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000971","name":"Generic Spirit Guide","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Ape Spirit","oracle_text":"Exile this card from your hand: Add {G}.","keywords":[],"power":"2","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-000000000972","name":"Generic Elf","layout":"normal","mana_cost":"{G}","type_line":"Creature — Elf","oracle_text":"","keywords":[],"power":"1","toughness":"1"}"#;

fn sources(engine: &MagicEngine, player: PlayerId) -> Vec<ManaAbilityActivation> {
    engine.available_priority_mana_abilities(player)
}

#[test]
fn a_hand_card_is_a_mana_source_of_its_owner_only_while_it_is_in_the_hand() {
    let deck = [GUIDE, ELF, GUIDE, ELF, GUIDE, ELF, GUIDE, ELF];
    let mut engine = engine_with_card_source(MatchId(*b"hand-mana-source"), CARDS, &deck, &deck);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = engine.priority_holder().expect("priority");
    let hand = engine.location(ZoneKind::Hand, Some(player));
    let guide = object_in(&engine, Some(player), ZoneKind::Hand, GUIDE);
    let offered = sources(&engine, player);
    assert!(offered.iter().any(|offer| offer.source == guide));
    assert!(
        offered
            .iter()
            .all(|offer| engine.objects_in(hand).contains(&offer.source)),
        "only the guides of this hand are sources"
    );
    assert_recipient_roots(&engine);

    // A payment can name the card, and both viewers rebuild that state.
    let elf = object_in(&engine, Some(player), ZoneKind::Hand, ELF);
    let meta = driver.meta(&engine, player);
    let mut paying = engine.clone();
    let MagicOutcome::SuspendedPayment(payment) =
        paying.submit(meta, MagicCommand::CastSpell { object: elf })
    else {
        panic!("payment decision");
    };
    assert!(payment.sources.iter().any(|offer| offer.source == guide));
    assert_recipient_roots(&paying);

    driver.commit(
        &mut engine,
        player,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: guide,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    assert!(!engine.objects_in(hand).contains(&guide));
    assert_eq!(engine.player(player).expect("player").mana.len(), 1);
    assert_recipient_roots(&engine);

    // On the battlefield the ability does not function (rule 113.6).
    let next = object_in(&engine, Some(player), ZoneKind::Hand, GUIDE);
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        &mut engine,
        next,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: player,
            controlled_since: timestamp,
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
        driver.next_command,
    );
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    assert!(
        sources(&engine, player)
            .iter()
            .all(|offer| !engine.objects_in(battlefield).contains(&offer.source))
    );
}
