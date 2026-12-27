//! Decoders for a chosen division of damage and a captured-subject schedule.

use std::collections::BTreeMap;

use super::{
    ActionKind, NumberExpr, NumberVariable, Operation, ProgramDecoder, ProgramKind, ProposalKind,
    QueryKind, Register, RulesTextErrorKind, SelectorKind, ValueType,
};

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn target_controller_creature_even_division(
        &self,
    ) -> Result<(), RulesTextErrorKind> {
        let [ability, amount] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target-controller creature division parameters",
            ));
        };
        if ability.value_type != ValueType::Ability || amount.value_type != ValueType::Int {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target-controller creature division parameter types",
            ));
        }
        let group = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::Select {
                    out,
                    selector: SelectorKind::LegalTargetsInGroup,
                    inputs,
                    maximum: 1,
                } if inputs.first() == Some(ability) && inputs.len() == 2 => Some(*out),
                _ => None,
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "target-controller division target group",
            ))?;
        let creature_type = i64::from(crate::PermanentType::Creature.runtime_bit());
        let mut facts = TargetControllerDivisionFacts::default();
        inspect_target_controller_division(
            &self.program.operations,
            group,
            self.core.integers(),
            creature_type,
            &mut facts,
        );
        facts
            .complete()
            .then_some(())
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "target-controller creature division operations",
            ))
    }

    /// The divided damage amount and, when the clause also gives an opponent
    /// life, that amount.
    pub(in crate::rules_text) fn chosen_division_damage(
        &self,
    ) -> Result<(u32, NumberExpr, Option<NumberExpr>), RulesTextErrorKind> {
        let [ability, remainder @ ..] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "ability and optional X parameters",
            ));
        };
        if ability.value_type != ValueType::Ability
            || remainder.len() > 1
            || remainder
                .iter()
                .any(|parameter| parameter.value_type != ValueType::Int)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed ability and optional X parameters",
            ));
        }
        let (group_id, amount) = self.divided_amount(*ability)?;
        let life_gain = match find_proposal(&self.program.operations, ProposalKind::LifeChange) {
            Some([_, amount]) => Some(self.number_expression(*amount)?),
            Some(_) => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "divided-damage life gain operands",
                ));
            }
            None => None,
        };
        Ok((group_id, amount, life_gain))
    }

    /// The group and the total of the damage that the program divides among
    /// the targets of one group.
    fn divided_amount(&self, ability: Register) -> Result<(u32, NumberExpr), RulesTextErrorKind> {
        let (group, amount) = self.divided_group_amount(ability)?;
        if matches!(amount, NumberExpr::Constant(value) if crate::counted_division(value)) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "division of a counted number",
            ));
        }
        Ok((group, amount))
    }

    /// Whether the program divides all of a number that the announcement
    /// counts.
    pub(in crate::rules_text) fn divides_counted_total(&self) -> bool {
        self.program
            .parameters
            .first()
            .filter(|parameter| parameter.value_type == ValueType::Ability)
            .and_then(|ability| self.divided_group_amount(*ability).ok())
            .is_some_and(|(_, amount)| {
                amount == NumberExpr::Constant(crate::COUNTED_DIVISION_TOTAL)
            })
    }

    fn divided_group_amount(
        &self,
        ability: Register,
    ) -> Result<(u32, NumberExpr), RulesTextErrorKind> {
        let group = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::Select {
                    out,
                    selector: SelectorKind::LegalTargetsInGroup,
                    inputs,
                    maximum,
                } if *maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS
                    && inputs.first() == Some(&ability)
                    && inputs.len() == 2 =>
                {
                    Some(inputs[1])
                }
                _ => None,
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "selected divided-damage target group",
            ))?;
        let amount = find_divided_damage_amount(&self.program.operations, ability, group)
            .or_else(|| find_distributed_counter_total(&self.program.operations, group))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "divided-damage proposal",
            ))?;
        let group_id = self
            .core
            .integers()
            .get(&group)
            .copied()
            .and_then(|id| u32::try_from(id).ok())
            .filter(|id| *id > 0)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "divided-damage group id",
            ))?;
        Ok((group_id, self.number_expression(amount)?))
    }

    /// The total that the announcement of this program divides (rule 601.2d).
    /// The program can do more than divide: it is no rules text.
    pub(in crate::rules_text) fn announced_division_total(
        &self,
    ) -> Result<NumberExpr, RulesTextErrorKind> {
        let ability = self
            .program
            .parameters
            .first()
            .filter(|parameter| parameter.value_type == ValueType::Ability)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "ability parameter of a division",
            ))?;
        self.divided_amount(*ability).map(|(_, amount)| amount)
    }

    fn number_expression(&self, register: Register) -> Result<NumberExpr, RulesTextErrorKind> {
        if let Some(value) = self.core.integers().get(&register) {
            return Ok(NumberExpr::Constant(*value));
        }
        if self.program.parameters.contains(&register) {
            return Ok(NumberExpr::Variable(NumberVariable::ChosenX));
        }
        let operation = self.program.operations.iter().find(|operation| {
            matches!(
                operation,
                Operation::CheckedAdd { out, .. } if *out == register
            )
        });
        let Some(Operation::CheckedAdd { left, right, .. }) = operation else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "divided-damage numeric expression",
            ));
        };
        Ok(NumberExpr::Add(
            Box::new(self.number_expression(*left)?),
            Box::new(self.number_expression(*right)?),
        ))
    }

    /// Reads the boundary of a schedule that first captures the trigger's
    /// subject, so the armed payload can act on that object later.
    pub(in crate::rules_text) fn captured_subject_scheduled_boundary(
        &self,
    ) -> Result<vizier_rules::ScheduleBoundaryKind, RulesTextErrorKind> {
        let invalid = RulesTextErrorKind::InvalidProgramShape("captured subject schedule");
        let [subject, ability] = self.program.parameters.as_slice() else {
            return Err(invalid);
        };
        let [
            Operation::Capture {
                capture_tag,
                value: captured,
            },
            Operation::ConstScheduleBoundary { out, value },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(invalid);
        };
        let [capture] = self.program.captures.as_slice() else {
            return Err(invalid);
        };
        (self.program.kind == ProgramKind::TriggerResolution
            && subject.value_type == ValueType::Object
            && ability.value_type == ValueType::Ability
            && captured == subject
            && capture.tag == *capture_tag
            && capture.value_type == ValueType::Object
            && out.value_type == ValueType::ScheduleBoundary
            && inputs.as_slice() == [*ability, *out])
        .then_some(*value)
        .ok_or(invalid)
    }

    pub(in crate::rules_text) fn captured_subject_controller_scheduled_boundary(
        &self,
    ) -> Result<vizier_rules::ScheduleBoundaryKind, RulesTextErrorKind> {
        let invalid =
            RulesTextErrorKind::InvalidProgramShape("captured subject controller schedule");
        let [subject, ability] = self.program.parameters.as_slice() else {
            return Err(invalid);
        };
        let [
            Operation::Capture {
                capture_tag,
                value: captured,
            },
            Operation::ConstScheduleBoundary { out, value },
            Operation::ApplyAction {
                kind: ActionKind::ProgramForObjectControllerSchedule,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(invalid);
        };
        let [capture] = self.program.captures.as_slice() else {
            return Err(invalid);
        };
        (self.program.kind == ProgramKind::TriggerResolution
            && subject.value_type == ValueType::Object
            && ability.value_type == ValueType::Ability
            && captured == subject
            && capture.tag == *capture_tag
            && capture.value_type == ValueType::Object
            && out.value_type == ValueType::ScheduleBoundary
            && inputs.as_slice() == [*ability, *out, *subject])
        .then_some(*value)
        .ok_or(invalid)
    }
}

