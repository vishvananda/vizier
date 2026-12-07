use crate::{AbilityAst, PermanentType};

pub(super) fn structured_metadata(ast: &AbilityAst) -> (&'static str, &'static str) {
    if is_static(ast) {
        return static_metadata(ast);
    }
    if is_trigger(ast) {
        return trigger_metadata(ast);
    }
    if let Some(metadata) = specialized_spell_metadata(ast) {
        return metadata;
    }
    match ast {
        AbilityAst::ActivatedEffects {
            activation,
            effects,
            ..
        } if activation.mana_ability => activated_mana_metadata(activation, effects),
        AbilityAst::ActivatedEffects { effects, .. }
            if matches!(effects.as_slice(), [crate::EffectSpec::ExertObject]) =>
        {
            ("activated.exert_source", "exert.object")
        }
        AbilityAst::ActivatedEffects { effects, .. }
            if matches!(
                effects.as_slice(),
                [crate::EffectSpec::PutCounterSetBasicLandType { .. }]
            ) =>
        {
            (
                "activated.effects",
                "continuous.basic_land_type_while_countered",
            )
        }
        AbilityAst::ActivatedEffects {
            additional_costs,
            targets,
            mode_choice: None,
            effects,
            duration: None,
            ..
        } if targets.is_empty()
            && additional_costs
                .iter()
                .all(|cost| matches!(cost, crate::AdditionalCostSpec::PayLife(_)))
            && matches!(
                effects.as_slice(),
                [crate::EffectSpec::ChangeSourceCounters {
                    amount: crate::ResolutionNumberExpression::Constant(amount),
                    maximum: None,
                    ..
                }] if *amount > 0
            ) =>
        {
            ("activated.put_source_counter", "counter.source_change")
        }
        AbilityAst::ActivatedEffects { effects, .. }
            if matches!(
                effects.as_slice(),
                [crate::EffectSpec::LibraryTop(
                    crate::LibraryTopAction::RevealedDraw {
                        disposition: vizier_rules::RevealedDrawDisposition::MayCastWithoutManaCost,
                        ..
                    }
                )]
            ) =>
        {
            (
                "structured.draw_reveal_then_may_cast",
                "draw.reveal_then_may_cast",
            )
        }
        AbilityAst::ActivatedEffects { .. } => ("structured.activated_effects", "effects.ordered"),
        AbilityAst::TriggeredEffects { .. } => ("structured.triggered_effects", "effects.ordered"),
        AbilityAst::SpellEffects(_) => ("structured.spell_effects", "effects.ordered"),
        _ => unreachable!("static and trigger abilities returned before metadata dispatch"),
    }
}

fn specialized_spell_metadata(ast: &AbilityAst) -> Option<(&'static str, &'static str)> {
    match ast {
        AbilityAst::SpellEffects(spell) => match spell.effects.as_slice() {
            [
                crate::EffectSpec::LibraryTop(crate::LibraryTopAction::RevealedDraw {
                    disposition: vizier_rules::RevealedDrawDisposition::MayCastWithoutManaCost,
                    ..
                }),
            ] => Some((
                "structured.draw_reveal_then_may_cast",
                "draw.reveal_then_may_cast",
            )),
            [
                crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
                    recipient: crate::ResourceRecipient::AbilityController,
                    ..
                }),
            ] => Some(("structured.add_controller_mana", "mana.add_counted")),
            [
                crate::EffectSpec::AddControllerManaFromObjectManaValue {
                    output: crate::ManaValueOutput::Fixed(_),
                    ..
                },
            ] if !spell.additional_costs.is_empty() => Some(sacrifice_for_mana_metadata()),
            [
                crate::EffectSpec::AddControllerManaFromObjectManaValue {
                    output: crate::ManaValueOutput::Combination(_),
                    additional: 0,
                    spend_restrictions,
                    ..
                },
            ] if spend_restrictions.is_empty() && !spell.additional_costs.is_empty() => {
                Some(sacrifice_for_mana_combination_metadata())
            }
            [crate::EffectSpec::AuraAttachment] => aura_spell_metadata(spell),
            [crate::EffectSpec::CounterOrDestroyTarget] => Some(counter_or_destroy_metadata()),
            [crate::EffectSpec::ExileTargetGainLifeEqualPower] => Some((
                "structured.exile_target_gain_life_equal_power",
                "zone.exile_and_life_gain",
            )),
            [crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(_))] => {
                Some(("structured.move_target", "zone.move"))
            }
            [crate::EffectSpec::ChangeTextWords(_)] => {
                Some(crate::compiler_text_words::structured_metadata())
            }
            [
                crate::EffectSpec::DestroyObject {
                    recipient: crate::EffectRecipient::Target,
                    regeneration_allowed: true,
                },
            ] => Some(("structured.destroy_target", "zone.destroy")),
            [
                crate::EffectSpec::DestroyObject {
                    recipient: crate::EffectRecipient::Target,
                    regeneration_allowed: false,
                },
            ] => Some((
                "structured.destroy_target_without_regeneration",
                "zone.destroy_without_regeneration",
            )),
            [
                crate::EffectSpec::DestroyAll {
                    regeneration_allowed: true,
                    ..
                },
            ] => Some(("structured.destroy_all", "zone.destroy")),
            [
                crate::EffectSpec::DestroyAll {
                    regeneration_allowed: false,
                    ..
                },
            ] => Some((
                "structured.destroy_all_without_regeneration",
                "zone.destroy_all_without_regeneration",
            )),
            _ => None,
        },
        _ => None,
    }
}

