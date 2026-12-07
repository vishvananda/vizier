use super::{decode_player, encode_player, required, wire};
use crate::state::{CardComponentId, GameInt, commander::CommanderHistory};
use crate::wire::{WireError, WireErrorKind};

pub(super) fn encode_casts(history: &CommanderHistory) -> Vec<wire::CommanderCastCount> {
    history
        .command_casts
        .iter()
        .map(|(&(component, caster), &count)| wire::CommanderCastCount {
            component: component.index(),
            caster: Some(encode_player(caster)),
            count,
        })
        .collect()
}

pub(super) fn encode_damage(history: &CommanderHistory) -> Vec<wire::CommanderCombatDamage> {
    history
        .combat_damage
        .iter()
        .map(
            |(&(component, damaged), &amount)| wire::CommanderCombatDamage {
                component: component.index(),
                damaged: Some(encode_player(damaged)),
                amount: amount.get(),
            },
        )
        .collect()
}

pub(super) fn decode(
    casts: Vec<wire::CommanderCastCount>,
    damage: Vec<wire::CommanderCombatDamage>,
) -> Result<CommanderHistory, WireError> {
    let mut history = CommanderHistory::default();
    for row in casts {
        let key = (
            CardComponentId::from_index(row.component),
            decode_player(required(row.caster, "commander.caster")?),
        );
        if row.count == 0
            || history
                .command_casts
                .last_key_value()
                .is_some_and(|(&last, _)| last >= key)
        {
            return Err(WireError::new(
                WireErrorKind::InvalidDomain,
                "instance.commander_casts",
            ));
        }
        history.command_casts.insert(key, row.count);
    }
    for row in damage {
        let key = (
            CardComponentId::from_index(row.component),
            decode_player(required(row.damaged, "commander.damaged")?),
        );
        if row.amount <= 0
            || history
                .combat_damage
                .last_key_value()
                .is_some_and(|(&last, _)| last >= key)
        {
            return Err(WireError::new(
                WireErrorKind::InvalidDomain,
                "instance.commander_damage",
            ));
        }
        history.combat_damage.insert(key, GameInt::new(row.amount));
    }
    Ok(history)
}
