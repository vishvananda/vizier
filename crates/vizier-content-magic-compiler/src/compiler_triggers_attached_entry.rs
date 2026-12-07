pub(crate) fn source_entry_attached_keyword_damage(
    keyword: crate::GrantedKeyword,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        source_entry_trigger_ast(
            Some(TriggerConditionSpec::AttachedObjectHasKeyword { keyword }),
            None,
            vec![
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: crate::NumberExpr::Constant(amount),
                    recipient: crate::EffectRecipient::AttachedObject,
                }),
                EffectSpec::RemoveKeywordFromAttachedWhileSource { keyword },
            ],
        ),
        "trigger.source_enters_attached_keyword_damage_and_removal",
        "trigger.attached_intervening_keyword_damage_removal",
    )
}

pub(crate) fn source_entry_tap_attached(
    permanent: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let (syntax, mechanic) = if permanent {
        (
            "trigger.source_enters_set_attached_permanent_tapped",
            "trigger.source_zone_change_attached_permanent_tap",
        )
    } else {
        (
            "trigger.source_enters_set_attached_tapped",
            "trigger.source_zone_change_attached_tap",
        )
    };
    (
        source_entry_trigger_ast(
            None,
            None,
            vec![EffectSpec::SetTapped {
                tapped: true,
                recipient: crate::EffectRecipient::AttachedObject,
            }],
        ),
        syntax,
        mechanic,
    )
}

pub(crate) fn source_entry_tap_object_set(
    selector: crate::ObjectSetSelector,
) -> (AbilityAst, &'static str, &'static str) {
    (
        source_entry_trigger_ast(
            None,
            None,
            vec![EffectSpec::SetChosenObjectsTapped {
                selector: Some(selector),
                tapped: Some(true),
                combat_roles: Vec::new(),
                restrict_next_untap: false,
            }],
        ),
        "trigger.source_enters_tap_object_set",
        "trigger.source_zone_change_object_set_tap",
    )
}
