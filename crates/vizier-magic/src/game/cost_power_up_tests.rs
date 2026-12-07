use super::*;
use crate::state::Color;

pub(in crate::game) fn assert_power_up_lifetime_survives_turn_change_and_checkpoint() {
    use crate::game::test_support::{BEARS, CARDS, object_in, setup_two_creatures};
    use crate::game::{AbilityActivation, CommandRejection, MagicCommand};
    use vizier_core::{MatchId, PlayerId};

    const SUBJECT: &str = "00000000-0000-4000-8000-000000000193";
    let source = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000193","name":"Generic Persistent Upgrade","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"1","toughness":"1","oracle_text":"Power-up — {0}: Put two +1/+1 counters on this creature.\nPower-up — {0}: Put three +1/+1 counters on this creature.\n{0}: Return this creature to its owner's hand."}"#
    );
    let (mut engine, initial, mut driver, object, _) =
        setup_two_creatures(MatchId(*b"power-up-limits1"), &source, SUBJECT, BEARS);
    driver.enter_main(&mut engine);
    let first = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: object,
            ability_ordinal: 0,
        },
    };
    driver.commit(&mut engine, PlayerId(1), first.clone());
    driver.resolve(&mut engine);
    driver.rejected(
        &mut engine,
        PlayerId(1),
        first.clone(),
        CommandRejection::CannotPay,
    );
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    driver.pass_holder(&mut engine);
    driver.rejected(&mut engine, PlayerId(1), first, CommandRejection::CannotPay);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: 1,
            },
        },
    );
    driver.resolve(&mut engine);
    let ability = engine
        .effective_activated_ability_definition(object, 0)
        .expect("first ability");
    assert_eq!(
        engine
            .rules_query()
            .activation_count(&ObjectReference::Live(object), ability.id),
        0
    );
    if engine.priority_holder() != Some(PlayerId(1)) {
        driver.pass_holder(&mut engine);
    }
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: 2,
            },
        },
    );
    driver.resolve(&mut engine);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    let returned = object_in(
        &engine,
        Some(PlayerId(1)),
        crate::state::ZoneKind::Hand,
        SUBJECT,
    );
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: returned },
    );
    driver.resolve(&mut engine);
    let recast = object_in(&engine, None, crate::state::ZoneKind::Battlefield, SUBJECT);
    assert_ne!(recast, object);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: recast,
                ability_ordinal: 0,
            },
        },
    );
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(recast)
            .expect("recast characteristics")
            .power
            .expect("power")
            .get(),
        3
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

pub(in crate::game) fn assert_mana_cost_reduction_matches_types_and_overflows_only_into_generic() {
    let mut cost = vec![
        ManaRequirement::Generic(GameInt::new(5)),
        ManaRequirement::Colored(Color::Red, GameInt::new(1)),
        ManaRequirement::Colored(Color::Blue, GameInt::new(1)),
        ManaRequirement::Colorless(GameInt::new(1)),
    ];
    let discount = [
        ManaRequirement::Generic(GameInt::new(2)),
        ManaRequirement::Colored(Color::Red, GameInt::new(2)),
        ManaRequirement::Colorless(GameInt::new(2)),
    ];
    assert_eq!(
        reduce_by_mana_cost(&mut cost, &discount),
        Some(GameInt::new(6))
    );
    assert_eq!(
        cost,
        vec![
            ManaRequirement::Generic(GameInt::new(1)),
            ManaRequirement::Colored(Color::Blue, GameInt::new(1)),
        ]
    );
    let discount = [ManaRequirement::Generic(GameInt::new(99))];
    assert_eq!(
        reduce_by_mana_cost(&mut cost, &discount),
        Some(GameInt::new(1))
    );
    assert_eq!(
        cost,
        vec![ManaRequirement::Colored(Color::Blue, GameInt::new(1))]
    );
}
