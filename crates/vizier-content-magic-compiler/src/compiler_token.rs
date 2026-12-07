use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation, Program,
    ProgramKind, ProposalKind, Register, ValueType,
};

use crate::{
    AbilityAst, AbilityKind, EffectSpec, ManaColor, ResolutionNumberExpression, TokenSpec,
};

#[cfg(test)]
#[path = "token_body_tests.rs"]
mod body_tests;

#[cfg(all(test, feature = "oracle-grammar"))]
#[path = "compiler_token_announced_x_tests.rs"]
mod announced_x_tests;

#[path = "compiler_token_draw.rs"]
mod draw;
#[cfg(test)]
#[path = "compiler_token_end_step_tests.rs"]
pub(crate) mod end_step_tests;
#[cfg(test)]
#[path = "compiler_token_source_power_end_step.rs"]
mod source_power_end_step;
#[path = "compiler_treasure.rs"]
pub(crate) mod treasure;
pub(super) use draw::lower_draw_then_token;

/// Look up a predefined token's canonical definition by its catalog name.
#[must_use]
pub fn predefined_token(name: &str) -> Option<TokenSpec> {
    treasure::named(name)
        .or_else(|| (name == "Blood").then(blood))
        .or_else(|| crate::compiler_role_token::role(name))
}

pub(crate) fn blood() -> TokenSpec {
    let mut activation = crate::ability_spec::ordinary_activation(
        crate::ManaCostExpr {
            symbols: vec![crate::ManaSymbol::Generic(1)],
        },
        true,
    );
    activation.source_disposition = crate::ActivationSourceDisposition::Sacrifice;
    let mut ability = crate::ability_spec::activated_effects(
        activation,
        Vec::new(),
        vec![EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: crate::NumberExpr::Constant(1),
            recipient: crate::EffectRecipient::AbilityController,
        })],
        None,
    );
    let AbilityAst::ActivatedEffects {
        additional_costs, ..
    } = &mut ability
    else {
        unreachable!("ordinary activated effect");
    };
    additional_costs.push(crate::AdditionalCostSpec::Extension(
        crate::AdditionalCostExtension::DiscardChosenCard,
    ));
    artifact_token("Blood", ability)
}

pub(super) fn creature_token(
    name: &str,
    colors: Vec<ManaColor>,
    subtypes: &[&str],
    power: i64,
    toughness: i64,
) -> TokenSpec {
    TokenSpec {
        mana_cost: None,
        entry_mode: crate::TokenEntryMode::Standard,
        transform_into: None,
        name: name.to_owned(),
        copy_target: false,
        colors,
        supertypes: Vec::new(),
        permanent_types: vec![crate::PermanentType::Creature],
        subtypes: subtypes
            .iter()
            .map(|subtype| (*subtype).to_owned())
            .collect(),
        power,
        toughness,
        keywords: Vec::new(),
        abilities: Vec::new(),
        abilities_as_sentence: false,
        self_reference_is_creature: false,
    }
}

pub(crate) fn artifact_token(name: &str, ability: AbilityAst) -> TokenSpec {
    TokenSpec {
        mana_cost: None,
        entry_mode: crate::TokenEntryMode::Standard,
        transform_into: None,
        name: name.to_owned(),
        copy_target: false,
        colors: Vec::new(),
        supertypes: Vec::new(),
        permanent_types: vec![crate::PermanentType::Artifact],
        subtypes: vec![name.to_owned()],
        power: 0,
        toughness: 0,
        keywords: Vec::new(),
        abilities: vec![ability],
        abilities_as_sentence: false,
        self_reference_is_creature: false,
    }
}

