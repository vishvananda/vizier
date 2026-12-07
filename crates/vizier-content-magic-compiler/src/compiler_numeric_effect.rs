#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;

use crate::ability_spec::spell_effects;
use crate::{MassDamageSelector, TargetSpecPredicate};

#[path = "compiler_numeric_effect_chosen_x.rs"]
pub(crate) mod chosen_x;
#[path = "compiler_damage_life.rs"]
pub(crate) mod damage_life;
#[path = "compiler_damage_scry.rs"]
mod damage_scry;
#[cfg(feature = "oracle-grammar")]
pub(crate) use damage_scry::append_scry as append_damage_scry;
pub(crate) use damage_scry::lower as lower_damage_scry;
#[path = "compiler_numeric_effect_targeted.rs"]
mod targeted;
#[cfg(feature = "oracle-grammar")]
pub(crate) use targeted::targeted_damage;

#[cfg(test)]
#[path = "compiler_numeric_effect_creature_or_planeswalker_tests.rs"]
pub(crate) mod creature_or_planeswalker_tests;

pub(crate) fn unpreventable_creature_damage() -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![crate::ability_spec::one(TargetSpecPredicate::Any)],
            vec![EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Variable(NumberVariable::ChosenX),
                recipient: EffectRecipient::TargetCannotBePreventedOrRedirectedIfCreature,
            })],
            None,
        ),
        "spell.unpreventable_creature_damage",
        "damage.chosen_x_unpreventable_creature",
    )
}

#[cfg(test)]
pub(crate) fn assert_goblin_grenade_compiles_and_renders() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000904","name":"Goblin Grenade","layout":"normal","mana_cost":"{R}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, sacrifice a Goblin.\nGoblin Grenade deals 5 damage to any target."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("goblin grenade");
    assert!(matches!(
        compiled.abilities[0].spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Sacrifice(
            crate::TargetSpecPredicate::PermanentSubtypes(subtypes)
        )] if subtypes == &["Goblin"]
    ));
    assert!(matches!(
        compiled.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: crate::NumberExpr::Constant(5),
                recipient: crate::EffectRecipient::Target,
            }
        )]
    ));
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("pack");
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        report.blocks[0]
            .plain_text(&pack.catalog)
            .expect("rules text"),
        "As an additional cost to cast this spell, sacrifice a Goblin.\nGoblin Grenade deals 5 damage to any target."
    );
}

pub(crate) fn damage_regeneration_prohibition(
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![crate::ability_spec::one(TargetSpecPredicate::Any)],
            vec![
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Constant(amount),
                    recipient: EffectRecipient::Target,
                }),
                EffectSpec::CantBeRegeneratedUntilEndOfTurn,
            ],
            Some(crate::EffectDuration::UntilEndOfTurn),
        ),
        "spell.ordered_effects",
        "damage.targeted_and_regeneration_prohibition",
    )
}

