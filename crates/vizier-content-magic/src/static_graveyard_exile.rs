//! Decoding of the `EmitGraveyardExile` contribution: an object that would be
//! put into a graveyard is exiled instead (rules 614.1a and 614.12a).

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{ObjectPredicate, Operation, Program, ProgramKind};

use crate::{DamageRuleInput, StaticRestriction, StaticRestrictionError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticGraveyardExile {
    /// The objects that are exiled; none accepts every object.
    pub predicate: Option<ObjectPredicate>,
    /// What each input of the predicate names, by position.
    pub inputs: Vec<DamageRuleInput>,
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
            && self.inputs.get(usize::from(*input)) == Some(&DamageRuleInput::Source)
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
        named_inputs(program, constants, inputs)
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
    inputs: &[vizier_rules::Register],
) -> Option<Vec<DamageRuleInput>> {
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
                .map(|(_, value)| value.clone())
        })
        .collect()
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
