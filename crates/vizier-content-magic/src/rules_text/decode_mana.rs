use vizier_rules::{
    ActionKind, DecisionKind, Operation, ProgramKind, ProposalKind, QueryKind, RegionKind,
    SelectorKind, ValueType,
};

use crate::ManaKind;

use super::{DecodedMana, ProgramDecoder, RulesTextErrorKind, decode_mana_kind};

/// Identify an activation whose production depends on a set of lands.
#[must_use]
pub fn land_mana_scope(program: &vizier_rules::Program) -> Option<vizier_rules::LandManaScope> {
    let [player, resource] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ConstInt {
            out: validation,
            value: scope,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddValidatedResource,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::ActivatedCost
        && program.captures.is_empty()
        && player.value_type == ValueType::Player
        && resource.value_type == ValueType::Int
        && inputs.as_slice() == [*player, *resource, *amount, *validation])
    .then(|| vizier_rules::LandManaScope::from_operand(*scope))
    .flatten()
}

impl ProgramDecoder<'_> {
    /// The two mana kinds an "add X mana in any combination" resolution
    /// divides between, in program order. The first kind takes the chosen
    /// amount and the second takes the remainder of the object's mana value.
    pub(crate) fn mana_value_in_any_combination(
        &self,
    ) -> Result<(ManaKind, ManaKind), RulesTextErrorKind> {
        let [controller, object, chosen_amount] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "combination mana recipient and sacrificed object parameters",
            ));
        };
        let [
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectManaValue,
                inputs: query_inputs,
            },
            Operation::ConstInt {
                out: first_resource,
                value: first_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: first_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::CheckedSubtract {
                out: remainder,
                left,
                right,
            },
            Operation::ConstInt {
                out: second_resource,
                value: second_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: second_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "combination mana resolution program",
            ));
        };
        if self.program.kind != ProgramKind::Resolution
            || !self.program.captures.is_empty()
            || controller.value_type != ValueType::Player
            || object.value_type != ValueType::Object
            || chosen_amount.value_type != ValueType::Int
            || query_inputs.as_slice() != [*object]
            || *first_inputs != [*controller, *first_resource, *chosen_amount]
            || *left != *amount
            || *right != *chosen_amount
            || *second_inputs != [*controller, *second_resource, *remainder]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "combination mana resolution operands",
            ));
        }
        let first = decode_mana_kind(*first_value)?;
        let second = decode_mana_kind(*second_value)?;
        if first == second || first == ManaKind::Colorless || second == ManaKind::Colorless {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "two distinct colors in a combination mana resolution",
            ));
        }
        Ok((first, second))
    }

    pub(in crate::rules_text) fn chosen_color_from_first_object_mana_value(
        &self,
    ) -> Result<u32, RulesTextErrorKind> {
        let invalid = || RulesTextErrorKind::InvalidProgramShape("adjusted mana of a chosen color");
        let [controller, object] = self.program.parameters.as_slice() else {
            return Err(invalid());
        };
        let [
            Operation::Query {
                out: mana_value,
                kind: QueryKind::ObjectManaValue,
                inputs,
            },
            Operation::ConstInt { out: extra, value },
            Operation::CheckedAdd {
                out: amount,
                left,
                right,
            },
            Operation::Select {
                out: options,
                selector: SelectorKind::ColorOptions,
                inputs: option_inputs,
                maximum: 5,
            },
            Operation::Choose {
                out: color,
                player,
                options: offered,
                kind: DecisionKind::Color,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::ProduceColoredMana,
                inputs: mana,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(invalid());
        };
        if self.program.kind != ProgramKind::Resolution
            || !self.program.captures.is_empty()
            || controller.value_type != ValueType::Player
            || object.value_type != ValueType::Object
            || inputs.as_slice() != [*object]
            || left != mana_value
            || right != extra
            || !option_inputs.is_empty()
            || player != controller
            || offered != options
            || mana.as_slice() != [*controller, *color, *amount]
        {
            return Err(invalid());
        }
        u32::try_from(*value).map_err(|_| invalid())
    }

    fn mana_from_object_mana_value(&self) -> Result<(ManaKind, u16, u32), RulesTextErrorKind> {
        let mut players = self
            .program
            .parameters
            .iter()
            .filter(|parameter| parameter.value_type == ValueType::Player);
        let controller = players
            .next()
            .copied()
            .filter(|_| players.next().is_none())
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "one mana recipient parameter",
            ))?;
        let objects = self
            .program
            .parameters
            .iter()
            .filter(|parameter| parameter.value_type == ValueType::Object)
            .copied()
            .collect::<Vec<_>>();
        if objects.is_empty() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "sacrificed object parameter",
            ));
        }
        let (object_index, mana_value) = self
            .program
            .operations
            .iter()
            .find_map(|operation| {
                if let Operation::Query {
                    out,
                    kind: QueryKind::ObjectManaValue,
                    inputs,
                } = operation
                    && let [object] = inputs.as_slice()
                    && let Some(index) = objects.iter().position(|parameter| parameter == object)
                {
                    return Some((index, *out));
                }
                None
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "chosen-object mana-value query",
            ))?;
        let [recipient, kind, amount] = self.unique_action(ActionKind::AddResource)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana-value resource action",
            ));
        };
        if *recipient != controller {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "ability controller receives object-mana-value resource",
            ));
        }
        let additional = if *amount == mana_value {
            0
        } else {
            let mut additions = self.program.operations.iter().filter_map(|operation| {
                if let Operation::CheckedAdd { out, left, right } = operation
                    && *out == *amount
                    && (*left == mana_value || *right == mana_value)
                {
                    return Some(if *left == mana_value { *right } else { *left });
                }
                None
            });
            let additional = additions
                .next()
                .filter(|_| additions.next().is_none())
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "one mana-value adjustment",
                ))?;
            u32::try_from(self.integer(additional)?).map_err(|_| {
                RulesTextErrorKind::InvalidProgramShape("nonnegative mana-value adjustment")
            })?
        };
        Ok((
            decode_mana_kind(self.integer(*kind)?)?,
            u16::try_from(object_index).map_err(|_| {
                RulesTextErrorKind::InvalidProgramShape("bounded chosen-object index")
            })?,
            additional,
        ))
    }

    pub(crate) fn mana_equal_to_object_mana_value(&self) -> Result<ManaKind, RulesTextErrorKind> {
        let (kind, object_index, additional) = self.mana_from_object_mana_value()?;
        (object_index == 0 && additional == 0)
            .then_some(kind)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "unadjusted first-object mana value",
            ))
    }

    pub(crate) fn add_resource(&self) -> Result<DecodedMana, RulesTextErrorKind> {
        if !matches!(
            self.program.kind,
            ProgramKind::ActivatedCost | ProgramKind::Resolution | ProgramKind::TriggerResolution
        ) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana action program kind",
            ));
        }
        let has_controller_damage = self.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    ..
                }
            )
        });
        if has_controller_damage {
            self.mana_controller_damage()?;
            return self
                .validated_resource_mana_unique()
                .or_else(|_| self.decoded_mana(self.unique_action(ActionKind::AddResource)?));
        }
        if self.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::RestrictObjectUntap,
                    ..
                }
            )
        }) {
            if !crate::mana_next_untap::valid(self.program) {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "source mana next untap restriction",
                ));
            }
            return self.composed_add_resource();
        }
        self.validated_resource_mana()
            .or_else(|_| self.decoded_mana(self.action(ActionKind::AddResource)?))
    }

    pub(crate) fn composed_add_resource(&self) -> Result<DecodedMana, RulesTextErrorKind> {
        if !matches!(
            self.program.kind,
            ProgramKind::ActivatedCost | ProgramKind::Resolution | ProgramKind::TriggerResolution
        ) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana action program kind",
            ));
        }
        self.validated_resource_mana_unique()
            .or_else(|_| self.decoded_mana(self.unique_action(ActionKind::AddResource)?))
    }

    fn validated_resource_mana(&self) -> Result<DecodedMana, RulesTextErrorKind> {
        let [player, resource, amount, validation] =
            self.action(ActionKind::AddValidatedResource)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "validated resource operands",
            ));
        };
        if self.integer(*validation)? != vizier_rules::RESOURCE_VALIDATION_NONE {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "unconditional resource validation",
            ));
        }
        self.decoded_mana(&[*player, *resource, *amount])
    }

    fn validated_resource_mana_unique(&self) -> Result<DecodedMana, RulesTextErrorKind> {
        let [player, resource, amount, validation] =
            self.unique_action(ActionKind::AddValidatedResource)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "validated resource operands",
            ));
        };
        if self.integer(*validation)? != vizier_rules::RESOURCE_VALIDATION_NONE {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "unconditional resource validation",
            ));
        }
        self.decoded_mana(&[*player, *resource, *amount])
    }

    /// Every mana addition in a selected combination mode, in program order.
    pub(crate) fn added_mana(&self) -> Result<Vec<DecodedMana>, RulesTextErrorKind> {
        if !matches!(
            self.program.kind,
            ProgramKind::ActivatedCost | ProgramKind::Resolution | ProgramKind::TriggerResolution
        ) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana action program kind",
            ));
        }
        let mut additions = Vec::new();
        for operation in &self.program.operations {
            match operation {
                Operation::ApplyAction {
                    kind: ActionKind::AddResource,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                } => additions.push(self.decoded_mana(inputs)?),
                Operation::ConstInt { .. } | Operation::Return => {}
                _ => {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "mana additions only",
                    ));
                }
            }
        }
        (!additions.is_empty())
            .then_some(additions)
            .ok_or(RulesTextErrorKind::InvalidProgramShape("added mana"))
    }

    fn decoded_mana(
        &self,
        inputs: &[vizier_rules::Register],
    ) -> Result<DecodedMana, RulesTextErrorKind> {
        let [player, kind, amount] = inputs else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "add-resource player, kind, and amount inputs",
            ));
        };
        if !self.program.parameters.contains(player) || player.value_type != ValueType::Player {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana recipient parameter",
            ));
        }
        let amount = self.integer(*amount)?;
        let kind = self
            .core
            .integers()
            .get(kind)
            .copied()
            .map(decode_mana_kind)
            .transpose()?;
        Ok(DecodedMana { kind, amount })
    }

    pub(crate) fn mana_controller_damage(&self) -> Result<crate::NumberExpr, RulesTextErrorKind> {
        let mut mana = None;
        let mut damage = None;
        for operation in &self.program.operations {
            match operation {
                Operation::ConstInt { .. } | Operation::Return => {}
                Operation::ApplyAction {
                    kind: ActionKind::AddResource,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                } if mana.is_none() && damage.is_none() => mana = Some(inputs.as_slice()),
                Operation::ApplyAction {
                    kind: ActionKind::AddValidatedResource,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                } if mana.is_none() && damage.is_none() => mana = Some(inputs.as_slice()),
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs,
                } if mana.is_some() && damage.is_none() => damage = Some(inputs.as_slice()),
                _ => {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "mana followed by controller damage",
                    ));
                }
            }
        }
        let (Some(mana), Some([target, amount])) = (mana, damage) else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana and damage operands",
            ));
        };
        let recipient = match mana {
            [recipient, _, _] => recipient,
            [recipient, _, _, validation]
                if self.integer(*validation)? == vizier_rules::RESOURCE_VALIDATION_NONE =>
            {
                recipient
            }
            _ => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "mana and damage operands",
                ));
            }
        };
        if recipient != target
            || recipient.value_type != ValueType::Player
            || !self.program.parameters.contains(recipient)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana controller damage",
            ));
        }
        self.number(*amount)
    }

    pub(crate) fn mana_and_life_for_each(&self) -> Result<(), RulesTextErrorKind> {
        let [target, controller] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target and controller parameters",
            ));
        };
        if target.value_type != ValueType::Target || controller.value_type != ValueType::Player {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed target and controller parameters",
            ));
        }
        self.require_validated_target(*target)?;
        let [
            Operation::ValidateTarget {
                target: validated, ..
            },
            Operation::Query {
                out: target_player,
                kind: QueryKind::TargetController,
                inputs,
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(owner),
            },
            Operation::ConstInt {
                out: card_types,
                value: card_type_mask,
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: selection_inputs,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectSetSize,
                inputs: size_inputs,
            },
            Operation::ConstInt {
                out: mana_kind,
                value: colorless,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: mana_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: life_inputs,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "bounded graveyard reward program",
            ));
        };
        if validated != target
            || inputs.as_slice() != [*target]
            || owner != target_player
            || selection_inputs.as_slice() != [*graveyard, *card_types]
            || size_inputs.as_slice() != [*objects]
            || *card_type_mask
                != i64::from(
                    crate::PermanentType::Artifact.runtime_bit()
                        | crate::PermanentType::Creature.runtime_bit(),
                )
            || *colorless != i64::from(crate::ManaKind::Colorless as u8)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "graveyard reward selector",
            ));
        }
        if mana_inputs.as_slice() != [*controller, *mana_kind, *amount]
            || life_inputs.as_slice() != [*controller, *amount]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "graveyard reward action operands",
            ));
        }
        Ok(())
    }

    pub(crate) fn mana_for_each_object(&self) -> Result<ManaKind, RulesTextErrorKind> {
        let [controller] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one controller parameter",
            ));
        };
        if controller.value_type != ValueType::Player {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed controller parameter",
            ));
        }
        let [
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(owner),
            },
            Operation::ConstInt {
                out: card_types,
                value: card_type_mask,
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: selection_inputs,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectSetSize,
                inputs: size_inputs,
            },
            Operation::ConstInt {
                out: mana_kind,
                value: mana_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: mana_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "bounded graveyard mana program",
            ));
        };
        if owner != controller
            || selection_inputs.as_slice() != [*graveyard, *card_types]
            || size_inputs.as_slice() != [*objects]
            || *card_type_mask != i64::from(crate::PermanentType::Creature.runtime_bit())
            || mana_inputs.as_slice() != [*controller, *mana_kind, *amount]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "graveyard mana selector",
            ));
        }
        decode_mana_kind(*mana_value)
    }
}
