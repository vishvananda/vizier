//! Track original floating units while a selected plan converts and spends mana.
use super::super::in_flight::{InFlightAction, InFlightStage};
use super::super::mana::{ManaSpendKind, ManaSpendPermissions, UnlimitedMana};
use super::super::{MagicEngine, ManaAbilityActivation};
use crate::state::{ManaRequirement, ManaUnit};

#[derive(Clone)]
struct Pool {
    units: Vec<(ManaUnit, Option<u32>)>,
    spent: Vec<u32>,
}

impl Pool {
    fn pay(
        &mut self,
        cost: &[ManaRequirement],
        kind: &ManaSpendKind,
        permissions: &ManaSpendPermissions,
        unlimited: UnlimitedMana,
    ) -> Option<()> {
        let units = self
            .units
            .iter()
            .map(|(unit, _)| unit.clone())
            .collect::<Vec<_>>();
        let choice = super::super::mana_floating::auto_choice(
            &units,
            &[],
            cost,
            kind,
            permissions,
            unlimited,
        )?;
        let chosen = super::super::mana_floating::split(&units, &choice)?.chosen;
        super::super::mana::spend_mana(&chosen, cost, kind, permissions, unlimited)?;
        for index in choice {
            let (unit, origin) = self.units.get_mut(usize::try_from(index).ok()?)?;
            unit.amount = unit.amount.checked_sub(1.into()).ok()?;
            if let Some(origin) = origin {
                self.spent.push(*origin);
            }
        }
        self.units.retain(|(unit, _)| unit.amount.get() > 0);
        Some(())
    }
}

pub(super) fn for_plan(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
    sources: &[ManaAbilityActivation],
) -> Option<Vec<u32>> {
    let InFlightStage::Payment(choices) = &in_flight.stage else {
        return None;
    };
    let alternatives = super::super::payment_requirement::alternatives_for_subject(
        engine,
        in_flight.subject,
        choices,
    )?;
    for_alternatives(engine, in_flight, sources, &alternatives)
}

pub(super) fn for_cost(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
    sources: &[ManaAbilityActivation],
    requirements: &[ManaRequirement],
) -> Option<Vec<u32>> {
    for_alternatives(engine, in_flight, sources, &[requirements.to_vec()])
}

fn for_alternatives(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
    sources: &[ManaAbilityActivation],
    alternatives: &[Vec<ManaRequirement>],
) -> Option<Vec<u32>> {
    let player = in_flight.decision_player;
    let mut pool = Pool {
        units: engine
            .player(player)?
            .mana
            .iter()
            .enumerate()
            .map(|(index, unit)| Some((unit.clone(), Some(u32::try_from(index).ok()?))))
            .collect::<Option<Vec<_>>>()?,
        spent: Vec::new(),
    };
    let permissions = engine.mana_spend_permissions(player);
    let unlimited = engine.unlimited_mana_for(player);
    for source in sources {
        let requirements = engine.mana_activation_requirements(*source)?;
        if !requirements.is_empty() {
            pool.pay(
                &requirements,
                &engine.mana_spend_kind_for_activation_source(source.source),
                &permissions,
                unlimited,
            )?;
        }
        pool.units.extend(
            engine
                .mana_units_for(player, *source)?
                .into_iter()
                .map(|unit| (unit, None)),
        );
    }
    let mut special = Vec::new();
    super::super::life_paid_mana::extend_payment_sources(
        engine,
        player,
        &in_flight.activated_special_mana,
        &mut special,
        &mut Vec::new(),
    )
    .ok()?;
    pool.units
        .extend(special.into_iter().map(|unit| (unit, None)));
    let kind = engine.mana_spend_kind_for_subject(in_flight.subject);
    let permissions = engine.mana_spend_permissions_for_subject(player, in_flight.subject);
    alternatives.iter().find_map(|cost| {
        let mut candidate = pool.clone();
        candidate.pay(cost, &kind, &permissions, unlimited)?;
        // An earlier explicit floating choice remains binding.
        for unit in &in_flight.spent_floating {
            if candidate
                .spent
                .iter()
                .filter(|chosen| *chosen == unit)
                .count()
                < in_flight
                    .spent_floating
                    .iter()
                    .filter(|chosen| *chosen == unit)
                    .count()
            {
                return None;
            }
        }
        Some(candidate.spent)
    })
}
