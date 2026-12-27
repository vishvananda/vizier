//! Codec for applied damage replacements; it never admits arbitrary mutations.

use vizier_protocol::vizier::mtg::private::v2 as private;

use crate::state::{CounterKindId, DamageEffectRemainder, DamagePreventionProgress};
use crate::wire::checkpoint::{decode_damage_interception, encode_damage_interception};
use crate::wire::evaluation::invalid;
use crate::wire::event::{decode_damage_event, encode_damage_event};

#[cfg(test)]
#[path = "infect_tests.rs"]
mod infect_tests;

#[cfg(test)]
#[path = "evaluation_damage_progress_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "wither_tests.rs"]
mod wither_tests;

use crate::wire::{
    WireError, decode_entity, decode_object_id, decode_player, encode_entity, encode_object_id,
    encode_player, required,
};

pub(super) fn encode(value: &DamagePreventionProgress) -> private::EvaluationDamageProgress {
    let DamagePreventionProgress {
        damage,
        consumed,
        effects,
        counter_changes,
        life_gains,
        choices_applied,
        replaced,
    } = value;
    private::EvaluationDamageProgress {
        damage: Some(encode_damage_event(damage)),
        consumed: consumed
            .iter()
            .copied()
            .map(encode_damage_interception)
            .collect(),
        effects: effects
            .iter()
            .map(|(effect, remainder)| {
                use private::evaluation_damage_effect::Remainder;
                private::EvaluationDamageEffect {
                    effect: Some(encode_entity(*effect)),
                    remainder: Some(match remainder {
                        DamageEffectRemainder::Removed => Remainder::Removed(true),
                        DamageEffectRemainder::PreventionShield(amount) => {
                            Remainder::PreventionShield(amount.get())
                        }
                        DamageEffectRemainder::ReplacementAmount(amount) => {
                            Remainder::ReplacementAmount(amount.get())
                        }
                    }),
                }
            })
            .collect(),
        counters: counter_changes
            .iter()
            .map(
                |((object, counter), (before, after))| private::EvaluationDamageCounter {
                    object: Some(encode_object_id(*object)),
                    counter: counter.0,
                    before: before.get(),
                    after: after.get(),
                },
            )
            .collect(),
        life_gains: life_gains
            .iter()
            .map(|(player, amount)| private::EvaluationDamageLifeGain {
                player: Some(encode_player(*player)),
                amount: amount.get(),
            })
            .collect(),
        choices_applied: *choices_applied,
        replaced: replaced
            .iter()
            .map(|(interception, amount)| private::EvaluationDamageReplaced {
                interception: Some(encode_damage_interception(*interception)),
                amount: amount.get(),
            })
            .collect(),
    }
}

pub(super) fn decode(
    value: private::EvaluationDamageProgress,
) -> Result<DamagePreventionProgress, WireError> {
    for length in [
        value.consumed.len(),
        value.effects.len(),
        value.counters.len(),
        value.life_gains.len(),
        value.replaced.len(),
    ] {
        if length > usize::from(u16::MAX) {
            return Err(invalid());
        }
    }
    let mut result = DamagePreventionProgress::new(decode_damage_event(required(
        value.damage,
        "evaluation.damage.progress",
    )?)?);
    for interception in value.consumed {
        if !result
            .consumed
            .insert(decode_damage_interception(interception)?)
        {
            return Err(invalid());
        }
    }
    let mut effects = std::collections::BTreeSet::new();
    for value in value.effects {
        use private::evaluation_damage_effect::Remainder;
        let effect = decode_entity(required(value.effect, "evaluation.damage.effect")?)?;
        if !effects.insert(effect)
            || !result
                .consumed
                .contains(&crate::DamageInterception::Effect(effect))
        {
            return Err(invalid());
        }
        let remainder = match required(value.remainder, "evaluation.damage.remainder")? {
            Remainder::Removed(true) => DamageEffectRemainder::Removed,
            Remainder::PreventionShield(amount) if amount > 0 => {
                DamageEffectRemainder::PreventionShield(amount.into())
            }
            Remainder::ReplacementAmount(amount) if amount > 0 => {
                DamageEffectRemainder::ReplacementAmount(amount.into())
            }
            Remainder::Removed(false)
            | Remainder::PreventionShield(_)
            | Remainder::ReplacementAmount(_) => return Err(invalid()),
        };
        result.effects.push((effect, remainder));
    }
    for value in value.counters {
        let object = decode_object_id(required(value.object, "evaluation.damage.counter.object")?)?;
        let counter = CounterKindId(value.counter);
        if value.before <= 0
            || value.after < 0
            || value.after >= value.before
            || result
                .counter_changes
                .insert((object, counter), (value.before.into(), value.after.into()))
                .is_some()
        {
            return Err(invalid());
        }
    }
    for value in value.life_gains {
        let player = decode_player(required(
            value.player,
            "evaluation.damage.life_gain.player",
        )?);
        if value.amount <= 0
            || result
                .life_gains
                .insert(player, value.amount.into())
                .is_some()
        {
            return Err(invalid());
        }
    }
    for value in value.replaced {
        let interception = decode_damage_interception(required(
            value.interception,
            "evaluation.damage.replaced.interception",
        )?)?;
        if value.amount <= 0
            || result
                .replaced
                .insert(interception, value.amount.into())
                .is_some()
        {
            return Err(invalid());
        }
    }
    result.choices_applied = value.choices_applied;
    if !result.is_valid() {
        return Err(invalid());
    }
    Ok(result)
}
