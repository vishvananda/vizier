use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

use crate::ability_spec::{EffectSpec, activated_effects, mana_ability, one, spell_effects};
use crate::{AbilityAst, ManaColor, ManaCostExpr, ManaSymbol, TargetSpecPredicate};

#[path = "compiler_activation_mana_any_combination.rs"]
pub(crate) mod any_combination;
#[path = "compiler_mana_chosen_color.rs"]
pub(crate) mod chosen_color;
#[path = "compiler_mana_chosen_color_choice.rs"]
pub(crate) mod chosen_color_choice;
#[path = "compiler_mana_conditional.rs"]
mod conditional;
#[cfg(test)]
#[path = "compiler_mana_controller_damage_tests.rs"]
mod controller_damage_tests;
#[path = "compiler_mana_fixed.rs"]
mod fixed;
#[path = "compiler_mana_next_untap.rs"]
pub(super) mod next_untap;
#[cfg(test)]
#[path = "compiler_somberwald_sage_tests.rs"]
mod somberwald_sage_tests;
#[path = "compiler_mana_stored.rs"]
mod stored;
pub(super) use fixed::lower as lower_fixed;
pub(super) use stored::lower as lower_stored;

pub(super) use conditional::lower as lower_conditional;
#[cfg(feature = "oracle-grammar")]
pub(crate) use conditional::{controlled_land, resource_branches};

const NOTED_MANA_KIND_SLOT: u16 = 0;

pub(super) fn validated_resource_action_program(
    fixed_resource: Option<i64>,
    amount_value: i64,
    kind: ProgramKind,
    scope: Option<vizier_rules::LandManaScope>,
) -> Program {
    let player = Register::new(0, ValueType::Player);
    let resource = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    let validation = Register::new(3, ValueType::Int);
    let mut parameters = vec![player];
    let mut operations = Vec::new();
    if let Some(value) = fixed_resource {
        operations.push(Operation::ConstInt {
            out: resource,
            value,
        });
    } else {
        parameters.push(resource);
    }
    operations.extend([
        Operation::ConstInt {
            out: amount,
            value: amount_value,
        },
        Operation::ConstInt {
            out: validation,
            value: scope.map_or(vizier_rules::RESOURCE_VALIDATION_NONE, |scope| scope as i64),
        },
        Operation::ApplyAction {
            kind: ActionKind::AddValidatedResource,
            inputs: vec![player, resource, amount, validation],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::AddValidatedResource,
        )]),
        operations,
    }
}

pub(super) fn lower_source_dependent(effect: &EffectSpec) -> Option<Program> {
    lower_variable_source_counter_mana(effect)
        .or_else(|| lower_resolution_variable_mana(effect))
        .or_else(|| lower_source_counter_mana(effect))
}

pub(super) fn note_paid_mana_kind(
    mut activation: crate::ActivationSpec,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    if !spends_exactly_one_mana(activation.mana_cost.as_ref()?) {
        return None;
    }
    activation.notes_mana_kind_slot = Some(NOTED_MANA_KIND_SLOT);
    Some((
        activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::ChangeSourceCounters {
                counter: crate::CounterKind::Charge,
                amount: crate::ResolutionNumberExpression::Constant(1),
                maximum: None,
            }],
            None,
        ),
        "activated.record_counter_mana_kind",
        "counter.record_mana_kind",
    ))
}

pub(super) fn add_noted_mana_kind(
    mut activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    activation.mana_ability = true;
    (
        activated_effects(
            activation,
            Vec::new(),
            vec![crate::EffectSpec::Primitive(
                crate::EffectPrimitive::ProduceResources {
                    choices: Vec::new(),
                    recipient: crate::ResourceRecipient::ActivatingPlayer,
                    stored_kind: Some(crate::ManaKindSource::NotedInteger(NOTED_MANA_KIND_SLOT)),
                    dynamic_count: None,
                    validation: false,
                },
            )],
            None,
        ),
        "activated.add_last_noted_mana_kind",
        "mana.add_last_noted_kind",
    )
}

