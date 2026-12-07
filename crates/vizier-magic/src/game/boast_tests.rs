use super::test_support::{CARDS, move_to_zone, setup_battlefield};
use super::{CommandRejection, MagicCommand};
use crate::AbilityActivation;
use crate::state::{ObjectRole, TurnId, ZoneKind};
use vizier_core::{MatchId, ObjectId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000009142";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009142","name":"Generic Boaster","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Boast — {0}: Untap this creature. Put a +1/+1 counter on it.\nBoast — {0}: Put a +1/+1 counter on this creature.","keywords":["Boast"],"power":"2","toughness":"4"}"#;

fn activation(source: ObjectId, ordinal: u32) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: ordinal,
        },
    }
}

pub(crate) fn boast_tracks_attacking_incarnation_and_each_ability_through_checkpoint() {
    let cards = format!("{CARDS}\n{SOURCE}");
    let (mut engine, _, mut driver, subjects, _) = setup_battlefield(
        MatchId(*b"boast-runtime001"),
        &cards,
        &[SUBJECT, SUBJECT],
        &[],
    );
    let a = PlayerId(1);
    driver.rejected(
        &mut engine,
        a,
        activation(subjects[0], 0),
        CommandRejection::CannotPay,
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        a,
        MagicCommand::DeclareAttackers {
            attackers: vec![subjects[0]],
            defender: PlayerId(2),
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    driver.checkpoint(&engine);
    driver.rejected(
        &mut engine,
        a,
        activation(subjects[1], 0),
        CommandRejection::CannotPay,
    );
    driver.commit(&mut engine, a, activation(subjects[0], 0));
    driver.resolve(&mut engine);
    driver.rejected(
        &mut engine,
        a,
        activation(subjects[0], 0),
        CommandRejection::CannotPay,
    );
    driver.commit(&mut engine, a, activation(subjects[0], 1));
    driver.resolve(&mut engine);
    let current = engine.current_characteristics(subjects[0]).unwrap();
    assert_eq!(current.power.unwrap().get(), 4);
    driver.rejected(
        &mut engine,
        a,
        activation(subjects[0], 1),
        CommandRejection::CannotPay,
    );
}

pub(crate) fn boast_history_expires_and_reentry_is_a_new_source() {
    let cards = format!("{CARDS}\n{SOURCE}");
    let (mut engine, _, mut driver, subjects, _) =
        setup_battlefield(MatchId(*b"boast-history001"), &cards, &[SUBJECT], &[]);
    let a = PlayerId(1);
    let source = subjects[0];
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        a,
        MagicCommand::DeclareAttackers {
            attackers: vec![source],
            defender: PlayerId(2),
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    driver.commit(&mut engine, a, activation(source, 0));
    driver.resolve(&mut engine);
    // Activation legality depends on history, not remaining in combat.
    let address = engine.state.active_flow_address();
    engine
        .state
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .combat = None;
    let definition = engine.pack.id_for_oracle(SUBJECT).unwrap();
    let ability = engine.pack.abilities(definition)[0].clone();
    let other = engine.pack.abilities(definition)[1].clone();
    assert!(engine.activation_limits_hold(
        a,
        crate::game::AbilityActivation {
            source,
            ability_ordinal: other.ordinal
        },
        &other
    ));
    let turn = engine.active_flow().turn.turn;
    engine
        .state
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .turn
        .turn = TurnId(turn.0 + 1);
    assert!(!engine.activation_limits_hold(
        a,
        crate::game::AbilityActivation {
            source,
            ability_ordinal: ability.ordinal
        },
        &ability
    ));
    // A new declaration on a later turn permits the ability again.
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(source).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.last_declared_attacker_turn = Some(TurnId(turn.0 + 1));
    assert!(engine.activation_limits_hold(
        a,
        crate::game::AbilityActivation {
            source,
            ability_ordinal: ability.ordinal
        },
        &ability
    ));
    let mut new_role = engine.state.active_object(source).unwrap().role.clone();
    let ObjectRole::Permanent(permanent) = &mut new_role else {
        panic!("permanent");
    };
    permanent.last_declared_attacker_turn = None;
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(a),
        ObjectRole::ZoneCard,
        91,
    );
    let graveyard = super::test_support::object_in(&engine, Some(a), ZoneKind::Graveyard, SUBJECT);
    move_to_zone(
        &mut engine,
        graveyard,
        ZoneKind::Battlefield,
        None,
        new_role,
        92,
    );
    let returned = super::test_support::object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    assert_ne!(returned, source);
    assert!(!engine.activation_limits_hold(
        a,
        crate::game::AbilityActivation {
            source: returned,
            ability_ordinal: ability.ordinal
        },
        &ability
    ));
}
