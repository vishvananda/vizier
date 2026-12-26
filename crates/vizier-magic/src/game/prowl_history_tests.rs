use super::*;
use crate::game::test_support::{BEARS, CARDS, setup_battlefield};
use crate::state::{DamageEvent, DamageSourceAssignment, ObjectRole, ZoneKind};
use vizier_core::MatchId;

const ENABLER: &str = "00000000-0000-4000-8000-000000007077";
const SUBJECT: &str = "00000000-0000-4000-8000-000000007076";

pub(crate) fn damage_time_types_and_controller_survive_departure_but_expire() {
    let source = format!(
        "{CARDS}\n{}\n{}",
        include_str!("../../../../fixtures/cards/registered-prowl.jsonl"),
        r#"{"oracle_id":"00000000-0000-4000-8000-000000007077","name":"Generic Combat Enabler","layout":"normal","type_line":"Creature — Assassin Goblin Rogue","power":"1","toughness":"4","oracle_text":""}"#
    );
    let (mut engine, _, mut driver, objects, _) =
        setup_battlefield(MatchId([76; 16]), &source, &[ENABLER, SUBJECT, BEARS], &[]);
    let (enabler, subject, wrong_type) = (objects[0], objects[1], objects[2]);
    let a = PlayerId(1);
    let b = PlayerId(2);
    for (combat, amount, expected) in [(false, 2, 0), (true, 0, 0), (true, 2, 1)] {
        let damage = DamageEvent {
            results: Vec::new(),
            assignments: vec![DamageSourceAssignment {
                source: ObjectReference::Live(enabler),
                combat,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Player {
                    game: engine.state.root_game,
                    player: b,
                    amount: amount.into(),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: vec![],
        };
        let captured = snapshot(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            &damage,
            true,
        )
        .unwrap();
        let events = captured.map_or_else(Vec::new, |types| record(&engine.state, types).unwrap());
        assert_eq!(events.len(), expected);
        if !events.is_empty() {
            let outcome = engine.commit(
                driver.meta(&engine, a),
                RulesSource::Rule(super::super::prowl::RULE),
                vec![MagicEventKind::DamageDealt(damage)],
            );
            assert!(
                matches!(outcome, super::super::MagicOutcome::Committed(_)),
                "{outcome:?}"
            );
            driver.next_command += 1;
        }
    }
    assert!(
        eligible(&engine, subject, a),
        "the shared Rogue type qualifies"
    );
    assert!(
        eligible(&engine, enabler, a),
        "both captured creature types qualify"
    );
    assert!(!eligible(&engine, wrong_type, a));
    assert!(
        !eligible(&engine, subject, b),
        "ownership does not replace damage-time control"
    );
    let records = &engine.state.active_instance().players[&a].designations;
    assert_eq!(
        records.iter().filter(|row| row.kind == ENTITLEMENT).count(),
        3
    );
    crate::game::test_support::move_to_zone(
        &mut engine,
        enabler,
        ZoneKind::Graveyard,
        Some(a),
        ObjectRole::ZoneCard,
        900,
    );
    driver.next_command = 901;
    assert!(eligible(&engine, subject, a));
    let restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    assert!(
        eligible(&restored, subject, a),
        "no event journal or live enabler is needed"
    );
    driver.finish_turn(&mut engine);
    assert!(!eligible(&engine, subject, a));
}

pub(crate) fn prowl_election_rejects_combined_alternative_costs() {
    use crate::state::{ProwlCost, StackChoices};
    let paid = StackChoices {
        prowl: ProwlCost::Paid,
        ..Default::default()
    };
    assert!(crate::state::validate_stack_choices(&paid).is_ok());
    for invalid in [
        StackChoices {
            evoked: true,
            ..paid.clone()
        },
        StackChoices {
            spectacle: crate::state::SpectacleCost::Paid,
            ..paid.clone()
        },
        StackChoices {
            freerunning: crate::state::FreerunningCost::Paid,
            ..paid.clone()
        },
        StackChoices {
            surged: crate::state::SurgeCost::Paid,
            ..paid.clone()
        },
        StackChoices {
            dashed: crate::state::DashCost::Paid,
            ..paid.clone()
        },
        StackChoices {
            blitzed: crate::state::BlitzCost::Paid,
            ..paid.clone()
        },
        StackChoices {
            warped: crate::state::WarpCost::Paid,
            ..paid.clone()
        },
        StackChoices {
            sneak: Some(crate::state::SneakCostElection),
            ..paid
        },
    ] {
        assert!(crate::state::validate_stack_choices(&invalid).is_err());
    }
}