fn spends_exactly_one_mana(cost: &ManaCostExpr) -> bool {
    matches!(
        cost.symbols.as_slice(),
        [ManaSymbol::Generic(1) | ManaSymbol::Kind(_)]
    )
}

pub(super) fn lower_composed(spec: &crate::AbilitySpec) -> Option<Program> {
    let activation = spec.activation.as_ref()?;
    if !activation.mana_ability || !spec.targets.is_empty() || spec.duration.is_some() {
        return None;
    }
    let [
        mana @ crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            choices,
            recipient: crate::ResourceRecipient::ActivatingPlayer,
            stored_kind: None,
            dynamic_count: None,
            validation: false,
        }),
        EffectSpec::ChangeSourceCounters {
            counter,
            amount: crate::ResolutionNumberExpression::Constant(counter_change),
            maximum: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if choices.is_empty() {
        return None;
    }
    let mut program = crate::compiler_effects::lower_mana(mana, true)?;
    let Some(Operation::Return) = program.operations.pop() else {
        return None;
    };
    let next = u16::try_from(program.operations.len().checked_add(2)?).ok()?;
    let source = Register::new(next, ValueType::Target);
    let counter_kind = Register::new(next + 1, ValueType::Int);
    let counter_amount = Register::new(next + 2, ValueType::Int);
    program.parameters.push(source);
    program.operations.extend([
        Operation::ConstInt {
            out: counter_kind,
            value: counter.runtime_tag(),
        },
        Operation::ConstInt {
            out: counter_amount,
            value: *counter_change,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: vec![source, counter_kind, counter_amount],
        },
        Operation::Return,
    ]);
    program
        .required_capabilities
        .insert(Capability::CounterChangeProposal);
    Some(program)
}

pub(crate) fn forced_land_mana_transfer() -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(TargetSpecPredicate::Player)],
            vec![EffectSpec::ForcedLandManaTransfer],
            None,
        ),
        "spell.ordered_effects",
        "mana.forced_land_activations_and_pool_transfer",
    )
}

#[cfg(feature = "oracle-grammar")]
pub(super) fn controller_land_mana(
    scope: vizier_rules::LandManaScope,
    colors_only: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let mut kinds = ManaColor::ALL.to_vec();
    if !colors_only {
        kinds.push(ManaColor::Colorless);
    }
    let mut ability = mana_ability(None, true, false, kinds, 1, true);
    let AbilityAst::ActivatedEffects { effects, .. } = &mut ability else {
        unreachable!("mana ability uses the activated effect shape");
    };
    *effects = vec![EffectSpec::LandQualifiedMana(scope)];
    (
        ability,
        "activated.tap_add_mana_controller_land_choice",
        "mana.add_controller_land_kind",
    )
}

pub(crate) fn opponent_land_mana() -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut ability = mana_ability(
        None,
        true,
        false,
        vec![
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
            ManaColor::Red,
            ManaColor::Green,
        ],
        1,
        true,
    );
    let AbilityAst::ActivatedEffects { effects, .. } = &mut ability else {
        return None;
    };
    let crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
        validation, ..
    }) = effects.first_mut()?
    else {
        return None;
    };
    *validation = true;
    Some((
        ability,
        "activated.tap_add_mana_opponent_land_choice",
        "mana.add_opponent_land_kind",
    ))
}

/// One activation of a combination mana ability adds each chosen color in the
/// selected split, preserving the printed color order.
pub(super) fn lower_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    let additions = spec
        .effects
        .iter()
        .map(|effect| match effect {
            crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
                choices,
                recipient: crate::ResourceRecipient::ActivatingPlayer,
                stored_kind: None,
                dynamic_count: None,
                validation: false,
            }) => {
                let (colors, amount) = crate::ability_spec::uniform_mana_outputs(choices)?;
                let [color] = colors.as_slice() else {
                    return None;
                };
                Some((*color, i64::from(amount)))
            }
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let [first, second] = additions.as_slice() else {
        return None;
    };
    (first.0 != second.0).then_some(())?;
    let player = Register::new(0, ValueType::Player);
    let mut operations = Vec::new();
    for (index, (color, amount_value)) in [*first, *second].into_iter().enumerate() {
        let index = u16::try_from(index).ok()?;
        let resource = Register::new(index * 2 + 1, ValueType::Int);
        let amount = Register::new(index * 2 + 2, ValueType::Int);
        operations.extend([
            Operation::ConstInt {
                out: resource,
                value: color as i64,
            },
            Operation::ConstInt {
                out: amount,
                value: amount_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![player, resource, amount],
                continuation_slot: None,
                item_bound: 1,
            },
        ]);
    }
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ActivatedCost,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::AddResource)]),
        operations,
    })
}