fn mana_metadata(amount: u32) -> (&'static str, &'static str) {
    (
        "structured.add_mana",
        if amount == 1 {
            "mana.add_one"
        } else {
            "mana.add_counted"
        },
    )
}

fn activated_mana_metadata(
    activation: &crate::ActivationSpec,
    effects: &[crate::EffectSpec],
) -> (&'static str, &'static str) {
    if matches!(
        effects,
        [
            crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources { .. }),
            crate::EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                recipient: crate::EffectRecipient::AbilityController,
                ..
            }),
        ]
    ) {
        return (
            "structured.mana_and_controller_damage",
            "mana.and_controller_damage",
        );
    }
    if matches!(effects, [crate::EffectSpec::Conditional { .. }]) {
        return ("structured.conditional_effects", "mana.conditional");
    }
    if matches!(
        effects,
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::ProduceResources {
                stored_kind: Some(crate::ManaKindSource::ChosenColor),
                ..
            }
        )]
    ) {
        return ("structured.add_chosen_color_mana", "mana.add_chosen_color");
    }
    let amount = match effects {
        [
            crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
                choices, ..
            }),
        ] => crate::ability_spec::uniform_mana_outputs(choices).map_or(1, |(_, amount)| amount),
        _ => unreachable!("mana abilities carry one add-mana effect"),
    };
    if activation.mana_kind_choices.is_empty() {
        mana_metadata(amount)
    } else if amount == 1 {
        mana_choice_metadata()
    } else {
        (
            "structured.add_mana_choice",
            "mana.add_counted_color_choice",
        )
    }
}

const fn is_trigger(ast: &AbilityAst) -> bool {
    matches!(ast, AbilityAst::TriggeredEffects { .. })
}

const fn is_static(ast: &AbilityAst) -> bool {
    matches!(
        ast,
        AbilityAst::StaticEffects { .. } | AbilityAst::StaticGrantAbility { .. }
    )
}

const fn counter_or_destroy_metadata() -> (&'static str, &'static str) {
    (
        "structured.counter_spell_or_destroy_permanent",
        "stack.counter_or_zone.destroy",
    )
}

const fn static_metadata(ast: &AbilityAst) -> (&'static str, &'static str) {
    match ast {
        AbilityAst::StaticEffects { .. } => ("structured.static_effects", "effects.ordered"),
        AbilityAst::StaticGrantAbility { .. } => (
            "structured.static_grant_ability",
            "continuous.grant_ability",
        ),
        _ => unreachable!(),
    }
}

const fn mana_choice_metadata() -> (&'static str, &'static str) {
    ("structured.add_mana_choice", "mana.add_one_color_choice")
}