pub(crate) fn lower_numeric_effect(
    effect: &EffectSpec,
    kind: crate::AbilityKind,
    duration: Option<crate::EffectDuration>,
) -> Option<Program> {
    if let Some(program) = crate::compiler_triggers::entry_other_damage::lower(effect, kind) {
        return Some(program);
    }
    let mut program = match effect {
        EffectSpec::OpponentDamage { .. } => {
            crate::compiler_each_opponent_damage::lower(effect, kind)?
        }
        EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
            opponents_only,
            exclude_source,
            amount,
            permanent_types,
            required_subtypes,
            excluded_subtypes,
            keyword,
            attacking,
            players,
        }) => vizier_content_magic::mass_damage_program::opponents(
            crate::compiler_numeric::selected_mass_damage(
                amount,
                &MassDamageSelector {
                    permanent_types: permanent_types.clone(),
                    required_subtypes: required_subtypes.clone(),
                    excluded_subtypes: excluded_subtypes.clone(),
                    keyword: *keyword,
                    attacking: *attacking,
                    players: *players,
                },
                *exclude_source,
            ),
            *opponents_only,
        ),
        EffectSpec::Primitive(crate::EffectPrimitive::Draw { count, recipient }) => {
            crate::compiler_numeric::targeted_draw(count, *recipient == EffectRecipient::Target)
        }
        EffectSpec::Primitive(crate::EffectPrimitive::LifeGain { amount, recipient }) => {
            match recipient {
                EffectRecipient::Target => crate::compiler_numeric::targeted_life_gain(amount),
                EffectRecipient::AbilityController => {
                    crate::compiler_numeric::controller_life_gain(amount)
                }
                _ => return None,
            }
        }
        EffectSpec::LoseLife {
            amount: NumberExpr::Variable(NumberVariable::Star),
            recipient: EffectRecipient::Target,
        } if kind == crate::AbilityKind::Triggered => {
            crate::compiler_player_life_loss::lower_source_power()
        }
        EffectSpec::LoseLife { amount, recipient } => {
            crate::compiler_player_life_loss::lower_single(amount, *recipient)?
        }
        EffectSpec::Primitive(crate::EffectPrimitive::CharacteristicModifierChoice {
            alternatives,
            recipient: EffectRecipient::AttachedObject,
        }) => {
            let values = alternatives.clone().map(|v| v.values);
            let [
                [NumberExpr::Constant(a), NumberExpr::Constant(b)],
                [NumberExpr::Constant(c), NumberExpr::Constant(d)],
            ] = values
            else {
                return None;
            };
            crate::compiler_continuous_effect::attached_pump_choice_resolution([[a, b], [c, d]])
        }
        EffectSpec::CountedObjects {
            consumer: crate::ability_spec::ObjectCountConsumer::ModifyPowerToughness { .. },
            ..
        } => crate::compiler_continuous_effect::counted_pump_resolution(effect, kind, duration?)?,
        EffectSpec::Pump {
            power,
            toughness,
            recipient,
        } => {
            let duration = duration.expect("temporary pump duration");
            let mut program = if *recipient == EffectRecipient::AttachedObject {
                crate::compiler_continuous_effect::pump_resolution_for_attached_object(
                    power, toughness, duration,
                )
            } else {
                crate::compiler_continuous_effect::pump_resolution(power, toughness, duration)
            };
            if kind == crate::AbilityKind::Triggered {
                program.kind = ProgramKind::TriggerResolution;
            }
            program
        }
        EffectSpec::CombatCountPowerToughness {
            power,
            toughness,
            count: crate::CombatCountSpec::BlockersBeyondFirst,
            ..
        } => {
            let (crate::NumberExpr::Constant(power), crate::NumberExpr::Constant(toughness)) =
                (power, toughness)
            else {
                unreachable!("blocked-count pump uses constant modifiers")
            };
            if power == toughness {
                crate::compiler_continuous_effect::rampage_pump_resolution(
                    *power,
                    duration.expect("temporary blocked-count pump duration"),
                )
            } else {
                crate::compiler_continuous_effect::blocked_count_pump_resolution(
                    *power,
                    *toughness,
                    duration.expect("temporary blocked-count pump duration"),
                )
            }
        }
        EffectSpec::SetBasicLandTypeUntilSourceLeaves {
            land_type,
            until_controller_untap: true,
            ..
        } => crate::compiler_continuous_effect::basic_land_type_resolution(
            *land_type,
            duration.expect("temporary basic land type duration"),
        ),
        EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics {
            value:
                crate::BasePowerToughnessValue::Fixed {
                    power,
                    toughness: Some(toughness),
                },
            recipient: EffectRecipient::Source,
        }) => crate::compiler_continuous_effect::source_pump_resolution(
            power,
            toughness,
            duration.expect("temporary source base stats"),
            ProgramKind::Resolution,
        ),
        EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics {
            value: crate::BasePowerToughnessValue::Fixed { power, toughness },
            ..
        }) => crate::compiler_continuous_effect::power_toughness_resolution(
            power,
            toughness.as_ref(),
            duration.expect("temporary base power and toughness duration"),
        ),
        EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. }) => {
            crate::compiler_continuous_effect::object_set_pump_resolution(
                effect,
                duration.expect("temporary object-set pump duration"),
                ProgramKind::Resolution,
            )
        }
        EffectSpec::CombatCountPowerToughness {
            count: crate::CombatCountSpec::OtherParticipantsWithSubtype { .. },
            ..
        } => crate::compiler_continuous_effect::source_combat_role_count_pump_resolution(
            effect,
            duration.expect("temporary combat-role pump duration"),
            if kind == crate::AbilityKind::Triggered {
                ProgramKind::TriggerResolution
            } else {
                ProgramKind::Resolution
            },
        ),
        EffectSpec::RelatedObjectsGainKeyword { keyword, selector } => {
            crate::compiler_continuous_effect::related_keyword_resolution(
                *keyword,
                selector,
                duration.as_ref().expect("related keyword duration"),
                match kind {
                    crate::AbilityKind::Triggered => ProgramKind::TriggerResolution,
                    _ => ProgramKind::Resolution,
                },
            )
        }
        EffectSpec::SetTapped { tapped, recipient } => match recipient {
            EffectRecipient::Source => crate::compiler_effects::source_bool_action_program(
                ActionKind::SetObjectTapped,
                *tapped,
                if kind == crate::AbilityKind::Triggered {
                    ProgramKind::TriggerResolution
                } else {
                    ProgramKind::Resolution
                },
            ),
            EffectRecipient::AttachedObject if kind == crate::AbilityKind::Activated => {
                crate::compiler_continuous_effect::set_tapped_attached_object_resolution(*tapped)
            }
            _ => {
                crate::compiler_effects::set_tapped(*tapped, kind == crate::AbilityKind::Triggered)
            }
        },
        _ => return None,
    };
    if kind == crate::AbilityKind::Triggered
        && matches!(
            effect,
            EffectSpec::Primitive(crate::EffectPrimitive::MassDamage { .. })
        )
    {
        program.kind = ProgramKind::TriggerResolution;
    }
    Some(program)
}