/// Bind the same counter measure in either an activation or a resolving trigger.
pub(super) fn source_counter_amount(
    counter: crate::CounterKind,
    counter_kind: Register,
    amount: Register,
    source: Option<Register>,
) -> [Operation; 2] {
    let (kind, inputs) = match source {
        Some(source) => (QueryKind::ObjectCounterCount, vec![source, counter_kind]),
        None => (QueryKind::ResolvingSourceCounterCount, vec![counter_kind]),
    };
    [
        Operation::ConstInt {
            out: counter_kind,
            value: counter.runtime_tag(),
        },
        Operation::Query {
            out: amount,
            kind,
            inputs,
        },
    ]
}

pub(super) fn add_measured_resource(
    color: crate::ManaColor,
    player: Register,
    resource: Register,
    amount: Register,
) -> [Operation; 2] {
    [
        Operation::ConstInt {
            out: resource,
            value: color as i64,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs: vec![player, resource, amount],
            continuation_slot: None,
            item_bound: 1,
        },
    ]
}

pub(super) fn lower_source_counter_mana(effect: &EffectSpec) -> Option<Program> {
    let crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
        choices,
        recipient: crate::ResourceRecipient::ActivatingPlayer,
        stored_kind: None,
        dynamic_count: Some(crate::ResolutionNumberExpression::SourceCounterCount { counter }),
        validation: false,
    }) = effect
    else {
        return None;
    };
    let (colors, fixed_amount) = crate::ability_spec::uniform_mana_outputs(choices)?;
    let [color] = colors.as_slice() else {
        return None;
    };
    (fixed_amount == 1).then_some(())?;
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Target);
    let counter_kind = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    let resource = Register::new(4, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ActivatedCost,
        parameters: vec![player, source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::AddResource),
        ]),
        operations: {
            let mut operations =
                source_counter_amount(*counter, counter_kind, amount, Some(source)).to_vec();
            operations.extend(add_measured_resource(*color, player, resource, amount));
            operations.push(Operation::Return);
            operations
        },
    })
}

pub(super) fn lower_resolution_variable_mana(effect: &EffectSpec) -> Option<Program> {
    let crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
        choices,
        recipient: crate::ResourceRecipient::ActivatingPlayer,
        stored_kind: None,
        dynamic_count: Some(crate::ResolutionNumberExpression::ResolutionVariable { variable: 0 }),
        validation: false,
    }) = effect
    else {
        return None;
    };
    let (colors, _) = crate::ability_spec::uniform_mana_outputs(choices)?;
    let [color] = colors.as_slice() else {
        return None;
    };
    let player = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    let resource = Register::new(2, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::AddResource)]),
        operations: vec![
            Operation::ConstInt {
                out: resource,
                value: *color as i64,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![player, resource, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn lower_variable_source_counter_mana(effect: &EffectSpec) -> Option<Program> {
    let crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
        choices,
        recipient: crate::ResourceRecipient::ActivatingPlayer,
        stored_kind: None,
        dynamic_count: Some(crate::ResolutionNumberExpression::ActivationVariable { variable: 0 }),
        validation: false,
    }) = effect
    else {
        return None;
    };
    let (colors, fixed_amount) = crate::ability_spec::uniform_mana_outputs(choices)?;
    let [color] = colors.as_slice() else {
        return None;
    };
    (fixed_amount == 1).then_some(())?;
    let player = Register::new(0, ValueType::Player);
    let variable = Register::new(1, ValueType::Int);
    let resource = Register::new(2, ValueType::Int);
    let base = Register::new(3, ValueType::Int);
    let amount = Register::new(4, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, variable],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::AddResource)]),
        operations: vec![
            Operation::ConstInt {
                out: resource,
                value: *color as i64,
            },
            Operation::ConstInt {
                out: base,
                value: 1,
            },
            Operation::CheckedAdd {
                out: amount,
                left: base,
                right: variable,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![player, resource, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    matches!(effect, EffectSpec::ForcedLandManaTransfer).then(|| {
        let target = Register::new(0, ValueType::Target);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![target],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::TargetValidation,
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::ForceLandManaAbilitiesAndTransferPool),
            ]),
            operations: vec![
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                Operation::ApplyAction {
                    kind: ActionKind::ForceLandManaAbilitiesAndTransferPool,
                    inputs: vec![target],
                    continuation_slot: Some(0),
                    item_bound: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ],
        }
    })
}

