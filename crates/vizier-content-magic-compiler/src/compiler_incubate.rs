//! CR 701.53 and 111.10i: one transforming token definition in every context.
use crate::ability_spec::activated_effects;
use crate::{
    AbilityKind, AbilitySpec, EffectSpec, PermanentType, ResolutionNumberExpression, TokenSpec,
};
use vizier_rules::{ActionKind, Capability, Operation, Program, QueryKind, Register, ValueType};

pub(super) fn token() -> TokenSpec {
    let activation = crate::ability_spec::ordinary_activation(
        crate::ManaCostExpr {
            symbols: vec![crate::ManaSymbol::Generic(2)],
        },
        false,
    );
    let transform = activated_effects(
        activation,
        Vec::new(),
        vec![EffectSpec::Transform {
            recipient: crate::EffectRecipient::Source,
        }],
        None,
    );
    TokenSpec {
        mana_cost: None,
        entry_mode: crate::TokenEntryMode::Standard,
        transform_into: Some(Box::new(TokenSpec {
            mana_cost: None,
            entry_mode: crate::TokenEntryMode::Standard,
            transform_into: None,
            name: "Phyrexian Token".to_owned(),
            copy_target: false,
            colors: Vec::new(),
            supertypes: Vec::new(),
            permanent_types: vec![PermanentType::Artifact, PermanentType::Creature],
            subtypes: vec!["Phyrexian".to_owned()],
            power: 0,
            toughness: 0,
            loyalty: None,
            keywords: Vec::new(),
            abilities: Vec::new(),
            abilities_as_sentence: false,
            ability_identities: std::collections::BTreeMap::default(),
            self_reference_is_creature: false,
            copy_changes: Vec::new(),
            named_card: false,
            size_at_creation: [false; 2],
        })),
        name: "Incubator Token".to_owned(),
        copy_target: false,
        colors: Vec::new(),
        supertypes: Vec::new(),
        permanent_types: vec![PermanentType::Artifact],
        subtypes: vec!["Incubator".to_owned()],
        power: 0,
        toughness: 0,
        loyalty: None,
        keywords: Vec::new(),
        abilities: vec![transform],
        abilities_as_sentence: false,
        ability_identities: std::collections::BTreeMap::default(),
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
        named_card: false,
        size_at_creation: [false; 2],
    }
}