pub(crate) fn lower_spec(spec: &crate::AbilitySpec) -> Program {
    if let Some(program) = crate::compiler_paradox::lower(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_cipher::lower_composed(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_undergrowth::lower(spec) {
        return program;
    }
    if spec.effects.as_slice() == [crate::EffectSpec::RequireAttackAtPlayer] {
        return vizier_content_magic::attack_player::program();
    }
    if spec.effects == [crate::EffectSpec::RequireSourceAttackAtRandomOpponent] {
        return vizier_content_magic::attack_player::random_opponent_program();
    }
    if let [crate::EffectSpec::SampleMissingSourceCounter(kinds)] = spec.effects.as_slice() {
        return vizier_content_magic::random_missing_counter_placement::program(*kinds);
    }
    if let Some(program) = crate::compiler_target_group_effect::lower(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_coven::lower(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_void::lower(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_permanent_guard::lower(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_fateful_hour::lower(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_ascend::lower_branch(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_addendum::lower(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_opus::lower(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_adamant::lower(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_draw_life::lower(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_source_count_condition::lower(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_teamwork::lower(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_converge::lower(spec) {
        return program;
    }
    if let Some(program) = crate::compiler_ferocious::lower(spec) {
        return program;
    }
    if let Some(program) =
        crate::compiler_gift::lower(spec).or_else(|| crate::compiler_gift_riders::lower(spec))
    {
        return program;
    }
    if spec.mode_choice.is_some()
        && spec.effects.is_empty()
        && spec.kind != crate::AbilityKind::Static
    {
        return Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: if spec.kind == crate::AbilityKind::Triggered {
                ProgramKind::TriggerResolution
            } else {
                ProgramKind::Resolution
            },
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::new(),
            operations: vec![vizier_rules::Operation::Return],
        };
    }
    if spec.kind == crate::AbilityKind::Triggered
        && let [
            EffectSpec::Pump {
                power,
                toughness,
                recipient: EffectRecipient::Source,
            },
        ] = spec.effects.as_slice()
        && let Some(duration) = spec.duration.clone()
    {
        return crate::compiler_continuous_effect::source_pump_resolution(
            power,
            toughness,
            duration,
            ProgramKind::TriggerResolution,
        );
    }
    if let Some(program) = lower_whole_spec(spec) {
        return program;
    }
    if spec.effects.is_empty()
        && (spec.resolution_payment.is_some()
            || spec.resolution_sacrifice.is_some()
            || spec.kind == crate::AbilityKind::Activated)
    {
        return Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: match spec.kind {
                crate::AbilityKind::Triggered => vizier_rules::ProgramKind::TriggerResolution,
                crate::AbilityKind::Activated
                | crate::AbilityKind::Spell
                | crate::AbilityKind::Static => vizier_rules::ProgramKind::Resolution,
            },
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::new(),
            operations: vec![vizier_rules::Operation::Return],
        };
    }
    if let Some(program) = super::spell_cantrip::lower_program(spec) {
        return program;
    }
    let [effect] = spec.effects.as_slice() else {
        unreachable!("compiler ability specs have one effect: {spec:?}")
    };
    if let Some(program) = lower_single_effect(spec, effect) {
        return program;
    }
    lower_non_delegated_effect(spec.kind, effect)
}

/// Effects whose resolution program is fixed apart from the spec's duration.
fn lower_duration_effect(spec: &crate::AbilitySpec, effect: &EffectSpec) -> Option<Program> {
    Some(match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. })
            if spec.kind != crate::AbilityKind::Triggered =>
        {
            crate::compiler_continuous_effect::object_set_pump_resolution(
                effect,
                spec.duration.clone()?,
                ProgramKind::Resolution,
            )
        }
        EffectSpec::GrantKeyword { keyword, recipient } => {
            let duration = spec.duration.clone().expect("temporary keyword duration");
            let mut program = if *recipient == EffectRecipient::AttachedObject {
                crate::compiler_continuous_effect::keyword_resolution_for_attached_object(
                    *keyword, duration,
                )
            } else {
                crate::compiler_continuous_effect::keyword_resolution(*keyword, duration)
            };
            if spec.kind == crate::AbilityKind::Triggered && *recipient == EffectRecipient::Target {
                program.kind = ProgramKind::TriggerResolution;
            }
            program
        }
        EffectSpec::RemoveKeyword {
            keyword,
            recipient: EffectRecipient::Target,
        } => crate::compiler_continuous_effect::target_value_resolution_for_keyword_removal(
            *keyword,
            spec.duration
                .clone()
                .expect("temporary keyword-removal duration"),
        ),
        EffectSpec::StaticSelectedPermanentEffects { selector, effects }
            if matches!(
                spec.kind,
                crate::AbilityKind::Spell | crate::AbilityKind::Activated
            ) && spec.duration.is_some()
                && matches!(
                    effects.as_slice(),
                    [crate::StaticPermanentEffect::RemoveKeyword(_)]
                ) =>
        {
            let [crate::StaticPermanentEffect::RemoveKeyword(keyword)] = effects.as_slice() else {
                unreachable!("selected keyword-removal effect shape");
            };
            crate::compiler_continuous_effect::selected_keyword_removal_resolution(
                selector,
                *keyword,
                spec.duration
                    .clone()
                    .expect("selected keyword-removal duration"),
            )?
        }
        EffectSpec::CantBeBlockedUntilEndOfTurn {
            recipient: crate::EffectRecipient::Source,
        } => crate::compiler_continuous_effect::source_no_defender_resolution(
            spec.duration
                .clone()
                .expect("temporary source restriction duration"),
        ),
        EffectSpec::CantBeBlockedUntilEndOfTurn { .. }
        | EffectSpec::WallEvasionUntilEndOfTurn
        | EffectSpec::CantBeRegeneratedUntilEndOfTurn => {
            crate::compiler_continuous_effect::target_resolution(
                spec.duration
                    .clone()
                    .expect("temporary restriction duration"),
            )
        }
        EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn { selector: None } => {
            crate::compiler_continuous_effect::source_no_defender_resolution(
                spec.duration
                    .clone()
                    .expect("temporary no-defender duration"),
            )
        }
        EffectSpec::GiveAbility {
            recipient: EffectRecipient::Target,
            ..
        } if spec.duration.is_some() => crate::compiler_continuous_effect::target_resolution(
            spec.duration
                .clone()
                .expect("temporary granted ability duration"),
        ),
        _ => return None,
    })
}

fn lower_non_delegated_effect(kind: crate::AbilityKind, effect: &EffectSpec) -> Program {
    match effect {
        EffectSpec::ChooseTappedState { .. } => crate::compiler_effects::choose_tapped_state(),
        EffectSpec::CreateToken { token, .. } if token.copy_target => {
            crate::compiler_token::lower_copy_target(kind)
        }
        EffectSpec::CreateToken { count, token } => {
            crate::compiler_token::lower_creation(count, token)
        }
        EffectSpec::CreateTokenWithAttachmentCounters { .. } => {
            crate::compiler_attachment_counters::lower(kind)
        }
        EffectSpec::Regenerate { .. } => crate::compiler_effects::target_action_program(
            ActionKind::RegenerateObject,
            ProgramKind::Resolution,
        ),
        EffectSpec::CounterTarget(crate::EffectRecipient::Target) => {
            crate::compiler_effects::target_action_program(
                ActionKind::CounterStackObject,
                ProgramKind::Resolution,
            )
        }
        EffectSpec::CounterTargetUnlessControllerPays(_)
        | EffectSpec::CombatTargetPayment { .. }
        | EffectSpec::CreateLifePaidManaPermission(_)
        | EffectSpec::ForcedLandManaTransfer => unreachable!("lowered specialized effect"),
        EffectSpec::CounterOrDestroyTarget => crate::compiler_effects::counter_or_destroy_program(),
        EffectSpec::AuraAttachment => crate::compiler_effects::validate_target_program(),
        effect => unreachable!("effect without a lowering owner: {effect:?}"),
    }
}

fn lower_whole_spec(spec: &crate::AbilitySpec) -> Option<Program> {
    crate::compiler_discover_composed::lower(spec)
        .or_else(|| crate::compiler_support::lower_empty(spec))
        .or_else(|| crate::compiler_support_temporary_control::lower(spec))
        .or_else(|| crate::compiler_temporary_control_role::lower(spec))
        .or_else(|| super::composed_targeted_counter::lower(spec))
        .or_else(|| super::composed_temporary_pump::lower(spec))
        .or_else(|| crate::compiler_living_weapon::lower(spec))
        .or_else(|| crate::compiler_role_composed::lower(spec))
        .or_else(|| crate::compiler_role_token::lower(spec))
        .or_else(|| crate::compiler_role_damage::lower(spec))
        .or_else(|| crate::compiler_observed_pump::lower(spec))
        .or_else(|| crate::compiler_cloak::lower(spec))
        .or_else(|| crate::compiler_manifest::lower(spec))
        .or_else(|| crate::compiler_hideaway::lower(spec))
        .or_else(|| crate::compiler_investigate::lower(spec))
        .or_else(|| crate::compiler_token::lower_draw_then_token(spec))
        .or_else(|| crate::compiler_banding_removal::resolution(spec))
        .or_else(|| crate::compiler_mana_replacement::lower_temporary_basic_land_mana_addition(spec))
        .or_else(|| crate::compiler_ice_combat::lower(spec))
        .or_else(|| crate::compiler_tap_damage::lower_spec(spec))
        .or_else(|| crate::compiler_combat_partition::lower_attached_blocked_power_damage(spec))
        .or_else(|| crate::compiler_damage_attached_source::lower_entry_power_damage(spec))
        .or_else(|| crate::compiler_static::lower_conditional_static_effects(spec))
        .or_else(|| crate::compiler_target_exile::lower_fixed_target_set(spec))
        .or_else(|| crate::compiler_continuous_effect::self_pump_no_defender_resolution(spec))
        .or_else(|| {
            crate::compiler_continuous_effect::source_keyword_removal_resolution(spec)
        })
        .or_else(|| crate::compiler_continuous_effect::object_set_animation_resolution(spec))
        .or_else(|| crate::compiler_triggers::lowering::lower_event_object_keyword(spec))
        .or_else(|| crate::compiler_triggers::lower_combat_object_regeneration_prohibition(spec))
        .or_else(|| crate::compiler_continuous_effect::rampage_resolution(spec))
        .or_else(|| crate::compiler_untap_step::source_shroud_tap_resolution(spec))
        .or_else(|| crate::compiler_continuous_effect::targeted_pump_sequence::resolution(spec))
        .or_else(|| crate::compiler_continuous_effect::destroy_then_set_pump_resolution(spec))
        .or_else(|| crate::compiler_continuous_effect::object_set_pump_pair_resolution(spec))
        .or_else(|| crate::compiler_continuous_effect::paired_keyword_resolution(spec))
        .or_else(|| crate::compiler_continuous_effect::combined_keyword_ability_resolution(spec))
        .or_else(|| crate::compiler_continuous_effect::combined_pump_keyword_resolution(spec))
        .or_else(|| {
            crate::compiler_continuous_effect::controller_damage::self_characteristic_and_controller_damage_resolution(spec)
        })
        .or_else(|| crate::compiler_continuous_effect::characteristic_resolution(spec))
        .or_else(|| crate::compiler_random::lower_primary(spec))
        .or_else(|| crate::compiler_spell_additional_cost::lower(spec))
        .or_else(|| crate::compiler_player_events::lower_step(spec))
        .or_else(|| crate::compiler_effects::lower_composed_effects(spec))
}

fn lower_single_effect(spec: &crate::AbilitySpec, effect: &EffectSpec) -> Option<Program> {
    if spec.kind == crate::AbilityKind::Activated
        && spec.targets.is_empty()
        && matches!(effect, EffectSpec::CreateToken { count: crate::ResolutionNumberExpression::Constant(1), token } if token.copy_target && token.self_reference_is_creature)
    {
        return Some(vizier_content_magic::token_copy_program::plain_source_copy());
    }
    if let Some(program) = crate::compiler_triggers::lower_each_upkeep_token(spec) {
        return Some(program);
    }

    if spec.kind == crate::AbilityKind::Triggered
        && spec.targets.is_empty()
        && let Some(program) = crate::compiler_triggers::lower_counter_observed_spell(effect)
    {
        return Some(program);
    }

    lower_duration_effect(spec, effect)
        .or_else(|| {
            crate::compiler_effects::lower_direct_effect(
                effect,
                spec.kind,
                spec.activation
                    .as_ref()
                    .is_some_and(|activation| activation.mana_ability),
            )
        })
        .or_else(|| crate::compiler_stored_integer::lower_effect(spec.kind, effect))
        .or_else(|| lower_numeric_effect(effect, spec.kind, spec.duration.clone()))
        .or_else(|| crate::compiler_life_paid_mana::lower_effect(effect))
        .or_else(|| crate::compiler_life_exchange::lower(spec, effect))
        .or_else(|| crate::compiler_ordered_zones::lower_effect(effect))
        .or_else(|| crate::compiler_combat_partition::lower_effect(effect))
        .or_else(|| crate::compiler_controlled_play::lower_effect(effect))
        .or_else(|| crate::compiler_turn_face_up::lower_effect(effect))
        .or_else(|| crate::compiler_face_down_cast::lower_effect(effect))
        .or_else(|| crate::compiler_madness::lower_effect(effect))
        .or_else(|| crate::compiler_miracle::lower_effect(effect))
        .or_else(|| crate::compiler_rebound::lower_effect(effect))
        .or_else(|| crate::compiler_cipher::lower_effect(effect))
        .or_else(|| crate::compiler_equalization::lower_effect(effect))
}

pub(crate) fn lower_one_effect_spec(spec: &crate::AbilitySpec) -> Option<Program> {
    if let Some(program) = crate::compiler_void::lower(spec) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_fateful_hour::lower(spec) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_ascend::lower_branch(spec) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_addendum::lower(spec) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_opus::lower(spec) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_adamant::lower(spec) {
        return Some(program);
    }
    if let Some(program) = lower_whole_spec(spec) {
        return Some(program);
    }
    let [effect] = spec.effects.as_slice() else {
        return None;
    };
    Some(
        lower_single_effect(spec, effect)
            .unwrap_or_else(|| lower_non_delegated_effect(spec.kind, effect)),
    )
}
