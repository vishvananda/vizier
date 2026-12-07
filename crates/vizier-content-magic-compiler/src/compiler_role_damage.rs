//! Two independent target groups: damage, then an attached-token instruction.
use crate::{AbilityAst, AbilityKind, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec};
use vizier_rules::{Operation, Program};

pub(crate) fn damage_then_role(
    mut first: crate::SpellEffectSpec,
    target: crate::TargetSpec,
    effect: EffectSpec,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    if first.targets.len() != 1
        || first.duration.is_some()
        || first.mode_choice.is_some()
        || !matches!(
            effect,
            EffectSpec::Primitive(EffectPrimitive::TokenCreationAttached {
                recipient: EffectRecipient::Target,
                trigger: None,
                ..
            })
        )
        || !matches!(
            first.effects.as_slice(),
            [EffectSpec::Primitive(EffectPrimitive::DealDamage {
                recipient: EffectRecipient::Target,
                ..
            })]
        )
    {
        return None;
    }
    first.targets.push(target);
    first.effects.push(effect);
    Some((
        AbilityAst::SpellEffects(first),
        "spell.damage_then_create_attached_token",
        "object.damage_then_create_attached_token",
    ))
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        damage @ EffectSpec::Primitive(EffectPrimitive::DealDamage {
            recipient: EffectRecipient::Target,
            ..
        }),
        role @ EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached {
            recipient: EffectRecipient::Target,
            ..
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell || spec.targets.len() != 2 || spec.duration.is_some() {
        return None;
    }
    let mut one = spec.clone();
    one.effects = vec![damage.clone()];
    one.targets = vec![spec.targets[0].clone()];
    let mut primary = crate::compiler::lower_one_effect_spec(&one)?;
    one.effects = vec![role.clone()];
    one.targets = vec![spec.targets[1].clone()];
    one.targets[0].minimum = 1;
    let tail = crate::compiler_role_token::lower(&one)?;
    let tail = crate::compiler_target_group_effect::lift(tail, 2, spec.targets[1].maximum)?;
    let operations = crate::compiler_program_sequence::bind(&mut primary, tail)?;
    if primary.operations.pop()? != Operation::Return {
        return None;
    }
    primary.operations.extend(operations);
    Some(primary)
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn damage_then_optional_role_preserves_distinct_target_groups_and_round_trips() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000009903",
            "name": "Generic Hero Intervention", "layout": "normal", "type_line": "Sorcery",
            "oracle_text": "Generic Hero Intervention deals 4 damage to target creature.\nCreate a Young Hero Role token attached to up to one target creature you control.",
        }).to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let compiled =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        assert_eq!(compiled.abilities.len(), 1);
        let targets = &compiled.abilities[0].spec.targets;
        assert_eq!(targets.len(), 2);
        assert_eq!((targets[0].minimum, targets[1].minimum), (1, 0));
    }
}