// Share the token and amount across ordered Incubate proposals.
pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if let [
        EffectSpec::Incubate {
            amount:
                ResolutionNumberExpression::SourceCharacteristicCount {
                    count: crate::CharacteristicCount::SourceControllerLands,
                },
            token: first,
        },
        EffectSpec::Incubate {
            amount:
                ResolutionNumberExpression::SourceCharacteristicCount {
                    count: crate::CharacteristicCount::SourceControllerLands,
                },
            token: second,
        },
    ] = spec.effects.as_slice()
        && spec.kind == AbilityKind::Spell
        && first == second
    {
        let mut program = crate::compiler_token::lower(&ResolutionNumberExpression::Constant(1));
        let [definition, controller] = program.parameters.as_slice() else {
            return None;
        };
        let (definition, controller) = (*definition, *controller);
        let source = Register::new(2, ValueType::Object);
        let selector = Register::new(3, ValueType::Int);
        let amount = Register::new(4, ValueType::Int);
        program.parameters.push(source);
        program.required_capabilities.extend([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::Incubate),
            Capability::CreateTokenProposal,
            Capability::CounterChangeProposal,
        ]);
        let action = Operation::ApplyAction {
            kind: ActionKind::Incubate,
            inputs: vec![definition, controller, amount],
            continuation_slot: None,
            item_bound: 1,
        };
        program.operations = vec![
            Operation::ConstInt {
                out: selector,
                value: crate::CharacteristicCount::SourceControllerLands.runtime_tag(),
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectCharacteristicCount,
                inputs: vec![source, selector],
            },
            action.clone(),
            action,
            Operation::Return,
        ];
        return Some(program);
    }
    if !spec
        .effects
        .iter()
        .any(|effect| matches!(effect, EffectSpec::Incubate { .. }))
    {
        return None;
    }
    let (mut program, incubation) = if matches!(
        spec.effects.first(),
        Some(EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(_)))
    ) {
        let mut primary = spec.clone();
        primary.effects.truncate(1);
        (crate::compiler::lower_spec(&primary), &spec.effects[1..])
    } else {
        (
            crate::compiler_token::lower(&ResolutionNumberExpression::Constant(1)),
            spec.effects.as_slice(),
        )
    };
    if incubation.is_empty()
        || !incubation
            .iter()
            .all(|effect| matches!(effect, EffectSpec::Incubate { .. }))
    {
        return None;
    }
    // Zone movement reserves registers through 10; ordinary creation starts fresh.
    let move_first = matches!(
        spec.effects.first(),
        Some(EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(_)))
    );
    let (definition, controller, amount) = if move_first {
        let [target, controller, ability] = program.parameters.as_slice() else {
            return None;
        };
        if target.value_type != ValueType::Target
            || ability.value_type != ValueType::Ability
            || controller.value_type != ValueType::Player
        {
            return None;
        }
        (
            Register::new(11, ValueType::Definition),
            *controller,
            Register::new(12, ValueType::Int),
        )
    } else {
        program.operations.clear();
        (
            program.parameters[0],
            program.parameters[1],
            Register::new(2, ValueType::Int),
        )
    };
    if move_first {
        program.parameters.push(definition);
        program.operations.pop();
    }
    program.required_capabilities.extend([
        Capability::CoreAction(ActionKind::Incubate),
        Capability::CreateTokenProposal,
        Capability::CounterChangeProposal,
    ]);
    let first = incubation.first()?;
    let EffectSpec::Incubate { amount: basis, .. } = first else {
        return None;
    };
    if matches!(basis, ResolutionNumberExpression::Constant(_)) {
        for (index, effect) in incubation.iter().enumerate() {
            let resolved = Register::new(
                amount.index.checked_add(u16::try_from(index).ok()?)?,
                ValueType::Int,
            );
            let EffectSpec::Incubate {
                amount: ResolutionNumberExpression::Constant(value),
                ..
            } = effect
            else {
                return None;
            };
            program.operations.push(Operation::ConstInt {
                out: resolved,
                value: *value,
            });
            program
                .operations
                .push(incubate_action(definition, controller, resolved));
        }
    } else {
        if move_first || incubation.iter().any(|effect| effect != first) {
            return None;
        }
        emit_dynamic_amount(&mut program, amount, basis)?;
        program.operations.extend(
            incubation
                .iter()
                .map(|_| incubate_action(definition, controller, amount)),
        );
    }
    program.operations.push(Operation::Return);
    program.kind = if spec.kind == AbilityKind::Triggered {
        vizier_rules::ProgramKind::TriggerResolution
    } else {
        vizier_rules::ProgramKind::Resolution
    };
    Some(program)
}

fn emit_dynamic_amount(
    program: &mut Program,
    amount: Register,
    basis: &ResolutionNumberExpression,
) -> Option<()> {
    let source = Register::new(3, ValueType::Object);
    let (kind, inputs) = match basis {
        ResolutionNumberExpression::SourcePower => (QueryKind::ObjectPower, vec![source]),
        ResolutionNumberExpression::SourceCharacteristicCount { count } => {
            let selector = Register::new(4, ValueType::Int);
            program.operations.push(Operation::ConstInt {
                out: selector,
                value: count.runtime_tag(),
            });
            (QueryKind::ObjectCharacteristicCount, vec![source, selector])
        }
        _ => return None,
    };
    program.parameters.push(source);
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations.push(Operation::Query {
        out: amount,
        kind,
        inputs,
    });
    Some(())
}

fn incubate_action(definition: Register, controller: Register, amount: Register) -> Operation {
    Operation::ApplyAction {
        kind: ActionKind::Incubate,
        inputs: vec![definition, controller, amount],
        continuation_slot: None,
        item_bound: 1,
    }
}

#[cfg(test)]
#[path = "compiler_incubate_tests.rs"]
pub(crate) mod tests;
