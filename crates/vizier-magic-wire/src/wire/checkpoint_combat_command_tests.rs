use super::*;

#[test]
fn stored_combat_damage_command_round_trips() {
    let attacker = ObjectId::from_parts(3, 1);
    let first_blocker = ObjectId::from_parts(4, 1);
    let second_blocker = ObjectId::from_parts(5, 1);
    let expected = MagicCommand::AssignCombatDamage {
        assignments: vec![
            crate::CombatDamageChoice {
                source: attacker,
                recipient: crate::CombatDamageTarget::Object(first_blocker),
                amount: 2,
            },
            crate::CombatDamageChoice {
                source: attacker,
                recipient: crate::CombatDamageTarget::Object(second_blocker),
                amount: 3,
            },
        ],
    };

    assert_eq!(
        decode_stored_command(encode_stored_command(&expected)),
        Ok(expected)
    );
}

#[test]
fn stored_attack_band_command_round_trips() {
    super::super::validation::cast_trigger::tests::cast_receipt_requires_trigger_targets();
    super::super::validation::land_trigger::tests::land_receipt_only_admits_triggered_target_continuations();
    super::super::validation::attack_trigger::tests::attack_receipt_only_admits_a_triggered_target_continuation();
    crate::wire::attack_defenders::tests::planeswalker_commands_and_views_round_trip_per_attacker_defenders();
    crate::wire::attack_defenders::tests::attack_defender_decoding_refuses_unknown_or_unissued_targets();

    let bander = ObjectId::from_parts(13, 1);
    let companion = ObjectId::from_parts(14, 1);
    let expected = MagicCommand::DeclareAttackers {
        attacker_defenders: Vec::new(),
        attackers: vec![bander, companion],
        defender: PlayerId(2),
        bands: vec![crate::AttackBand {
            attackers: vec![bander, companion],
        }],
    };

    assert_eq!(
        decode_stored_command(encode_stored_command(&expected)),
        Ok(expected)
    );
}