pub(crate) fn source_entry_nontoken_copy() -> (AbilityAst, &'static str, &'static str) {
    let target = crate::TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![crate::PermanentType::Creature],
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: crate::TargetSpecControllerRelation::Any,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: true,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    };
    let trigger = crate::TriggerSpec {
        event: crate::TriggerEventKind::ZoneChange,
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: Some(crate::AbilityZone::Battlefield),
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: Some(crate::TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Enchantment,
        ])),
        controller_scope: crate::TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: crate::TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets: vec![crate::ability_spec::one(target)],
            mode_choice: None,
            effects: vec![EffectSpec::CreateToken {
                count: ResolutionNumberExpression::Constant(1),
                token: crate::compiler_token_copy::creature_copy_token(),
            }],
            duration: None,
        },
        "trigger.source_enters_copy_target_nontoken_creature",
        "object.create_copy_token",
    )
}

pub(super) fn lower(count: &ResolutionNumberExpression) -> Program {
    lower_count(count, crate::TokenEntryMode::Standard)
}

fn lower_count(count: &ResolutionNumberExpression, entry: crate::TokenEntryMode) -> Program {
    let definition = Register::new(0, ValueType::Definition);
    let controller = Register::new(1, ValueType::Player);
    let count_register = Register::new(2, ValueType::Int);
    let mut parameters = vec![definition, controller];
    let mut operations = Vec::new();
    let mut required_capabilities = BTreeSet::new();
    match count {
        ResolutionNumberExpression::OpponentsDamageThisTurn => {
            operations.push(Operation::Query {
                out: count_register,
                kind: vizier_rules::QueryKind::OpponentsDamageThisTurn,
                inputs: vec![controller],
            });
            required_capabilities.insert(Capability::StateQuery);
        }
        ResolutionNumberExpression::Constant(value) => operations.push(Operation::ConstInt {
            out: count_register,
            value: *value,
        }),
        ResolutionNumberExpression::AnnouncedSpellX
        | ResolutionNumberExpression::ResolutionVariable { .. } => parameters.push(count_register),
        ResolutionNumberExpression::EmergeSacrificeToughness {
            object_index: 0,
            otherwise,
        } => {
            let object = Register::new(3, ValueType::Object);
            let fallback = Register::new(4, ValueType::Int);
            parameters.push(object);
            operations.push(Operation::ConstInt {
                out: fallback,
                value: *otherwise,
            });
            operations.push(Operation::Query {
                out: count_register,
                kind: vizier_rules::QueryKind::EmergeSacrificeToughness,
                inputs: vec![object, fallback],
            });
            required_capabilities.insert(Capability::StateQuery);
        }
        ResolutionNumberExpression::ControllerDevotion { color } => {
            let selector = Register::new(3, ValueType::Int);
            required_capabilities.insert(Capability::StateQuery);
            operations.extend([
                Operation::ConstInt {
                    out: selector,
                    value: i64::from(color.runtime_bit()),
                },
                Operation::Query {
                    out: count_register,
                    kind: vizier_rules::QueryKind::ControllerDevotion,
                    inputs: vec![controller, selector],
                },
            ]);
        }
        ResolutionNumberExpression::ObjectManaValue { object_index } => {
            let objects = (0..=*object_index).map(|index| {
                let register = Register::new(3 + index, ValueType::Object);
                parameters.push(register);
                register
            });
            let object = objects
                .last()
                .expect("object mana value has an object parameter");
            operations.push(Operation::Query {
                out: count_register,
                kind: vizier_rules::QueryKind::ObjectManaValue,
                inputs: vec![object],
            });
            required_capabilities.insert(Capability::StateQuery);
        }
        ResolutionNumberExpression::SourcePower => {
            let source = Register::new(3, ValueType::Object);
            parameters.push(source);
            operations.push(Operation::Query {
                out: count_register,
                kind: vizier_rules::QueryKind::ObjectPower,
                inputs: vec![source],
            });
            required_capabilities.insert(Capability::StateQuery);
        }
        _ => unreachable!("normalized token count"),
    }
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    };
    append_creation(
        &mut program,
        [definition, controller, count_register],
        entry,
        0,
        || Register::new(300, ValueType::Bool),
    );
    program.operations.push(Operation::Return);
    program
}

