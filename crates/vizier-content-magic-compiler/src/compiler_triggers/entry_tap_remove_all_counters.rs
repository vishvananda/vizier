//! Aura entry trigger that taps its enchanted creature and removes every counter.
use crate::{AbilityKind, AbilitySpec, EffectRecipient, EffectSpec};
use vizier_rules::Program;

#[cfg(test)]
pub(crate) fn tap_and_remove_counters() -> (crate::AbilityAst, &'static str, &'static str) {
    (
        super::source_entry_trigger_ast(
            None,
            None,
            vec![
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: EffectRecipient::AttachedObject,
                },
                EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: None,
                    amount: crate::CounterChangeAmount::RemoveAll,
                    recipient: EffectRecipient::AttachedObject,
                }),
            ],
        ),
        "trigger.source_enters_tap_remove_all_counters",
        "trigger.source_zone_change_attached_tap_remove_all_counters",
    )
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let trigger = spec.trigger.as_ref()?;
    let [
        EffectSpec::SetTapped {
            tapped: true,
            recipient: EffectRecipient::AttachedObject,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: None,
            amount: crate::CounterChangeAmount::RemoveAll,
            recipient: EffectRecipient::AttachedObject,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Triggered
        || !spec.targets.is_empty()
        || spec.duration.is_some()
        || trigger.event != crate::TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.subject != crate::TriggerSubject::Source
    {
        return None;
    }
    Some(vizier_content_magic::remove_all_counters_program())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_entry_strips_all_counters_after_tapping() {
        let (ast, syntax, mechanic) = tap_and_remove_counters();
        assert_eq!(syntax, "trigger.source_enters_tap_remove_all_counters");
        assert_eq!(
            mechanic,
            "trigger.source_zone_change_attached_tap_remove_all_counters"
        );
        let spec = AbilitySpec::from_ast(&ast);
        assert!(lower(&spec).is_some());
        for (selection, quantity, may) in [
            (
                Some(crate::CounterKind::Charge),
                crate::CounterChangeAmount::RemoveAll,
                false,
            ),
            (None, crate::CounterChangeAmount::Fixed(1), false),
            (None, crate::CounterChangeAmount::RemoveAll, true),
        ] {
            let mut invalid = spec.clone();
            let EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
                counter,
                amount,
                optional,
                ..
            }) = &mut invalid.effects[1]
            else {
                unreachable!()
            };
            *counter = selection;
            *amount = quantity;
            *optional = may;
            assert!(
                lower(&invalid).is_none(),
                "refuse a changed counter contract"
            );
        }
    }
}
