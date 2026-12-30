//! Decoding of the `EmitGraveyardExile` contribution: an object that would be
//! put into a graveyard is exiled instead (rules 614.1a and 614.12a).

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{
    ObjectPredicate, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

use crate::{DamageRuleInput, StaticRestriction, StaticRestrictionError};

/// What one input of a graveyard replacement predicate names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraveyardExileInput {
    Controller,
    Source,
    Subtype(String),
    /// The object currently attached to the rule's source.
    AttachedObject,
}

impl From<DamageRuleInput> for GraveyardExileInput {
    fn from(input: DamageRuleInput) -> Self {
        match input {
            DamageRuleInput::Controller => Self::Controller,
            DamageRuleInput::Source => Self::Source,
            DamageRuleInput::Subtype(value) => Self::Subtype(value),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticGraveyardExile {
    /// The objects that are exiled; none accepts every object.
    pub predicate: Option<ObjectPredicate>,
    /// What each input of the predicate names, by position.
    pub inputs: Vec<GraveyardExileInput>,
    pub cards_only: bool,
    pub from_battlefield: bool,
    /// The counters that the object has as it arrives in exile.
    pub counters: Option<(vizier_rules::CounterKind, u8)>,
}

impl StaticGraveyardExile {
    /// The rule names only its own object and applies from every zone, so
    /// the object reads it wherever it is.
    #[must_use]
    pub fn of_source_anywhere(&self) -> bool {
        let Some(ObjectPredicate::SameObject(input)) = &self.predicate else {
            return false;
        };
        !self.from_battlefield
            && self.inputs.get(usize::from(*input)) == Some(&GraveyardExileInput::Source)
    }
}

/// The static graveyard replacement that a program states. `None` is a program
/// without this operation. An error is a malformed program with it.
pub(crate) fn restriction(
    program: &Program,
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        constants @ ..,
        Operation::EmitGraveyardExile {
            predicate,
            inputs,
            cards_only,
            from_battlefield,
            counters,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    Some(
        named_inputs(
            program,
            constants,
            inputs,
            predicate.as_ref(),
            *from_battlefield,
        )
        .filter(|_| {
            predicate
                .as_ref()
                .is_none_or(|predicate| answered(predicate, *from_battlefield))
        })
        .map(|inputs| {
            StaticRestriction::GraveyardExile(Box::new(StaticGraveyardExile {
                predicate: predicate.clone(),
                inputs,
                cards_only: *cards_only,
                from_battlefield: *from_battlefield,
                counters: *counters,
            }))
        })
        .ok_or(StaticRestrictionError),
    )
}

/// What the inputs name. Each register that the program binds is one input.
fn named_inputs(
    program: &Program,
    constants: &[Operation],
    inputs: &[Register],
    predicate: Option<&ObjectPredicate>,
    from_battlefield: bool,
) -> Option<Vec<GraveyardExileInput>> {
    if constants
        .iter()
        .any(|op| matches!(op, Operation::Query { .. }))
    {
        if program.required_capabilities != [vizier_rules::Capability::StateQuery].into() {
            return None;
        }
        return attached_inputs(program, constants, inputs, predicate?, from_battlefield);
    }
    if !program.required_capabilities.is_empty() {
        return None;
    }
    let bound = crate::static_damage_rule::bound_inputs(program, constants)?;
    if program.kind != ProgramKind::ContinuousContribution || bound.len() != inputs.len() {
        return None;
    }
    inputs
        .iter()
        .map(|register| {
            bound
                .iter()
                .find(|(candidate, _)| candidate == register)
                .map(|(_, value)| GraveyardExileInput::from(value.clone()))
        })
        .collect()
}

/// Decode one query of the source's current attachment and its dependencies.
fn attached_inputs(
    program: &Program,
    operations: &[Operation],
    inputs: &[Register],
    predicate: &ObjectPredicate,
    from_battlefield: bool,
) -> Option<Vec<GraveyardExileInput>> {
    if program.kind != ProgramKind::ContinuousContribution || !from_battlefield {
        return None;
    }
    let mut constants = Vec::new();
    let mut query = None;
    for operation in operations {
        if let Operation::Query {
            out,
            kind: QueryKind::AttachedObject,
            inputs,
        } = operation
        {
            if query.replace((*out, inputs.as_slice())).is_some() {
                return None;
            }
        } else {
            constants.push(operation.clone());
        }
    }
    let (attached, query_inputs) = query?;
    let bound = crate::static_damage_rule::bound_inputs(program, &constants)?;
    let source = bound
        .iter()
        .find(|(_, input)| *input == DamageRuleInput::Source)?
        .0;
    if query_inputs != [source] || attached.value_type != ValueType::Object {
        return None;
    }
    // All definitions have distinct register slots; the source is read by the query.
    if bound.iter().enumerate().any(|(i, (register, _))| {
        register.index == attached.index
            || bound[..i]
                .iter()
                .any(|(previous, _)| previous.index == register.index)
    }) || bound
        .iter()
        .any(|(register, _)| *register != source && !inputs.contains(register))
        || inputs
            .iter()
            .enumerate()
            .any(|(i, register)| inputs[..i].contains(register))
    {
        return None;
    }
    let named: Vec<_> = inputs
        .iter()
        .map(|register| {
            if *register == attached {
                Some(GraveyardExileInput::AttachedObject)
            } else {
                bound
                    .iter()
                    .find(|(candidate, _)| candidate == register)
                    .map(|(_, input)| GraveyardExileInput::from(input.clone()))
            }
        })
        .collect::<Option<_>>()?;
    let attached_index = inputs.iter().position(|register| *register == attached)?;
    let mut used = vec![false; inputs.len()];
    let mut valid = true;
    predicate.visit(&mut |node| {
        for (index, value_type) in node.inputs() {
            let index = usize::from(index);
            if inputs
                .get(index)
                .is_none_or(|register| register.value_type != value_type)
            {
                valid = false;
            } else {
                used[index] = true;
            }
            if index == attached_index && !matches!(node, ObjectPredicate::DamagedThisTurnBy(_)) {
                valid = false;
            }
        }
        if let ObjectPredicate::Not(child) = node {
            child.visit(&mut |descendant| {
                if descendant
                    .inputs()
                    .any(|(index, _)| usize::from(index) == attached_index)
                {
                    valid = false;
                }
            });
        }
    });
    if !valid
        || used.iter().any(|used| !used)
        || !requires_attached_damage(predicate, attached_index)
    {
        return None;
    }
    Some(named)
}

/// Every accepting path must require positive damage by the attached object.
fn requires_attached_damage(predicate: &ObjectPredicate, attached: usize) -> bool {
    if let ObjectPredicate::All(members) = predicate {
        return members
            .iter()
            .any(|member| requires_attached_damage(member, attached));
    }
    if let ObjectPredicate::Any(members) = predicate {
        return !members.is_empty()
            && members
                .iter()
                .all(|member| requires_attached_damage(member, attached));
    }
    matches!(predicate, ObjectPredicate::DamagedThisTurnBy(index) if usize::from(*index) == attached)
}

/// Whether the zone change can answer each atom about the moving object. A
/// card outside the battlefield and the stack has no controller.
fn answered(predicate: &ObjectPredicate, from_battlefield: bool) -> bool {
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => members
            .iter()
            .all(|member| answered(member, from_battlefield)),
        ObjectPredicate::Not(member) => answered(member, from_battlefield),
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Token => true,
        ObjectPredicate::Supertype(tag) => crate::Supertype::from_runtime_tag(*tag).is_some(),
        ObjectPredicate::Keyword(tag) => crate::GrantedKeyword::from_runtime_tag(*tag).is_some(),
        ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_) => from_battlefield,
        ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_)
        | ObjectPredicate::State(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. } => false,
    }
}