/// Lower a fully typed alternative cost branch only when both ordered
/// effects use the same token and the same count.
pub(super) fn lower_alternative_counted_life(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Spell
        || !spec.targets.is_empty()
        || spec.mode_choice.is_some()
        || spec.resolution_payment.is_some()
        || spec.resolution_sacrifice.is_some()
        || spec.resolution_object_choice.is_some()
    {
        return None;
    }
    let [
        EffectSpec::BinaryBranch {
            kind: crate::BinaryBranchKind::AlternativeCostPaid(cost),
            success,
            failure,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let [
        EffectSpec::CreateToken {
            count: ResolutionNumberExpression::AnnouncedSpellX,
            token: paid_token,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
            amount: crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
            recipient: crate::EffectRecipient::AbilityController,
        }),
    ] = success.as_slice()
    else {
        return None;
    };
    let [
        EffectSpec::CreateToken {
            count: ResolutionNumberExpression::Constant(fixed),
            token: ordinary_token,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
            amount: crate::NumberExpr::Constant(life),
            recipient: crate::EffectRecipient::AbilityController,
        }),
    ] = failure.as_slice()
    else {
        return None;
    };
    if paid_token != ordinary_token
        || fixed != life
        || ordinary_token.copy_target
        || !ordinary_token.abilities.is_empty()
    {
        return None;
    }
    let tapped = match ordinary_token.entry_mode {
        crate::TokenEntryMode::Standard => false,
        crate::TokenEntryMode::Tapped => true,
        crate::TokenEntryMode::TappedAttacking => return None,
    };
    vizier_rules::alternative_counted_tokens_and_life(*cost, u16::try_from(*fixed).ok()?, tapped)
}

pub(super) fn lower_creation(count: &ResolutionNumberExpression, token: &TokenSpec) -> Program {
    lower_count(count, token.entry_mode)
}

pub(super) fn lower_counted(
    kind: crate::AbilityKind,
    amount: &crate::ability_spec::ObjectCountAmount,
    token: &TokenSpec,
    observes_damaged_player: bool,
) -> Option<Program> {
    use crate::compiler_object_count::{excludes_source, invocation};

    if amount.any_count(crate::ability_spec::ObjectCount::uses_player_target) {
        return None;
    }
    let (mut program, bindings, mut registers) = invocation(kind, None, excludes_source(amount))?;
    append_counted(
        &mut program,
        &mut registers,
        bindings,
        amount,
        token,
        observes_damaged_player,
    )?;
    program.operations.push(Operation::Return);
    Some(program)
}

pub(super) fn append_counted(
    program: &mut Program,
    registers: &mut crate::compiler_object_set::RegisterAllocator,
    bindings: crate::compiler_object_count::CountBindings<'_>,
    amount: &crate::ability_spec::ObjectCountAmount,
    token: &TokenSpec,
    observes_damaged_player: bool,
) -> Option<()> {
    let definition = registers.next(ValueType::Definition);
    let parameter = program
        .parameters
        .iter()
        .take_while(|r| r.value_type == ValueType::Definition)
        .count();
    program.parameters.insert(parameter, definition);
    if observes_damaged_player {
        // The first player parameter consumes the observed player. Both the
        // count and the creation use the trigger's controller.
        program
            .parameters
            .insert(parameter + 1, registers.next(ValueType::Player));
    }
    let start = program.operations.len();
    let quantity =
        crate::compiler_object_count::append_amount(program, registers, bindings, amount)?;
    append_creation(
        program,
        [definition, bindings.controller, quantity],
        token.entry_mode,
        start,
        || registers.next(ValueType::Bool),
    );
    Some(())
}

fn append_creation(
    program: &mut Program,
    operands: [Register; 3],
    entry: crate::TokenEntryMode,
    start: usize,
    tapped_register: impl FnOnce() -> Register,
) {
    let mut inputs = operands.to_vec();
    if entry != crate::TokenEntryMode::Standard {
        let tapped = tapped_register();
        program.operations.insert(
            start,
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
        );
        inputs.push(tapped);
        if entry == crate::TokenEntryMode::TappedAttacking {
            inputs.push(tapped);
        }
    }
    program
        .required_capabilities
        .insert(Capability::CreateTokenProposal);
    program.operations.push(Operation::ProposeEvent {
        kind: ProposalKind::CreateToken,
        inputs,
    });
}