/// Keep the damage proposal in the mana ability's ordered resolution program.
pub(super) fn lower_mana_damage(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        mana @ crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources { .. }),
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: crate::NumberExpr::Constant(amount),
            recipient: crate::EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !spec.activation.as_ref()?.mana_ability || *amount <= 0 {
        return None;
    }
    let mut program = crate::compiler_effects::lower_mana(mana, true)?;
    program.kind = ProgramKind::Resolution;
    let player = *program
        .parameters
        .iter()
        .find(|parameter| parameter.value_type == ValueType::Player)?;
    let next = program
        .operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::ConstInt { out, .. } => Some(out.index),
            _ => None,
        })
        .chain(program.parameters.iter().map(|parameter| parameter.index))
        .max()?
        .checked_add(1)?;
    let damage = Register::new(next, ValueType::Int);
    if program.operations.pop() != Some(Operation::Return) {
        return None;
    }
    program.operations.extend([
        Operation::ConstInt {
            out: damage,
            value: *amount,
        },
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Damage,
            inputs: vec![player, damage],
        },
        Operation::Return,
    ]);
    program
        .required_capabilities
        .insert(Capability::DamageProposal);
    Some(program)
}

/// The canonical integer operand the typed IR uses for a mana kind. The engine
/// decodes it with the matching `mana_kind` reader.
pub(crate) const fn mana_kind_tag(kind: crate::ManaKind) -> i64 {
    match kind {
        crate::ManaKind::White => 0,
        crate::ManaKind::Blue => 1,
        crate::ManaKind::Black => 2,
        crate::ManaKind::Red => 3,
        crate::ManaKind::Green => 4,
        crate::ManaKind::Colorless => 5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tap_mana_choice_decoder_preserves_choices_and_refuses_other_costs_or_effects() {
        for (text, expected) in [
            (
                "{T}: Add {B} or {R}.",
                Some(vec![crate::ManaKind::Black, crate::ManaKind::Red]),
            ),
            (
                "{T}: Add {G} or {W}.",
                Some(vec![crate::ManaKind::Green, crate::ManaKind::White]),
            ),
            ("{T}: Add {B}{B} or {R}{R}.", None),
            ("{T}: Add one mana of any color.", None),
            ("{T}: Add {C}.", None),
        ] {
            let ruleset = crate::default_ruleset().unwrap();
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000171",
                "name": "Generic Choice Source", "layout": "normal", "mana_cost": "{3}",
                "type_line": "Artifact", "oracle_text": text, "keywords": [],
            });
            let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset)
                .unwrap_or_else(|error| panic!("{text}: {error:?}"));
            let catalog = crate::compile_catalog(
                &ruleset,
                vec![compiled],
                None,
                crate::CatalogRulesTextPolicy::AllowSyntheticOverlay,
            )
            .unwrap()
            .catalog;
            let ability = &catalog.abilities[0];
            assert_eq!(
                crate::decode_activated_tap_mana_choice(&catalog, ability),
                expected,
                "{text}"
            );
            let any_color = crate::decode_activated_tap_mana_any_color(&catalog, ability).is_some();
            assert_eq!(
                any_color,
                text == "{T}: Add one mana of any color.",
                "{text}"
            );
            if any_color {
                let mut paid = ability.clone();
                paid.activation.as_mut().unwrap().mana_cost = Some(catalog.faces[0].mana_cost);
                assert!(crate::decode_activated_tap_mana_any_color(&catalog, &paid).is_none());
                let mut tracked = ability.clone();
                tracked.activation.as_mut().unwrap().tracking =
                    crate::ActivationTracking::OnceEachTurn;
                assert!(crate::decode_activated_tap_mana_any_color(&catalog, &tracked).is_none());
                let mut untapped = ability.clone();
                untapped.activation.as_mut().unwrap().taps_source = false;
                assert!(crate::decode_activated_tap_mana_any_color(&catalog, &untapped).is_none());
                let mut extra = ability.clone();
                extra.programs.cost = ability.programs.resolution;
                assert!(crate::decode_activated_tap_mana_any_color(&catalog, &extra).is_none());
            }
            if expected.is_some() {
                let mut paid = ability.clone();
                paid.activation.as_mut().unwrap().mana_cost = Some(catalog.faces[0].mana_cost);
                assert!(crate::decode_activated_tap_mana_choice(&catalog, &paid).is_none());
                let mut restricted = ability.clone();
                restricted.activation.as_mut().unwrap().tracking =
                    crate::ActivationTracking::OnceEachTurn;
                assert!(crate::decode_activated_tap_mana_choice(&catalog, &restricted).is_none());
                let mut untapped = ability.clone();
                untapped.activation.as_mut().unwrap().taps_source = false;
                assert!(crate::decode_activated_tap_mana_choice(&catalog, &untapped).is_none());
                let mut extra_program = ability.clone();
                extra_program.programs.cost = ability.programs.resolution;
                assert!(
                    crate::decode_activated_tap_mana_choice(&catalog, &extra_program).is_none()
                );
            }
        }
    }

    #[test]
    fn forced_land_mana_transfer_compiles_without_card_identity() {
        let source = r#"{"oracle_id":"0669172d-396b-4f5a-9703-129c5c849b55","name":"Generic Mana Transfer","layout":"normal","mana_cost":"{U}{U}","type_line":"Sorcery","oracle_text":"Target player activates a mana ability of each land they control. Then that player loses all unspent mana and you add the mana lost this way."}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("forced mana transfer");
        assert!(matches!(
            compiled.abilities[0].ast,
            AbilityAst::SpellEffects(ref spec)
                if spec.effects == [EffectSpec::ForcedLandManaTransfer]
        ));
        assert_eq!(compiled.abilities[0].spec.targets.len(), 1);
        assert_eq!(compiled.coverage.status, crate::CoverageStatus::Parsed);
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::ForceLandManaAbilitiesAndTransferPool,
                        item_bound: MAXIMUM_BOUNDED_ITEMS,
                        ..
                    }
                ))
        );
    }

    #[test]
    fn restricted_mana_compiles_without_card_identity() {
        super::somberwald_sage_tests::somberwald_sage_compiles_creature_only_restricted_mana();
        super::any_combination::tests::five_mana_any_combination_enumerates_every_color_distribution();
        super::any_combination::tests::combinations_are_bounded_before_enumeration_and_round_trip_other_quantities();
        super::next_untap::tests::choices_lower_through_existing_owners_and_round_trip();
        super::next_untap::tests::ordinary_mana_leaves_untap_unrestricted();
        tap_mana_choice_decoder_preserves_choices_and_refuses_other_costs_or_effects();
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000811","name":"Generic Foundry","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {C}{C}{C}. Spend this mana only to cast artifact spells.","produced_mana":["C"]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("restricted mana source");
        assert!(matches!(
            compiled.abilities[0].ast,
            AbilityAst::ActivatedEffects { ref activation, .. }
                if activation.mana_spend_restrictions
                    == [crate::ManaSpendRestrictionSpec::CastSpellWithPermanentType(
                        crate::PermanentType::Artifact,
                    )]
        ));
        assert_eq!(compiled.coverage.status, crate::CoverageStatus::Parsed);
        let source = r#"{"oracle_id":"06600efe-1718-4cc1-b1c0-59c82e2efd73","name":"Soldevi Machinist","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Human Wizard Artificer","power":"1","toughness":"1","oracle_text":"{T}: Add {C}{C}. Spend this mana only to activate abilities of artifacts.","produced_mana":["C"]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("artifact activation restriction");
        assert!(matches!(
            &compiled.abilities[0].ast,
            AbilityAst::ActivatedEffects { activation, .. }
                if activation.mana_spend_restrictions
                    == [crate::ManaSpendRestrictionSpec::ActivateAbilityOfPermanentType(
                        crate::PermanentType::Artifact,
                    )]
        ));
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000812","name":"Generic Painful Dual Land","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {C}.\n{T}: Add {G} or {W}. This land deals 1 damage to you.","produced_mana":["C","G","W"]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("finite color land mana");
        assert_eq!(compiled.abilities.len(), 2);
        assert!(matches!(
            &compiled.abilities[1].ast,
            AbilityAst::ActivatedEffects { activation, .. }
                if activation.mana_kind_choices == [ManaColor::Green, ManaColor::White]
        ));
        let program = &compiled.abilities[1].program;
        assert_eq!(program.kind, ProgramKind::Resolution);
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage,
                ..
            }
        )));
        assert!(matches!(&compiled.abilities[1].ast,
        AbilityAst::ActivatedEffects { effects, .. }
            if matches!(effects.as_slice(), [crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources { .. }), EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { kind: (),
                amount: crate::NumberExpr::Constant(1), recipient: crate::EffectRecipient::AbilityController,
            })])));
        super::controller_damage_tests::assert_foundation();
        creature_mana_ability_with_controller_damage_is_typed();
        pain_land_mana_choice_damage_round_trips_oracle_order();
    }

    fn pain_land_mana_choice_damage_round_trips_oracle_order() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (index, (first, second)) in [("R", "W"), ("W", "B"), ("B", "G"), ("U", "R"), ("G", "U")]
            .into_iter()
            .enumerate()
        {
            let oracle_text = format!(
                "{{T}}: Add {{C}}.\n{{T}}: Add {{{first}}} or {{{second}}}. This land deals 1 damage to you."
            );
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-00000000000{}", index + 1),
                "name": "Generic Dual-Color Pain Land",
                "layout": "normal",
                "type_line": "Land",
                "oracle_text": oracle_text,
                "produced_mana": ["C", first, second],
            });
            let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset)
                .expect("pain land compiles");
            assert_eq!(compiled.abilities.len(), 2);
            assert_eq!(
                compiled.abilities[1].mechanic_id,
                "mana.and_controller_damage"
            );
            assert!(matches!(
                compiled.abilities[1].spec.effects.as_slice(),
                [
                    crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources { .. }),
                    EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                        kind: (),
                        amount: crate::NumberExpr::Constant(1),
                        recipient: crate::EffectRecipient::AbilityController,
                    })
                ]
            ));
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled.clone()], &linked).expect("catalog");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .expect("rules text");
            assert_eq!(rendered, oracle_text);
        }
    }

    fn creature_mana_ability_with_controller_damage_is_typed() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000813","name":"Generic Shadow Elf","layout":"normal","mana_cost":"{G}","type_line":"Creature — Elf","oracle_text":"{T}: Add {B}. This creature deals 1 damage to you.","power":"1","toughness":"1"}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("creature mana ability");
        assert_eq!(compiled.coverage.status, crate::CoverageStatus::Parsed);
        let ability = compiled.abilities.first().expect("typed mana ability");
        assert_eq!(ability.mechanic_id, "mana.and_controller_damage");
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage,
                ..
            }
        )));
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [
                crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources { choices, .. }),
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { kind: (),
                    amount: crate::NumberExpr::Constant(1),
                    recipient: crate::EffectRecipient::AbilityController,
                })
            ] if choices == &vec![vec![ManaColor::Black]]
        ));
    }
}
