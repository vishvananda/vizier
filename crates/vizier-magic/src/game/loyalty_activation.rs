//! Loyalty costs and the shared per-permanent activation allowance (CR 606).

use super::in_flight::InFlightSubject;
use super::{AbilityActivation, EngineFault, MagicEngine};
use crate::state::{
    GameInt, MagicEventKind, ObjectReference, RulesSource, StackChoices, TypedValue, VariableId,
};
use vizier_content_magic::{AbilityDefinition, AbilityTrait, LoyaltyCost};
use vizier_core::PlayerId;
use vizier_rules::ActivationAllowance;

/// The loyalty counters that cost changes add to this activation (rules
/// 601.2f and 606.4). `None` is a change that faults.
pub(super) fn counters_added(engine: &MagicEngine, activation: AbilityActivation) -> Option<i64> {
    let applied = engine.apply_static_cost_modifiers(
        InFlightSubject::ActivatedAbility(activation),
        &StackChoices::default(),
        &mut Vec::new(),
    )?;
    Some(i64::from(applied.loyalty_counters))
}

/// Whether `player` can activate this loyalty ability now: the loyalty pays
/// it, and the permanent has not used its activations of the turn (rule
/// 606.3).
pub(super) fn allowed(
    engine: &MagicEngine,
    player: PlayerId,
    activation: AbilityActivation,
    ability: &AbilityDefinition,
) -> bool {
    let source = activation.source;
    let Some(cost) = ability
        .activation
        .as_ref()
        .and_then(|activation| activation.loyalty_cost)
    else {
        return true;
    };
    let query = engine.rules_query();
    let before = engine
        .state
        .active_object(source)
        .and_then(|object| object.counters.get(&crate::state::LOYALTY_COUNTER))
        .copied()
        .unwrap_or(GameInt::ZERO);
    if let LoyaltyCost::Fixed(delta) = cost {
        let Some(delta) =
            counters_added(engine, activation).and_then(|added| delta.checked_add(added))
        else {
            return false;
        };
        if before
            .get()
            .checked_add(delta)
            .is_none_or(|after| after < 0)
            || delta > 0
                && !super::forbidden_change::can_receive(
                    query,
                    source,
                    crate::state::LOYALTY_COUNTER,
                )
        {
            return false;
        }
    }
    let used =
        query
            .active_game()
            .players
            .values()
            .flat_map(|player| &player.designations)
            .filter(|designation| {
                if designation.kind != super::activation::ACTIVATION_MARKER
                    || designation.source != RulesSource::Object(ObjectReference::Live(source))
                    || designation.created_at < engine.active_flow().turn.started_at
                    || !query.duration_active(&designation.duration)
                {
                    return false;
                }
                let TypedValue::AbilityDefinition(id) = designation.value else {
                    return false;
                };
                engine.pack.catalog().ability(id).is_some_and(|definition| {
                    definition.traits.contains(&AbilityTrait::LoyaltyAbility)
                })
            })
            .take(2)
            .count();
    // The rules are read only for a permanent that used its one activation.
    used == 0
        || (used == 1
            && engine.activation_limit_lifted(player, source, ActivationAllowance::TwiceLoyalty))
}

