use super::{AbilityAst, AbilitySpec, EffectSpec};

impl AbilitySpec {
    #[must_use]
    pub fn from_ast(ast: &AbilityAst) -> Self {
        let vizier_content_text::AbilitySpec {
            kind,
            active_zones,
            activation,
            additional_costs,
            targets,
            mode_choice,
            trigger,
            effects,
            duration,
        } = vizier_content_text::AbilitySpec::from_ast(ast);
        let target_count_cost_increase = match ast {
            AbilityAst::SpellEffects(spell) => spell.target_count_cost_increase.clone(),
            _ => None,
        };
        let variable_mana_requirement = match ast {
            AbilityAst::SpellEffects(spell) => spell.variable_mana_requirement,
            _ => None,
        };
        let variable_maximum = match ast {
            AbilityAst::SpellEffects(spell) => spell.variable_maximum,
            _ => None,
        };
        let variable_definition = match ast {
            AbilityAst::SpellEffects(spell) => spell.variable_definition,
            _ => None,
        };
        let trigger_resolution_payment = trigger
            .as_ref()
            .and_then(|trigger| trigger.resolution_payment.clone());
        let resolution_sacrifice = trigger
            .as_ref()
            .and_then(|trigger| trigger.resolution_sacrifice.clone());
        let library_choice = || {
            mode_choice
                .is_none()
                .then(|| crate::compiler_selected_library::choice(&effects))
                .flatten()
        };
        let resolution_object_choice = match ast {
            AbilityAst::TriggeredEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::Champion(_)]) =>
            {
                let [EffectSpec::Champion(predicate)] = effects.as_slice() else {
                    unreachable!()
                };
                Some(crate::compiler_champion::resolution_choice(
                    predicate.clone(),
                ))
            }
            AbilityAst::TriggeredEffects { effects, .. } if effects == &[EffectSpec::Soulbond] => {
                Some(crate::compiler_soulbond::resolution_choice())
            }
            _ if effects
                .iter()
                .any(|effect| matches!(effect, EffectSpec::Bolster { .. })) =>
            {
                Some(crate::compiler_bolster::resolution_choice())
            }
            _ if effects
                .iter()
                .any(|effect| matches!(effect, EffectSpec::Meld(_))) =>
            {
                Some(crate::compiler_meld_abilities::choice())
            }
            _ if effects
                .iter()
                .any(|effect| matches!(effect, EffectSpec::Amass { .. })) =>
            {
                Some(crate::compiler_amass::resolution_choice())
            }
            _ if crate::compiler_put_attacking::choice(&effects).is_some() => {
                crate::compiler_put_attacking::choice(&effects)
            }
            AbilityAst::ActivatedEffects { activation, .. } => activation
                .resolution_object_choice
                .as_deref()
                .cloned()
                .or_else(library_choice),
            AbilityAst::SpellEffects(spell) => spell
                .resolution_object_choice
                .as_deref()
                .cloned()
                .or_else(library_choice),
            ast if crate::compiler_land_counter_choice::requires_resolution_object_choice(ast) => {
                Some(crate::compiler_land_counter_choice::resolution_object_choice())
            }
            _ if crate::compiler_land_entry_return::choice(&effects).is_some() => {
                crate::compiler_land_entry_return::choice(&effects)
            }
            AbilityAst::TriggeredEffects { effects, .. } => library_choice()
                .or_else(|| crate::compiler_library_search::selected_choice(effects)),
            _ => None,
        };
        let resolution_object_choice = resolution_object_choice
            .or_else(|| crate::compiler_ordered_zones::inspected_hand_choice(&effects).cloned());
        let resolution_payment = match ast {
            AbilityAst::SpellEffects(spell) => spell
                .resolution_payment
                .as_deref()
                .cloned()
                .or(trigger_resolution_payment),
            AbilityAst::ActivatedEffects { activation, .. } => {
                activation.resolution_payment.as_deref().cloned()
            }
            _ => trigger_resolution_payment,
        };
        let resolution_objects = match ast {
            AbilityAst::ActivatedEffects { activation, .. } => {
                activation.resolution_objects.clone()
            }
            _ => Vec::new(),
        };
        let resolution_sacrifice = match ast {
            AbilityAst::SpellEffects(spell) => spell
                .resolution_sacrifice
                .as_deref()
                .cloned()
                .or(resolution_sacrifice),
            _ => resolution_sacrifice,
        };
        let mut resolution_mana_spend_restrictions = effects
            .iter()
            .flat_map(|effect| match effect {
                EffectSpec::TriggerPlayerChange {
                    effect: crate::TriggerEffect::MayAddManaForSnowLand { .. },
                } => vec![crate::ManaSpendRestrictionSpec::cumulative_upkeep()],
                EffectSpec::AddControllerManaFromObjectManaValue {
                    spend_restrictions, ..
                } => spend_restrictions.clone(),
                _ => Vec::new(),
            })
            .collect::<Vec<_>>();
        if let Some(activation) = &activation
            && !activation.mana_ability
        {
            resolution_mana_spend_restrictions
                .extend(activation.mana_spend_restrictions.iter().copied());
        }
        resolution_mana_spend_restrictions.sort_unstable();
        resolution_mana_spend_restrictions.dedup();
        Self {
            kind,
            active_zones,
            activation,
            additional_costs,
            target_count_cost_increase,
            variable_mana_requirement,
            variable_mana_life_gain_bound: None,
            variable_maximum,
            variable_definition,
            targets,
            mode_choice,
            trigger,
            resolution_payment,
            resolution_sacrifice,
            resolution_object_choice,
            resolution_objects,
            resolution_mana_spend_restrictions,
            effects,
            duration,
        }
    }
}