#[derive(Default)]
struct TargetControllerDivisionFacts(u8);

impl TargetControllerDivisionFacts {
    const CONTROLLER: u8 = 1;
    const CREATURES: u8 = 1 << 1;
    const CONTROLLED_CREATURES: u8 = 1 << 2;
    const CREATURE_COUNT: u8 = 1 << 3;
    const DIVISION: u8 = 1 << 4;
    const DAMAGE: u8 = 1 << 5;
    const REQUIRED: u8 = Self::CONTROLLER
        | Self::CREATURES
        | Self::CONTROLLED_CREATURES
        | Self::CREATURE_COUNT
        | Self::DIVISION
        | Self::DAMAGE;

    fn record(&mut self, fact: u8) {
        self.0 |= fact;
    }

    const fn complete(&self) -> bool {
        self.0 == Self::REQUIRED
    }
}

fn inspect_target_controller_division(
    operations: &[Operation],
    group: Register,
    integers: &BTreeMap<Register, i64>,
    creature_type: i64,
    facts: &mut TargetControllerDivisionFacts,
) {
    for operation in operations {
        match operation {
            Operation::Query {
                kind: QueryKind::TargetController,
                inputs,
                ..
            } if inputs.len() == 1 => facts.record(TargetControllerDivisionFacts::CONTROLLER),
            Operation::Select {
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs,
                ..
            } if inputs.len() == 2 && integers.get(&inputs[1]) == Some(&creature_type) => {
                facts.record(TargetControllerDivisionFacts::CREATURES);
            }
            Operation::Select {
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs,
                ..
            } if inputs.len() == 2 => {
                facts.record(TargetControllerDivisionFacts::CONTROLLED_CREATURES);
            }
            Operation::Query {
                kind: QueryKind::ObjectSetSize,
                inputs,
                ..
            } if inputs.len() == 1 => facts.record(TargetControllerDivisionFacts::CREATURE_COUNT),
            Operation::CheckedDivide {
                divisor,
                rounding: vizier_rules::IntegerDivisionRounding::Floor,
                ..
            } if *divisor != group => facts.record(TargetControllerDivisionFacts::DIVISION),
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            } if inputs.len() == 2 => facts.record(TargetControllerDivisionFacts::DAMAGE),
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                inspect_target_controller_division(
                    then_operations,
                    group,
                    integers,
                    creature_type,
                    facts,
                );
                inspect_target_controller_division(
                    else_operations,
                    group,
                    integers,
                    creature_type,
                    facts,
                );
            }
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                inspect_target_controller_division(
                    operations,
                    group,
                    integers,
                    creature_type,
                    facts,
                );
            }
            _ => {}
        }
    }
}

