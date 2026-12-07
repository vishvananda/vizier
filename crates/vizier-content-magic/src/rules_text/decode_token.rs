use vizier_rules::{Operation, ProposalKind, QueryKind, Register, ValueType};

use super::{ProgramDecoder, RulesTextErrorKind};

impl ProgramDecoder<'_> {
    pub(crate) fn create_token_count(
        &self,
    ) -> Result<crate::ResolutionNumberExpression, RulesTextErrorKind> {
        let count = self.create_token_count_register()?;
        if let Ok(value) = self.integer(count) {
            return Ok(crate::ResolutionNumberExpression::Constant(value));
        }
        if self.program.operations.iter().any(|operation| matches!(operation,
            Operation::Query { out, kind: QueryKind::OpponentsDamageThisTurn, inputs }
                if *out == count && inputs.len() == 1 && self.program.parameters.contains(&inputs[0])
                    && inputs[0].value_type == ValueType::Player)) {
            return Ok(crate::ResolutionNumberExpression::OpponentsDamageThisTurn);
        }
        for operation in &self.program.operations {
            if let Operation::Query {
                out,
                kind: QueryKind::ControllerDevotion,
                inputs,
            } = operation
                && *out == count
                && let [controller, selector] = inputs.as_slice()
                && self.program.parameters.contains(controller)
                && controller.value_type == ValueType::Player
            {
                let color = u8::try_from(self.integer(*selector)?)
                    .ok()
                    .and_then(crate::ManaColor::from_runtime_bit)
                    .ok_or(RulesTextErrorKind::InvalidProgramShape("devotion color"))?;
                return Ok(crate::ResolutionNumberExpression::ControllerDevotion { color });
            }
        }
        let objects = self
            .program
            .parameters
            .iter()
            .filter(|parameter| parameter.value_type == ValueType::Object)
            .copied()
            .collect::<Vec<_>>();
        for (object_index, object) in objects.iter().copied().enumerate() {
            for operation in &self.program.operations {
                if let Operation::Query {
                    out,
                    kind: QueryKind::EmergeSacrificeToughness,
                    inputs,
                } = operation
                    && *out == count
                    && let [source, fallback] = inputs.as_slice()
                    && *source == object
                {
                    return Ok(
                        crate::ResolutionNumberExpression::EmergeSacrificeToughness {
                            object_index: u16::try_from(object_index).map_err(|_| {
                                RulesTextErrorKind::InvalidProgramShape("emerge source index")
                            })?,
                            otherwise: self.integer(*fallback)?,
                        },
                    );
                }
            }
            if self.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        out,
                        kind: QueryKind::ObjectManaValue,
                        inputs,
                    } if *out == count && inputs.as_slice() == [object]
                )
            }) {
                return Ok(crate::ResolutionNumberExpression::ObjectManaValue {
                    object_index: u16::try_from(object_index).map_err(|_| {
                        RulesTextErrorKind::InvalidProgramShape("bounded token object index")
                    })?,
                });
            }
            if object_index == 0
                && self.program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        Operation::Query {
                            out,
                            kind: QueryKind::ObjectPower,
                            inputs,
                        } if *out == count && inputs.as_slice() == [object]
                    )
                })
            {
                return Ok(crate::ResolutionNumberExpression::SourcePower);
            }
        }
        Err(RulesTextErrorKind::InvalidProgramShape(
            "constant or object-mana-value token quantity",
        ))
    }

    pub(crate) fn creates_announced_x_tokens(&self) -> bool {
        let [definition, player, count] = self.program.parameters.as_slice() else {
            return false;
        };
        self.program.captures.is_empty()
            && self.program.kind == vizier_rules::ProgramKind::Resolution
            && (definition.value_type, player.value_type, count.value_type)
                == (ValueType::Definition, ValueType::Player, ValueType::Int)
            && matches!(
                self.program.operations.as_slice(),
                [Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs }, Operation::Return]
                    if inputs.as_slice() == [*definition, *player, *count]
            )
    }

    pub(crate) fn create_token_quantity(
        &self,
        variable: u16,
    ) -> Result<crate::ResolutionNumberExpression, RulesTextErrorKind> {
        let count = self.create_token_count_register()?;
        self.resolution_quantity(count, Some(variable))
    }

    fn token_creation_inputs(&self) -> Result<&[Register], RulesTextErrorKind> {
        if let Some(inputs) = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreationBatchWithDelayedEffect,
                    inputs,
                    ..
                } => Some(inputs),
                _ => None,
            })
        {
            return inputs
                .get(..3)
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "token batch operands",
                ));
        }
        self.proposal(ProposalKind::CreateToken)
    }

    fn create_token_count_register(&self) -> Result<Register, RulesTextErrorKind> {
        let inputs = self.token_creation_inputs()?;
        let (definition, player, count) = match inputs {
            [definition, player, count] => (definition, player, count),
            [definition, player, count, tapped] if self.boolean(*tapped)? => {
                (definition, player, count)
            }
            _ => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "ordinary or tapped token proposal",
                ));
            }
        };

        if definition.value_type != ValueType::Definition
            || player.value_type != ValueType::Player
            || !self.program.parameters.contains(definition)
            || !self.program.parameters.contains(player)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed token parameters",
            ));
        }
        Ok(*count)
    }
}

impl ProgramDecoder<'_> {
    pub(crate) fn creates_tapped_token(&self) -> Result<bool, RulesTextErrorKind> {
        match self.token_creation_inputs()? {
            [_, _, _] => Ok(false),
            [_, _, _, tapped] => self.boolean(*tapped),
            _ => Err(RulesTextErrorKind::InvalidProgramShape(
                "ordinary or tapped token proposal",
            )),
        }
    }
}