pub(super) fn pay(
    engine: &MagicEngine,
    activation: AbilityActivation,
    ability: &AbilityDefinition,
    choices: &StackChoices,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(cost) = ability
        .activation
        .as_ref()
        .and_then(|activation| activation.loyalty_cost)
    else {
        return Ok(());
    };
    let delta = cost
        .delta(
            choices
                .variables
                .get(&VariableId(0))
                .map(|value| value.get()),
        )
        .ok_or(EngineFault::AbilityDefinition)?;
    let delta = counters_added(engine, activation)
        .and_then(|added| delta.checked_add(added))
        .ok_or(EngineFault::AbilityDefinition)?;
    let source = activation.source;
    let before = engine
        .state
        .active_object(source)
        .ok_or(EngineFault::AbilityDefinition)?
        .counters
        .get(&crate::state::LOYALTY_COUNTER)
        .copied()
        .unwrap_or(GameInt::ZERO);
    let after = before
        .checked_add(GameInt::new(delta))
        .map_err(|_| EngineFault::AbilityDefinition)?;
    if after < GameInt::ZERO {
        return Err(EngineFault::AbilityDefinition);
    }
    if delta != 0 {
        mutations.push(MagicEventKind::ObjectCounterChanged {
            object: source,
            kind: crate::state::LOYALTY_COUNTER,
            before,
            after,
            by: None,
        });
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
    use crate::game::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome};
    use crate::state::{GameInt, VariableId, ZoneKind};
    use vizier_core::{MatchId, ObjectId, PlayerId};

    const WALKER: &str = "00000000-0000-4000-8000-00000000f606";
    const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f606","name":"Generic Loyalty Subject","layout":"normal","mana_cost":"{0}","type_line":"Planeswalker","loyalty":"5","oracle_text":"+2: You gain 1 life.\n−2: You gain 1 life.\n−8: You gain 1 life.\n0: You gain 1 life.\n−X: You gain 1 life.\n{0}: You gain 1 life."}"#;

    fn setup() -> (MagicEngine, Driver, Vec<ObjectId>) {
        let mut engine = engine_with_card_source_and_opening(
            MatchId(*b"loyalty-rule606!"),
            SOURCE,
            &[WALKER; 10],
            &[WALKER; 10],
            3,
        );
        let mut driver = Driver::new();
        let mut sources = Vec::new();
        for _ in 0..3 {
            let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, WALKER);
            driver.commit(&mut engine, PlayerId(1), MagicCommand::CastSpell { object });
            driver.pass_window(&mut engine);
        }
        sources.extend(engine.objects_in(engine.location(ZoneKind::Battlefield, None)));
        assert_eq!(sources.len(), 3);
        (engine, driver, sources)
    }

    fn activate(source: ObjectId, ordinal: u32) -> MagicCommand {
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: ordinal,
            },
        }
    }

    fn loyalty(engine: &MagicEngine, source: ObjectId) -> i64 {
        engine
            .state
            .active_object(source)
            .unwrap()
            .counters
            .get(&crate::state::LOYALTY_COUNTER)
            .copied()
            .unwrap_or(GameInt::ZERO)
            .get()
    }

    fn reject(
        engine: &mut MagicEngine,
        driver: &mut Driver,
        player: PlayerId,
        command: MagicCommand,
    ) {
        let outcome = driver.submit(engine, player, command, "loyalty refusal".to_owned());
        assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
        driver.next_command += 1;
    }

    pub(crate) fn loyalty_costs_pay_on_announcement_and_share_a_permanent_turn_limit() {
        let (mut engine, mut driver, sources) = setup();
        assert!(sources.iter().all(|source| loyalty(&engine, *source) == 5));
        reject(
            &mut engine,
            &mut driver,
            PlayerId(1),
            activate(sources[0], 2),
        );
        reject(
            &mut engine,
            &mut driver,
            PlayerId(2),
            activate(sources[0], 0),
        );
        driver.commit(&mut engine, PlayerId(1), activate(sources[0], 0));
        assert_eq!(loyalty(&engine, sources[0]), 7);
        // A different permanent still cannot activate at instant timing.
        reject(
            &mut engine,
            &mut driver,
            PlayerId(1),
            activate(sources[1], 1),
        );
        driver.pass_window(&mut engine);
        driver.checkpoint(&engine);
        reject(
            &mut engine,
            &mut driver,
            PlayerId(1),
            activate(sources[0], 1),
        );
        // The nearby ordinary activation pays no loyalty and has no loyalty limit.
        driver.commit(&mut engine, PlayerId(1), activate(sources[0], 5));
        driver.pass_window(&mut engine);
        driver.commit(&mut engine, PlayerId(1), activate(sources[1], 1));
        assert_eq!(loyalty(&engine, sources[1]), 3);
        driver.pass_window(&mut engine);
        driver.commit(&mut engine, PlayerId(1), activate(sources[2], 3));
        assert_eq!(loyalty(&engine, sources[2]), 5);
        driver.pass_window(&mut engine);
        reject(
            &mut engine,
            &mut driver,
            PlayerId(1),
            activate(sources[2], 0),
        );
        driver.finish_turn(&mut engine);
        driver.enter_main(&mut engine);
        reject(
            &mut engine,
            &mut driver,
            PlayerId(1),
            activate(sources[0], 0),
        );
        driver.finish_turn(&mut engine);
        driver.enter_main(&mut engine);
        driver.commit(&mut engine, PlayerId(1), activate(sources[0], 1));
        assert_eq!(loyalty(&engine, sources[0]), 5);
    }

    pub(crate) fn variable_loyalty_is_bounded_and_spending_the_last_counter_keeps_the_ability() {
        let (mut engine, mut driver, sources) = setup();
        let outcome = engine.submit(driver.meta(&engine, PlayerId(1)), activate(sources[0], 4));
        let MagicOutcome::SuspendedVariables(choice) = outcome else {
            panic!("{outcome:?}");
        };
        assert_eq!(choice.variables[0].minimum, 0_i64.into());
        assert_eq!(choice.variables[0].maximum, 5_i64.into());
        assert!(choice.choose(VariableId(0), 6_i64.into()).is_none());
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            choice
                .choose(VariableId(0), 5_i64.into())
                .expect("pay five"),
        );
        assert!(engine.state.active_object(sources[0]).is_none());
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
                .len(),
            1
        );
        driver.pass_window(&mut engine);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 21);
    }
}