/// The total of the counters that the program distributes among the targets
/// of one group.
fn find_distributed_counter_total(operations: &[Operation], group: Register) -> Option<Register> {
    operations.iter().find_map(|operation| {
        if let Operation::ApplyAction {
            kind: ActionKind::DistributeCounters,
            inputs,
            ..
        } = operation
            && let [_, _, total, named] = inputs.as_slice()
            && *named == group
        {
            Some(*total)
        } else {
            None
        }
    })
}

fn find_divided_damage_amount(
    operations: &[Operation],
    ability: Register,
    group: Register,
) -> Option<Register> {
    for operation in operations {
        // The divided effect reads the share in the damage proposal or in a
        // query of its own.
        if let Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        }
        | Operation::Query {
            kind: QueryKind::AnnouncedShare,
            inputs,
            ..
        } = operation
            && inputs.len() == 4
            && inputs[1] == ability
            && inputs[2] == group
        {
            return inputs.last().copied();
        }
        match operation {
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                if let Some(found) = find_divided_damage_amount(then_operations, ability, group)
                    .or_else(|| find_divided_damage_amount(else_operations, ability, group))
                {
                    return Some(found);
                }
            }
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                if let Some(found) = find_divided_damage_amount(operations, ability, group) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_proposal(operations: &[Operation], expected: ProposalKind) -> Option<&[Register]> {
    for operation in operations {
        match operation {
            Operation::ProposeEvent { kind, inputs } if *kind == expected => {
                return Some(inputs.as_slice());
            }
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                if let Some(found) = find_proposal(then_operations, expected)
                    .or_else(|| find_proposal(else_operations, expected))
                {
                    return Some(found);
                }
            }
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                if let Some(found) = find_proposal(operations, expected) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}