fn trigger_metadata(ast: &AbilityAst) -> (&'static str, &'static str) {
    if ast == &crate::compiler_triggers::training::training_keyword() {
        return ("keyword.training", "keyword.training");
    }
    match ast {
        AbilityAst::TriggeredEffects {
            trigger,
            active_zones,
            effects,
            ..
        } if active_zones.as_slice() == [crate::AbilityZone::Command]
            && trigger.event == crate::TriggerEventKind::DrawCard
            && trigger.controller_scope == crate::TriggerControllerScope::Any
            && matches!(
                effects.as_slice(),
                [crate::EffectSpec::TriggerPlayerChange {
                    effect: crate::TriggerEffect::LoseLife {
                        player: crate::TriggerPlayer::AbilityController,
                        ..
                    },
                }]
            ) =>
        {
            ("trigger.draw_card", "life.any_draw_controller_loss")
        }
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(
                effects.as_slice(),
                [crate::EffectSpec::ArmCounterCleanup { .. }]
            ) =>
        {
            (
                "trigger.effects",
                "trigger.persistent_marked_land_counter_cleanup",
            )
        }
        AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } if is_source_damage_player_counter(trigger, effects) => (
            "structured.triggered_effects",
            "trigger.source_damages_player_counter",
        ),
        AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } if trigger.subject == crate::TriggerSubject::Source
            && trigger.from_zone == Some(crate::AbilityZone::Battlefield)
            && trigger.to_zone == Some(crate::AbilityZone::Graveyard)
            && matches!(
                effects.as_slice(),
                [crate::EffectSpec::LoseLife {
                    recipient: crate::EffectRecipient::OpponentsOfAbilityController,
                    ..
                }]
            ) =>
        {
            (
                "trigger.source_graveyard_opponents_lose_life",
                "life.source_graveyard_opponents_loss",
            )
        }
        AbilityAst::TriggeredEffects { .. } => ("structured.triggered_effects", "effects.ordered"),
        _ => unreachable!("non-trigger metadata"),
    }
}

fn is_source_damage_player_counter(
    trigger: &crate::TriggerSpec,
    effects: &[crate::EffectSpec],
) -> bool {
    trigger.event == crate::TriggerEventKind::Damage
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && trigger.subject == crate::TriggerSubject::Source
        && trigger.object_filter == Some(crate::TargetSpecPredicate::Player)
        && matches!(
            effects,
            [crate::EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::PutCounterOnPlayer { amount: 1, .. },
            }]
        )
}

const fn aura_metadata(permanent_type: PermanentType) -> (&'static str, &'static str) {
    match permanent_type {
        PermanentType::Creature => ("structured.enchant_creature", "attachment.aura"),
        PermanentType::Land => ("structured.enchant_land", "attachment.aura"),
        PermanentType::Artifact => ("structured.enchant_artifact", "attachment.aura"),
        PermanentType::Enchantment => ("structured.enchant_enchantment", "attachment.aura"),
        PermanentType::Planeswalker => ("structured.enchant_planeswalker", "attachment.aura"),
    }
}

fn aura_spell_metadata(spell: &crate::SpellEffectSpec) -> Option<(&'static str, &'static str)> {
    let [target] = spell.targets.as_slice() else {
        return None;
    };
    match &target.predicate {
        crate::TargetSpecPredicate::Player => {
            Some(("structured.enchant_player", "attachment.aura"))
        }
        crate::TargetSpecPredicate::PermanentTypes(types) if types.len() == 1 => {
            Some(aura_metadata(types[0]))
        }
        crate::TargetSpecPredicate::SourceControllerPermanentTypes(types)
            if types.as_slice() == [PermanentType::Land] =>
        {
            Some(("structured.enchant_land_you_control", "attachment.aura"))
        }
        crate::TargetSpecPredicate::PermanentSubtype(_) => {
            Some(("structured.enchant_subtype", "attachment.aura"))
        }
        crate::TargetSpecPredicate::ZoneCards { .. } => Some((
            "structured.enchant_zone_card",
            "attachment.aura_graveyard_card",
        )),
        _ => None,
    }
}

const fn sacrifice_for_mana_metadata() -> (&'static str, &'static str) {
    (
        "structured.sacrifice_creature_for_mana_value",
        "cost.sacrifice_permanent_and_mana.add_mana_value",
    )
}

const fn sacrifice_for_mana_combination_metadata() -> (&'static str, &'static str) {
    (
        "structured.object_mana_value_combination",
        "cost.object_mana_value_combination",
    )
}
