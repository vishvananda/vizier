impl ProgramDecoder<'_> {
    pub(super) fn conditional_source_counter_change(
        &self,
    ) -> Result<crate::CounterKind, RulesTextErrorKind> {
        let [source, controller] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "conditional source counter and controller parameters",
            ));
        };
        if source.value_type != ValueType::Target
            || controller.value_type != ValueType::Player
            || self.program.kind != ProgramKind::TriggerResolution
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "conditional source counter program",
            ));
        }
        let [
            Operation::Query {
                out: condition,
                kind: QueryKind::ObjectBlockedOrWasBlockedSinceLastUpkeep,
                inputs,
            },
            Operation::ConstInt {
                out: counter_register,
                ..
            },
            Operation::ConstInt {
                out: added,
                value: 1,
            },
            Operation::ConstInt {
                out: removed,
                value: -1,
            },
            Operation::If {
                condition: branch_condition,
                then_operations,
                else_operations,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "conditional source counter operations",
            ));
        };
        if inputs.as_slice() != [*source, *controller] || condition != branch_condition {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "conditional source counter query",
            ));
        }
        let counter = crate::CounterKind::from_runtime_tag(self.integer(*counter_register)?)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "conditional source counter kind",
            ))?;
        if !counter_change_branch(then_operations, *source, *counter_register, *added)
            || !counter_change_branch(else_operations, *source, *counter_register, *removed)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "conditional source counter branches",
            ));
        }
        Ok(counter)
    }
}

fn counter_change_branch(
    operations: &[Operation],
    source: Register,
    counter: Register,
    amount: Register,
) -> bool {
    matches!(
        operations,
        [Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        }] if inputs.as_slice() == [source, counter, amount]
    )
}

impl ProgramDecoder<'_> {
    pub(super) fn single_added_source_counter(&self) -> Option<crate::CounterKind> {
        let [source] = self.program.parameters.as_slice() else {
            return None;
        };
        let [
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ConstInt {
                out: counter,
                value: counter_tag,
            },
            proposal,
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return None;
        };
        if self.program.kind != ProgramKind::TriggerResolution
            || source.value_type != ValueType::Target
            || !self.program.captures.is_empty()
            || !counter_change_branch(std::slice::from_ref(proposal), *source, *counter, *amount)
        {
            return None;
        }
        crate::CounterKind::from_runtime_tag(*counter_tag)
    }

    pub(super) fn counter_change_impl(&self) -> Result<DecodedCounterChange, RulesTextErrorKind> {
        let [target, counter, amount_register] =
            self.unique_proposal(ProposalKind::CounterChange)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "counter target, kind, and amount",
            ));
        };
        let counter = crate::CounterKind::from_runtime_tag(self.integer(*counter)?).ok_or(
            RulesTextErrorKind::InvalidProgramShape("registered counter kind"),
        )?;
        let amount = self.number(*amount_register).ok();
        let target_mana_value = amount.is_none()
            && self
                .program
                .operations
                .iter()
                .filter(|operation| {
                    matches!(
                        operation,
                        Operation::Query {
                            out,
                            kind: QueryKind::TargetManaValue,
                            inputs,
                        } if out == amount_register && inputs.as_slice() == [*target]
                    )
                })
                .count()
                == 1;
        let maximum_total = if amount.is_none()
            && self.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::ObjectCounterCount,
                        ..
                    }
                )
            }) {
            self.core
                .integers()
                .values()
                .copied()
                .filter(|value| *value > 1 && *value != counter.runtime_tag())
                .max()
        } else {
            None
        };
        let history_count = amount.is_none()
            && self.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::CreaturesDiedThisTurn,
                        ..
                    }
                )
            });
        if amount.is_none() && maximum_total.is_none() && !history_count && !target_mana_value {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "constant, variable, or bounded counter change",
            ));
        }
        Ok(DecodedCounterChange {
            counter,
            amount,
            maximum_total,
            history_count,
            target_mana_value,
        })
    }
}
