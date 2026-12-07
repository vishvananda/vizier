use super::{AbilityAttackerPayment, current_payment};
use crate::game::payment::ManaSourcePaymentPlan;
use crate::game::test_support::{
    BEARS, CARDS, assert_recipient_roots, setup_battlefield_with_pack,
};
use crate::state::{
    ObjectReference, ObjectRole, RegionPlacement, TargetRef, ZoneChangeRequest, ZoneKind,
};
use crate::{
    AbilityActivation, CardPack, MagicCommand, MagicOutcome, ManaAbilityActivation,
    ManaPaymentChoice,
};
use vizier_core::{MatchId, PlayerId};

#[test]
fn combat_payment_keeps_removed_attacker_and_advances_to_the_next_offer() {
    const FLATS: &str = "bf39d0f7-f689-45fd-b37b-12d1618fd6e7";
    const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
    let pack = CardPack::from_json_lines(&format!(
        "{CARDS}\n{{\"oracle_id\":\"{FLATS}\",\"name\":\"Tidal Flats\",\"layout\":\"normal\",\"mana_cost\":\"{{U}}\",\"type_line\":\"Enchantment\",\"oracle_text\":\"{{U}}{{U}}: For each attacking creature without flying, its controller may pay {{1}}. If that player doesn't, creatures you control blocking that creature gain first strike until end of turn.\"}}"
    )).expect("live combat-payment pack");
    let (mut engine, _, mut driver, attackers, defenders) = setup_battlefield_with_pack(
        MatchId([219; 16]),
        pack,
        &[BEARS, BEARS, BEARS],
        &[FLATS, ISLAND, ISLAND],
    );
    let (attacker, defender) = (PlayerId(1), PlayerId(2));
    let game = engine.state.active_game_id();
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        attacker,
        MagicCommand::DeclareAttackers {
            attackers: attackers.clone(),
            defender,
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    for &source in &defenders[1..] {
        driver.commit(
            &mut engine,
            defender,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        );
    }
    driver.commit(
        &mut engine,
        defender,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: defenders[0],
                ability_ordinal: 0,
            },
        },
    );
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
    for selected in [attackers[0], attackers[1]] {
        let pending = engine.pending_object_choice_decision().unwrap();
        assert_eq!(pending.player, attacker);
        let choice = pending.choose(selected).unwrap();
        let outcome = driver.submit(&mut engine, attacker, choice, String::new());
        assert!(matches!(
            outcome,
            MagicOutcome::SuspendedObjectChoice(_) | MagicOutcome::SuspendedPayment(_)
        ));
    }
    assert_recipient_roots(&engine);
    let source = engine.in_flight.as_ref().unwrap().subject.object();
    let context = current_payment(&engine, source).unwrap();
    let suspended = engine.in_flight.take().unwrap();
    let removal = ZoneChangeRequest::move_to(
        attackers[1],
        game,
        engine.location(ZoneKind::Graveyard, Some(attacker)),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    // Exercise the actual resolution boundary with the zone change a mana
    // producer can contribute, independently of source discovery policy.
    let outcome = crate::game::triggers::continue_attacker_ability_payment(
        &mut engine,
        suspended.meta,
        AbilityAttackerPayment {
            object: source,
            context,
            declined: false,
            source_plan: ManaSourcePaymentPlan {
                zone_change_batches: vec![vec![removal]],
                ..ManaSourcePaymentPlan::default()
            },
            payment_change: None,
            suspended,
        },
    );
    let MagicOutcome::SuspendedPayment(offer) = outcome else {
        panic!("retained offer: {outcome:?}");
    };
    assert_eq!(
        current_payment(&engine, source).unwrap().target,
        TargetRef::Object(attackers[1])
    );
    let cursor = engine.in_flight.as_ref().unwrap();
    let crate::game::in_flight::InFlightStage::Payment(choices) = &cursor.stage else {
        panic!("retained payment");
    };
    assert!(matches!(
        choices.ordered_objects[1],
        ObjectReference::LastKnown(_)
    ));
    assert_recipient_roots(&engine);

    let outcome = driver.submit(
        &mut engine,
        attacker,
        MagicCommand::ChoosePayment {
            decision_id: offer.id,
            decision_revision: offer.expected_revision,
            choice: ManaPaymentChoice::Cancel,
        },
        String::new(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    assert_eq!(
        current_payment(&engine, source).unwrap().target,
        TargetRef::Object(attackers[2])
    );
    assert_recipient_roots(&engine);
}
