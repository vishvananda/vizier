//! Magic's active-source and controller qualification for larger life gains.
use super::{EngineFault, query::RulesQuery};
use crate::state::{ObjectRole, ZoneKind};
use vizier_content_magic::{AbilityDefinition, StaticRestriction};
use vizier_core::PlayerId;

/// Whether the ability changes how much life a player gains. Only then is its
/// condition a static guard: a triggered ability keeps its own condition in
/// the same place, and that program needs the event.
fn states_a_larger_gain(query: RulesQuery<'_>, ability: &AbilityDefinition) -> bool {
    query
        .pack
        .ability_static_restrictions(ability)
        .any(|(_, restriction)| {
            matches!(
                restriction,
                StaticRestriction::IncreaseLifeGain { .. }
                    | StaticRestriction::MultiplyLifeGain { .. }
            )
        })
}

pub(super) fn amount(
    query: RulesQuery<'_>,
    player: PlayerId,
    amount: i64,
) -> Result<i64, EngineFault> {
    if amount <= 0 {
        return Ok(amount);
    }
    let mut increases = Vec::new();
    let mut factors = Vec::new();
    for source in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
        let Some(object) = query.object(*source) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let characteristics = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        if characteristics.controller != Some(player) {
            continue;
        }
        for ability in characteristics
            .abilities
            .iter()
            .filter_map(|id| query.pack.catalog().ability(*id))
        {
            if !states_a_larger_gain(query, ability)
                || !query.static_guard_holds(*source, ability.programs.condition)?
            {
                continue;
            }
            for (_, restriction) in query.pack.ability_static_restrictions(ability) {
                if let StaticRestriction::IncreaseLifeGain { amount } = restriction {
                    increases.push(*amount);
                }
                if let StaticRestriction::MultiplyLifeGain { factor } = restriction {
                    factors.push(*factor);
                }
            }
        }
    }
    let raised = vizier_engine::life_gain::increase_life_gain(amount, increases)
        .map_err(|_| EngineFault::LifeOverflow)?;
    // The affected player orders the replacements (rule 616.1). The order that
    // gives the most is taken, as for counters and tokens: additions first.
    factors
        .into_iter()
        .try_fold(raised, i64::checked_mul)
        .ok_or(EngineFault::LifeOverflow)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::game::test_support::{CARDS, setup_battlefield};
    use crate::state::MagicEventKind;
    use vizier_core::MatchId;

    pub(in crate::game) fn current_controller_and_separate_events_qualify_increases() {
        const RULE: &str = "00000000-0000-4000-8000-000000008721";
        let cards = format!(
            "{CARDS}\n{}",
            r#"{"oracle_id":"00000000-0000-4000-8000-000000008721","name":"Generic Gain Modifier","layout":"normal","mana_cost":"","type_line":"Enchantment","oracle_text":"If you would gain life, you gain that much life plus 1 instead."}"#
        );
        let (engine, _, _, _, _) = setup_battlefield(
            MatchId(*b"gain-increase001"),
            &cards,
            &[RULE, RULE],
            &[RULE],
        );
        let query = engine.rules_query();
        assert_eq!(amount(query, PlayerId(1), 4), Ok(6));
        assert_eq!(amount(query, PlayerId(2), 4), Ok(5));
        assert_eq!(amount(query, PlayerId(1), 0), Ok(0));
        assert_eq!(amount(query, PlayerId(1), -4), Ok(-4));
        let first = super::super::trigger_life::change(query, PlayerId(1), 2)
            .unwrap()
            .unwrap();
        let second =
            super::super::trigger_life::change_after(query, [&first].into_iter(), PlayerId(1), 2)
                .unwrap()
                .unwrap();
        assert!(
            matches!(first, MagicEventKind::LifeChanged { before, after, .. } if before.get() == 20 && after.get() == 24)
        );
        assert!(
            matches!(second, MagicEventKind::LifeChanged { before, after, .. } if before.get() == 24 && after.get() == 28)
        );
    }
}