pub(super) fn lower_optional(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::Optional {
            chooser: None,
            effects,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let [effect] = effects.as_slice() else {
        return None;
    };
    let EffectSpec::CreateToken {
        count: count @ ResolutionNumberExpression::Constant(amount),
        token,
    } = effect.as_ref()
    else {
        return None;
    };
    let trigger = spec.trigger.as_ref()?;
    if spec.kind != AbilityKind::Triggered
        || !spec.targets.is_empty()
        || spec.mode_choice.is_some()
        || spec.resolution_payment.is_some()
        || spec.resolution_sacrifice.is_some()
        || spec.resolution_object_choice.is_some()
        || trigger.intervening_condition.is_some()
        || token.copy_target
        || token.entry_mode == crate::TokenEntryMode::TappedAttacking
        || !(1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(amount)
    {
        return None;
    }
    let mut program = lower_creation(count, token);
    program.kind = ProgramKind::TriggerResolution;
    let controller = *program.parameters.get(1)?;
    crate::compiler_trigger_controller_binding::bind(&mut program, controller);
    Some(program)
}

pub(super) fn lower_copy_target(kind: AbilityKind) -> Program {
    let target = Register::new(0, ValueType::Target);
    let definition = Register::new(1, ValueType::Definition);
    let controller = Register::new(2, ValueType::Player);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: match kind {
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Activated | AbilityKind::Spell | AbilityKind::Static => {
                ProgramKind::Resolution
            }
        },
        parameters: vec![target, definition, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CreateTokenProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateTokenCopy,
                inputs: vec![target, definition, controller],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn normalize_ast(ast: &AbilityAst) -> Option<Result<AbilityAst, &'static str>> {
    let effects = match ast {
        AbilityAst::ActivatedEffects { effects, .. }
        | AbilityAst::TriggeredEffects { effects, .. } => effects,
        AbilityAst::SpellEffects(spell) => &spell.effects,
        AbilityAst::StaticEffects { .. } | AbilityAst::StaticGrantAbility { .. } => return None,
    };
    if !effects
        .iter()
        .any(|effect| matches!(effect, EffectSpec::CreateToken { .. }))
    {
        return None;
    }
    Some((|| {
        let is_spell = matches!(ast, AbilityAst::SpellEffects(_));
        let mut normalized = ast.clone();
        let effects = match &mut normalized {
            AbilityAst::ActivatedEffects { effects, .. }
            | AbilityAst::TriggeredEffects { effects, .. } => effects,
            AbilityAst::SpellEffects(spell) => &mut spell.effects,
            AbilityAst::StaticEffects { .. } | AbilityAst::StaticGrantAbility { .. } => {
                unreachable!("token effect owner")
            }
        };
        *effects = effects
            .iter()
            .map(|effect| match effect {
                EffectSpec::CreateToken { count, token } => Ok(EffectSpec::CreateToken {
                    count: match count {
                        ResolutionNumberExpression::Constant(value) if (0..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(value) => count.clone(),
                        ResolutionNumberExpression::AnnouncedSpellX if is_spell => count.clone(),
                        ResolutionNumberExpression::ResolutionVariable { .. }
                        | ResolutionNumberExpression::EmergeSacrificeToughness { object_index: 0, .. }
                        | ResolutionNumberExpression::OpponentsDamageThisTurn
                        | ResolutionNumberExpression::ControllerDevotion { .. }
                        | ResolutionNumberExpression::ObjectManaValue { .. }
                        | ResolutionNumberExpression::SourcePower => count.clone(),
                        _ => return Err("token creation count is outside the supported quantity expressions"),
                    },
                    token: normalize_token(token)?,
                }),
                effect => Ok(effect.clone()),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if effects.iter().any(|effect| {
            matches!(
                effect,
                EffectSpec::CreateToken {
                    count: ResolutionNumberExpression::ResolutionVariable { .. },
                    ..
                }
            )
        }) {
            let spec = crate::AbilitySpec::from_ast(&normalized);
            let choice = crate::compiler_resolution_number::choice(&spec)
                .ok_or("token quantity is unbound")?;
            if spec.effects.iter().any(|effect| matches!(effect, EffectSpec::CreateToken { count: ResolutionNumberExpression::ResolutionVariable { variable }, .. } if *variable != choice.variable)) {
                return Err("token quantity does not match its declaration");
            }
        }
        Ok(normalized)
    })())
}

pub(super) fn normalize_token(token: &TokenSpec) -> Result<TokenSpec, &'static str> {
    if token.name.trim().is_empty()
        || token.permanent_types.is_empty()
        || token.colors.contains(&ManaColor::Colorless)
    {
        return Err("token definition is incomplete");
    }
    Ok(TokenSpec {
        entry_mode: token.entry_mode,
        transform_into: token
            .transform_into
            .as_deref()
            .map(normalize_token)
            .transpose()?
            .map(Box::new),
        name: token.name.clone(),
        mana_cost: token.mana_cost.clone(),
        copy_target: token.copy_target,
        colors: normalize_values(&token.colors)?,
        supertypes: normalize_values(&token.supertypes)?,
        permanent_types: normalize_values(&token.permanent_types)?,
        subtypes: normalize_values(&token.subtypes)?,
        power: token.power,
        toughness: token.toughness,
        keywords: normalize_values(&token.keywords)?,
        abilities: token.abilities.clone(),
        abilities_as_sentence: token.abilities_as_sentence,
        self_reference_is_creature: token.self_reference_is_creature,
    })
}

fn normalize_values<T: Clone + Ord>(values: &[T]) -> Result<Vec<T>, &'static str> {
    let mut normalized = values.to_vec();
    normalized.sort_unstable();
    if normalized.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err("token definition values must be unique");
    }
    Ok(normalized)
}

#[cfg(test)]
pub(crate) fn assert_source_power_contracts() {
    source_power_end_step::tests::elemental_mastery_oracle_text_compiles_and_renders();
}

#[cfg(test)]
mod alternative_counted_life_tests {
    use super::*;
    #[test]
    fn typed_branch_lowers_only_equal_ordered_token_and_life_counts() {
        let mut token = creature_token("Zombie Token", vec![ManaColor::Black], &["Zombie"], 2, 2);
        token.entry_mode = crate::TokenEntryMode::Tapped;
        let life = |amount| {
            EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount,
                recipient: crate::EffectRecipient::AbilityController,
            })
        };
        let ast = crate::ability_spec::spell_effects(
            vec![],
            vec![EffectSpec::BinaryBranch {
                kind: crate::BinaryBranchKind::AlternativeCostPaid(
                    vizier_rules::AlternativeCountCost::Madness,
                ),
                success: vec![
                    EffectSpec::CreateToken {
                        count: ResolutionNumberExpression::AnnouncedSpellX,
                        token: token.clone(),
                    },
                    life(crate::NumberExpr::Variable(crate::NumberVariable::ChosenX)),
                ],
                failure: vec![
                    EffectSpec::CreateToken {
                        count: ResolutionNumberExpression::Constant(3),
                        token,
                    },
                    life(crate::NumberExpr::Constant(3)),
                ],
            }],
            None,
        );
        let spec = crate::AbilitySpec::from_ast(&ast);
        let program = lower_alternative_counted_life(&spec).expect("typed branch");
        assert_eq!(
            vizier_rules::decode_alternative_counted_tokens_and_life(&program),
            Some((vizier_rules::AlternativeCountCost::Madness, 3, true))
        );
        let mut wrong = spec.clone();
        let [EffectSpec::BinaryBranch { failure, .. }] = wrong.effects.as_mut_slice() else {
            panic!("branch")
        };
        failure.swap(0, 1);
        assert!(lower_alternative_counted_life(&wrong).is_none());
    }
}
