pub(super) fn append_next_upkeep_draw(
    (mut ast, syntax, mechanic): (AbilityAst, &'static str, &'static str),
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(spell) = &mut ast else {
        return None;
    };
    if spell.targets.is_empty()
        && matches!(
            spell.effects.as_slice(),
            [EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount: crate::NumberExpr::Constant(1),
                recipient: EffectRecipient::AbilityController,
            })]
        )
    {
        spell.effects.push(delayed_draw_effect());
        return Some((
            ast,
            "spell.life_gain_and_delayed_draw",
            "life.gain_and_schedule_draw",
        ));
    }
    // Keep this composition owner limited to effects whose ordinary lowering
    // already has a capture-free primary program. The schedule analyzer then
    // appends the typed draw companion without card-specific dispatch.
    if !supports_capture_free_delayed_draw(&spell.effects) {
        return None;
    }
    spell.effects.push(delayed_draw_effect());
    Some((ast, syntax, mechanic))
}

fn supports_capture_free_delayed_draw(effects: &[EffectSpec]) -> bool {
    if let [
        EffectSpec::Conditional {
            condition: crate::EffectCondition::TargetHasColor(_),
            effect,
            otherwise: None,
        },
    ] = effects
    {
        return matches!(effect.as_ref(), EffectSpec::CounterTarget(crate::EffectRecipient::Target));
    }
    matches!(
        effects,
        [EffectSpec::Inspect(
            crate::InspectionSubject::TargetHand { random_card: false }
                | crate::InspectionSubject::LibraryTop { .. },
        ) | EffectSpec::Primitive(
            crate::EffectPrimitive::DealDamage { .. }
                | crate::EffectPrimitive::PreventDamage { .. }
                | crate::EffectPrimitive::Mill { .. }
                | crate::EffectPrimitive::ChosenDiscard { .. }
                | crate::EffectPrimitive::SearchRegion { .. }
        ) | EffectSpec::GrantKeyword { .. }
            | EffectSpec::Pump { .. }
            | EffectSpec::CounterTargetUnlessControllerPays(_)
            | EffectSpec::SetTapped { .. }]
            | [
                EffectSpec::SetTapped { .. },
                EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage { .. })
            ]
            | [
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { .. }),
                EffectSpec::Primitive(crate::EffectPrimitive::LifeGain { .. })
            ]
            | [
                EffectSpec::ReorderRegionTop {
                    destination: None,
                    ..
                },
                EffectSpec::MayShuffleTargetLibrary,
            ]
    )
}

pub(super) fn delayed_draw_effect() -> EffectSpec {
    EffectSpec::ScheduleEffect {
        unless_paid: None,
        boundary: ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::Upkeep),
        effect: crate::ScheduledPayload::Resolve(Box::new(EffectSpec::Primitive(
            crate::EffectPrimitive::Draw {
                recipient: EffectRecipient::AbilityController,
                count: crate::NumberExpr::Constant(1),
            },
        ))),
    }
}
