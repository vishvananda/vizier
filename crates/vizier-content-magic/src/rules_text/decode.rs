use vizier_rules::{
    ActionKind, CaptureKind, DurationKind, IntegerComparison, IntegerDivisionRounding,
    ObjectPredicate, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind,
    Register, SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE, SelectorKind, ValueType,
};

use crate::{GrantedKeyword, ManaColor, NumberExpr, NumberVariable, PermanentType};

pub(super) use super::decode_support::{
    DecodedCounterChange, DecodedDestroyObjects, DecodedDestroySelector, DecodedMana,
};
use super::decode_support::{
    decode_mana_kind, foreach_damage_amount, operations_contain_action, region_zone,
};
use super::token::RulesTextErrorKind;

/// One counter of `counter` for each `per` damage a shield prevented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PreventionCounterRider {
    pub(super) counter: crate::CounterKind,
    pub(super) per: i64,
}

#[path = "decode_additional_cost_damage.rs"]
mod additional_cost_damage;
#[path = "decode_attached_tapped.rs"]
mod attached_tapped;
#[path = "decode_value_choice.rs"]
mod value_choice;

#[path = "decode_chosen_source.rs"]
mod chosen_source;
#[path = "decode_combat.rs"]
mod combat;
#[path = "decode_combat_block.rs"]
mod combat_block;
#[path = "decode_counter_payment.rs"]
mod counter_payment;
#[cfg(test)]
#[path = "decode_damage_chosen_x_tests.rs"]
mod damage_chosen_x_tests;
#[cfg(test)]
pub(crate) use damage_chosen_x_tests::{
    decodes_chosen_x_damage_and_controller_gain, rejects_unbound_amount_and_wrong_life_recipient,
};
#[path = "decode_destruction.rs"]
mod destruction;
#[path = "decode_division.rs"]
mod division;
#[path = "decode_duration.rs"]
mod duration;
#[path = "decode_duration_attached.rs"]
mod duration_attached;
#[path = "decode_mana.rs"]
mod mana;
pub use mana::land_mana_scope;
#[path = "decode_mana_choice.rs"]
mod mana_choice;
#[path = "decode_optional.rs"]
mod optional;
#[path = "decode_optional_untap.rs"]
mod optional_untap;
#[path = "decode_ordered_zones.rs"]
mod ordered_zones;
#[cfg(test)]
pub(crate) use ordered_zones::trigger_scry_decoding_requires_the_controllers_library_as_destination;
#[path = "decode_schedule.rs"]
mod schedule;
#[path = "decode_source_power.rs"]
mod source_power;
pub(super) use source_power::damage_source_is_attached;
#[path = "decode_tap.rs"]
mod tap;
#[path = "decode_token.rs"]
mod token_creation;
#[path = "decode_zone.rs"]
mod zone;

pub(super) use duration::{append_duration_prefix, append_duration_suffix, append_duration_words};

pub(super) struct ProgramDecoder<'a> {
    pub(super) program: &'a Program,
    pub(super) core: vizier_content_text::ProgramDecoder<'a>,
}

impl<'a> ProgramDecoder<'a> {
    pub(super) fn new(program: &'a Program) -> Result<Self, RulesTextErrorKind> {
        Ok(Self {
            program,
            core: vizier_content_text::ProgramDecoder::new(program)
                .map_err(|error| RulesTextErrorKind::InvalidProgramShape(error.0))?,
        })
    }

    pub(super) fn validate_target_only(&self) -> Result<(), RulesTextErrorKind> {
        let [parameter] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one aura target parameter",
            ));
        };
        if parameter.value_type != ValueType::Target
            || self.program.kind != ProgramKind::Resolution
            || !matches!(
                self.program.operations.as_slice(),
                [Operation::ValidateTarget { target, target_spec: 1 }, Operation::Return]
                    if target == parameter
            )
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target validation followed by return",
            ));
        }
        Ok(())
    }

    pub(super) fn require_action(&self, kind: ActionKind) -> Result<(), RulesTextErrorKind> {
        self.unique_action(kind).map(|_| ())
    }

    /// Reads the marker that narrows an object combat-damage prevention to the
    /// damage its target deals. Rendering must not confuse the two shapes.
    pub(super) fn has_source_only_combat_prevention_capture(&self) -> bool {
        let Some(capture) = self
            .program
            .captures
            .iter()
            .find(|capture| capture.tag == SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE)
        else {
            return false;
        };
        if capture.kind != CaptureKind::ChosenValue || capture.value_type != ValueType::Bool {
            return false;
        }
        self.program.operations.iter().any(|operation| {
            let Operation::Capture { capture_tag, value } = operation else {
                return false;
            };
            *capture_tag == SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE
                && self.core.booleans().get(value) == Some(&true)
        })
    }

    pub(super) fn require_action_recursive(
        &self,
        kind: ActionKind,
    ) -> Result<(), RulesTextErrorKind> {
        operations_contain_action(&self.program.operations, kind)
            .then_some(())
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "expected typed action in ordered program",
            ))
    }

    pub(super) fn scheduled_boundary(
        &self,
    ) -> Result<vizier_rules::ScheduleBoundaryKind, RulesTextErrorKind> {
        let [ability] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "scheduled linked ability parameter",
            ));
        };
        let [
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
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed scheduled effect program",
            ));
        };
        (matches!(
            self.program.kind,
            ProgramKind::Resolution | ProgramKind::TriggerResolution
        ) && self.program.captures.is_empty()
            && ability.value_type == ValueType::Ability
            && out.value_type == ValueType::ScheduleBoundary
            && inputs.as_slice() == [*ability, *out])
        .then_some(*value)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "typed scheduled effect operands",
        ))
    }

    pub(super) fn unique_proposal(
        &self,
        kind: ProposalKind,
    ) -> Result<&'a [Register], RulesTextErrorKind> {
        self.core
            .unique_proposal(kind)
            .map_err(|error| RulesTextErrorKind::InvalidProgramShape(error.0))
    }

    pub(super) fn action_integer(
        &self,
        kind: ActionKind,
        index: usize,
    ) -> Result<i64, RulesTextErrorKind> {
        let inputs = self.unique_action(kind)?;
        inputs
            .get(index)
            .copied()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "action integer operand",
            ))
            .and_then(|register| self.integer(register))
    }

    pub(super) fn multi_target_damage(&self) -> Result<(NumberExpr, usize), RulesTextErrorKind> {
        if self.program.parameters.len() < 2
            || self
                .program
                .parameters
                .iter()
                .any(|parameter| parameter.value_type != ValueType::Target)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "two or more typed damage targets",
            ));
        }
        for target in &self.program.parameters {
            self.require_validated_target(*target)?;
        }
        let proposals = self
            .program
            .operations
            .iter()
            .filter_map(|operation| match operation {
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs,
                } => Some(inputs.as_slice()),
                _ => None,
            })
            .collect::<Vec<_>>();
        if proposals.len() != self.program.parameters.len() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one damage proposal per target",
            ));
        }
        let mut amount = None;
        for (target, proposal) in self.program.parameters.iter().zip(proposals) {
            let [recipient, candidate] = proposal else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "damage recipient and amount",
                ));
            };
            if recipient != target {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "damage proposals in target order",
                ));
            }
            let candidate = self.number(*candidate)?;
            if amount.as_ref().is_some_and(|value| *value != candidate) {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "equal damage to each target",
                ));
            }
            amount = Some(candidate);
        }
        Ok((
            amount.ok_or(RulesTextErrorKind::InvalidProgramShape("damage amount"))?,
            self.program.parameters.len(),
        ))
    }

    pub(super) fn targeted_and_controller_damage(
        &self,
    ) -> Result<(NumberExpr, NumberExpr), RulesTextErrorKind> {
        let [target, player, extra @ ..] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "damage target and controller parameters",
            ));
        };
        if !extra.is_empty()
            && !matches!(extra, [ability] if ability.value_type == ValueType::Ability)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "scheduled damage target and controller parameters",
            ));
        }
        if target.value_type != ValueType::Target || player.value_type != ValueType::Player {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed damage target and controller parameters",
            ));
        }
        self.require_validated_target(*target)?;
        let proposals = self
            .program
            .operations
            .iter()
            .flat_map(|operation| match operation {
                Operation::Simultaneous {
                    maximum: 2,
                    operations,
                } => operations.as_slice(),
                other => std::slice::from_ref(other),
            })
            .filter_map(|operation| match operation {
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs,
                } => Some(inputs.as_slice()),
                _ => None,
            })
            .collect::<Vec<_>>();
        let [
            [first_recipient, first_amount],
            [second_recipient, second_amount],
        ] = proposals.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "two damage proposals",
            ));
        };
        if first_recipient != target || second_recipient != player {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target damage followed by controller damage",
            ));
        }
        Ok((self.number(*first_amount)?, self.number(*second_amount)?))
    }

    pub(super) fn targeted_damage_and_controller_life_gain(
        &self,
    ) -> Result<(NumberExpr, NumberExpr), RulesTextErrorKind> {
        let [target, player, extra @ ..] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "damage target and controller parameters",
            ));
        };
        if !extra.is_empty()
            && !matches!(extra, [parameter] if matches!(parameter.value_type, ValueType::Ability | ValueType::Int))
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "scheduled damage target and controller parameters",
            ));
        }
        if target.value_type != ValueType::Target || player.value_type != ValueType::Player {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed damage target and controller parameters",
            ));
        }
        self.require_validated_target(*target)?;
        let [damage_recipient, damage_amount] = self.unique_proposal(ProposalKind::Damage)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target damage proposal",
            ));
        };
        let [life_recipient, life_amount] = self.unique_proposal(ProposalKind::LifeChange)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "controller life-gain proposal",
            ));
        };
        if damage_recipient != target || life_recipient != player {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target damage followed by controller life gain",
            ));
        }
        Ok((
            self.number_for_controller(*damage_amount, *player)?,
            self.number_for_controller(*life_amount, *player)?,
        ))
    }

    // Recognize the exact zone selection emitted for this count, including its
    // controller input. A count of a different set must not acquire this text.
    fn number_for_controller(
        &self,
        register: Register,
        controller: Register,
    ) -> Result<NumberExpr, RulesTextErrorKind> {
        if self
            .program
            .operations
            .windows(4)
            .any(|ops| Self::controlled_creature_count(ops, register, controller))
        {
            return Ok(NumberExpr::Extension(
                crate::NumberQuery::ControlledCreatureCount,
            ));
        }
        if self.program.operations.iter().any(|operation| {
            matches!(operation, Operation::Query { out, kind: QueryKind::ObjectSetSize, .. } if *out == register)
        }) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "controlled creature object-set count",
            ));
        }
        self.number(register)
    }

    fn controlled_creature_count(
        ops: &[Operation],
        register: Register,
        controller: Register,
    ) -> bool {
        let [
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::Select {
                out: candidates,
                selector: SelectorKind::ObjectsInRegion,
                inputs: region_inputs,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::SelectMatching {
                out: selected,
                objects,
                predicate: ObjectPredicate::All(parts),
                inputs: filter_inputs,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out,
                kind: QueryKind::ObjectSetSize,
                inputs: count_inputs,
            },
        ] = ops
        else {
            return false;
        };
        region.value_type == ValueType::Region
            && candidates.value_type == ValueType::ObjectSet
            && selected.value_type == ValueType::ObjectSet
            && out.value_type == ValueType::Int
            && *out == register
            && region_inputs.as_slice() == [*region]
            && *objects == *candidates
            && filter_inputs.as_slice() == [controller]
            && parts.len() == 2
            && parts.contains(&ObjectPredicate::CardTypes(
                PermanentType::Creature.runtime_bit(),
            ))
            && parts.contains(&ObjectPredicate::ControlledBy(0))
            && count_inputs.as_slice() == [*selected]
    }

    /// A complete, source-implicit pair suitable for comparing casting forms.
    /// Unlike the general renderer decoder, this refuses unrelated operations,
    /// unequal expressions and source captures before a caller defines X.
    pub(super) fn paired_damage_and_life(&self) -> Result<NumberExpr, RulesTextErrorKind> {
        let invalid = || RulesTextErrorKind::InvalidProgramShape("paired damage and life program");
        if self.program.kind != ProgramKind::Resolution || !self.program.captures.is_empty() {
            return Err(invalid());
        }
        let (damage, life) = self.targeted_damage_and_controller_life_gain()?;
        if damage != life {
            return Err(invalid());
        }
        let [target, controller, extra @ ..] = self.program.parameters.as_slice() else {
            return Err(invalid());
        };
        let mut ops = self.program.operations.as_slice();
        let [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            rest @ ..,
        ] = ops
        else {
            return Err(invalid());
        };
        if validated != target {
            return Err(invalid());
        }
        ops = rest;
        for kind in [ProposalKind::Damage, ProposalKind::LifeChange] {
            let amount = match &damage {
                NumberExpr::Extension(crate::NumberQuery::ControlledCreatureCount)
                    if extra.is_empty() =>
                {
                    let [_, _, _, Operation::Query { out, .. }, rest @ ..] = ops else {
                        return Err(invalid());
                    };
                    // Reuse the operand proof, and require these exact four
                    // operations immediately precede their proposal.
                    let candidate = *out;
                    if !Self::controlled_creature_count(&ops[..4], candidate, *controller) {
                        return Err(invalid());
                    }
                    ops = rest;
                    candidate
                }
                NumberExpr::Variable(NumberVariable::ChosenX) => {
                    let [x] = extra else {
                        return Err(invalid());
                    };
                    if x.value_type != ValueType::Int {
                        return Err(invalid());
                    }
                    *x
                }
                _ => return Err(invalid()),
            };
            let [
                Operation::ProposeEvent {
                    kind: actual,
                    inputs,
                },
                rest @ ..,
            ] = ops
            else {
                return Err(invalid());
            };
            let recipient = if kind == ProposalKind::Damage {
                *target
            } else {
                *controller
            };
            if *actual != kind || inputs.as_slice() != [recipient, amount] {
                return Err(invalid());
            }
            ops = rest;
        }
        if !matches!(ops, [Operation::Return]) {
            return Err(invalid());
        }
        Ok(damage)
    }

    pub(super) fn controller_damage_this_turn(&self) -> Result<(), RulesTextErrorKind> {
        let [target, player] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "creature target and controller parameters",
            ));
        };
        self.require_validated_target(*target)?;
        let damage_amount = self.program.operations.iter().find_map(|operation| {
            if let Operation::Query {
                out,
                kind: QueryKind::PlayerDamageThisTurn,
                inputs,
            } = operation
                && inputs.as_slice() == [*player]
            {
                return Some(*out);
            }
            None
        });
        let Some(amount) = damage_amount else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "controller damage-this-turn query",
            ));
        };
        let has_life = self.program.operations.iter().any(|operation| {
            matches!(operation, Operation::ProposeEvent { kind: ProposalKind::LifeChange, inputs }
                if inputs.as_slice() == [*player, amount])
        });
        let has_damage = self.program.operations.iter().any(|operation| {
            matches!(operation, Operation::ProposeEvent { kind: ProposalKind::Damage, inputs }
                if inputs.as_slice() == [*target, amount])
        });
        (has_life && has_damage)
            .then_some(())
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "life gain and target damage from same turn total",
            ))
    }

    pub(super) fn evenly_divided_damage(&self) -> Result<(), RulesTextErrorKind> {
        let [ability, chosen_x] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "ability and X parameters",
            ));
        };
        if ability.value_type != ValueType::Ability || chosen_x.value_type != ValueType::Int {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed ability and X parameters",
            ));
        }
        let targets = self.program.operations.iter().find_map(|operation| {
            if let Operation::Select {
                out,
                selector: SelectorKind::LegalTargets,
                inputs,
                ..
            } = operation
                && inputs.as_slice() == [*ability]
            {
                return Some(*out);
            }
            None
        });
        let Some(targets) = targets else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "selected legal target set",
            ));
        };
        let target_count = self.program.operations.iter().find_map(|operation| {
            if let Operation::Query {
                out,
                kind: QueryKind::TargetSetSize,
                inputs,
            } = operation
                && inputs.as_slice() == [targets]
            {
                return Some(*out);
            }
            None
        });
        let Some(target_count) = target_count else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target-set size query",
            ));
        };
        let valid = self.program.operations.iter().any(|operation| {
            let Operation::If {
                condition,
                then_operations,
                else_operations,
            } = operation
            else {
                return false;
            };
            if !else_operations.is_empty() || !self.greater_than_zero(*condition, target_count) {
                return false;
            }
            let quotient = then_operations.iter().find_map(|nested| {
                if let Operation::CheckedDivide {
                    out,
                    dividend,
                    divisor,
                    rounding: IntegerDivisionRounding::Floor,
                } = nested
                    && *dividend == *chosen_x
                    && *divisor == target_count
                {
                    return Some(*out);
                }
                None
            });
            let Some(quotient) = quotient else {
                return false;
            };
            then_operations.iter().any(|nested| {
                let Operation::Simultaneous { operations, .. } = nested else {
                    return false;
                };
                matches!(operations.as_slice(),
                    [
                    Operation::ForEach { collection, item, operations, .. }
                    ]
                    if *collection == targets
                        && foreach_damage_amount(operations, *item) == Some(quotient))
            })
        });
        valid
            .then_some(())
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "floor-divided damage among legal targets",
            ))
    }

    pub(super) fn damage_reduced_by_variable_payment(&self) -> Result<i64, RulesTextErrorKind> {
        let [player, payment] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "player and variable-payment parameters",
            ));
        };
        if player.value_type != ValueType::Player || payment.value_type != ValueType::Int {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed player and variable payment",
            ));
        }
        let reduced = self.program.operations.iter().find_map(|operation| {
            if let Operation::CheckedSubtractFloorZero { out, left, right } = operation
                && *right == *payment
            {
                return Some((*out, *left));
            }
            None
        });
        let Some((reduced, base)) = reduced else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "damage reduced by variable payment",
            ));
        };
        let [recipient, amount] = self.unique_proposal(ProposalKind::Damage)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "variable-payment damage proposal",
            ));
        };
        if *recipient != *player || *amount != reduced {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "variable-payment damage recipient and amount",
            ));
        }
        self.integer(base)
    }

    pub(super) fn ante_each_player_top_card(&self) -> Result<(), RulesTextErrorKind> {
        let players = self.program.operations.iter().any(|operation| {
            matches!(operation,
                Operation::Select {
                    selector: SelectorKind::PlayersInTurnOrder,
                    inputs,
                    ..
                } if inputs.is_empty())
        });
        let ante = self.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ResolveRegion {
                    kind: RegionKind::Ante,
                    owner: None,
                    ..
                }
            )
        });
        (players && ante)
            .then_some(())
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "each player moves a top library card to ante",
            ))
    }

    pub(super) fn ante_each_player_may_top_card_set_life(&self) -> Result<i64, RulesTextErrorKind> {
        let Some(vizier_rules::ResourceSequenceKind::OptionalTopCardAnte { life_total }) =
            self.program.all_players_resource_sequence()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "optional top-card ante and life total",
            ));
        };
        Ok(life_total)
    }

    pub(super) fn ante_contract(&self) -> Result<i64, RulesTextErrorKind> {
        self.require_action(ActionKind::DiscardHand)?;
        let [_, count] = self.unique_proposal(ProposalKind::Draw)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "contract draw proposal",
            ));
        };
        let has_ante = self.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ResolveRegion {
                    kind: RegionKind::Ante,
                    owner: None,
                    ..
                }
            )
        });
        if !has_ante {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "contract ante destination",
            ));
        }
        self.integer(*count)
    }

    pub(super) fn ordered_graveyard_threshold(
        &self,
    ) -> Result<(PermanentType, i64), RulesTextErrorKind> {
        let [source] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "graveyard source parameter",
            ));
        };
        let query = self.program.operations.iter().find_map(|operation| {
            if let Operation::Query {
                out,
                kind: QueryKind::ObjectsAboveSourceByCardTypeCount,
                inputs,
            } = operation
                && inputs.len() == 2
                && inputs[0] == *source
            {
                return Some((*out, inputs[1]));
            }
            None
        });
        let Some((count, card_type)) = query else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "objects-above-source card-type count",
            ));
        };
        let comparison = self.program.operations.iter().find_map(|operation| {
            if let Operation::CompareInt {
                out,
                left,
                right,
                comparison: IntegerComparison::GreaterThanOrEqual,
            } = operation
                && *left == count
            {
                return Some((*out, *right));
            }
            None
        });
        let Some((_condition, threshold)) = comparison else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "ordered graveyard minimum comparison",
            ));
        };
        let mask = self.integer(card_type)?;
        let card_type = PermanentType::ALL
            .into_iter()
            .find(|candidate| i64::from(candidate.runtime_bit()) == mask)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "one ordered-graveyard permanent type",
            ))?;
        Ok((card_type, self.integer(threshold)?))
    }
    pub(super) fn damage_result_bounded_life_gain(&self) -> Result<(), RulesTextErrorKind> {
        let damage = self.program.operations.iter().find_map(|operation| {
            if let Operation::ProposeEventWithResult {
                out,
                kind: ProposalKind::Damage,
                inputs,
            } = operation
                && inputs.len() == 2
            {
                return Some((*out, inputs[0]));
            }
            None
        });
        let Some((result, recipient)) = damage else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "result-bearing damage proposal",
            ));
        };
        let [player, actual_result, actual_recipient] =
            self.unique_action(ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "bounded damage life-gain action",
            ));
        };
        if player.value_type != ValueType::Player
            || *actual_result != result
            || *actual_recipient != recipient
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "damage result feeds bounded life gain",
            ));
        }
        Ok(())
    }

    pub(super) fn damage_result_conditional_source_tap(
        &self,
    ) -> Result<(NumberExpr, bool), RulesTextErrorKind> {
        let mut proposals = self.program.operations.iter().filter_map(|operation| {
            if let Operation::ProposeEventWithResult {
                out,
                kind: ProposalKind::Damage,
                inputs,
            } = operation
            {
                return Some((*out, inputs.as_slice()));
            }
            None
        });
        let (result, inputs) = proposals
            .next()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "result-bearing damage proposal",
            ))?;
        let [recipient, amount] = inputs else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "result-bearing damage recipient and amount",
            ));
        };
        if proposals.next().is_some() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one result-bearing damage proposal",
            ));
        }
        let [source, actual_result, actual_recipient, tapped] =
            self.unique_action(ActionKind::SetObjectTappedIfDamageDealtToTarget)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source, damage result, recipient, and tapped state",
            ));
        };
        let player = self.program.operations.iter().find_map(|operation| {
            if let Operation::AsTarget { out, input } = operation
                && out == recipient
            {
                return Some(*input);
            }
            None
        });
        if source.value_type != ValueType::Object
            || !self.program.parameters.contains(source)
            || *actual_result != result
            || actual_result.value_type != ValueType::DamageResult
            || *actual_recipient != *recipient
            || recipient.value_type != ValueType::Target
            || !player.is_some_and(|player| {
                player.value_type == ValueType::Player && self.program.parameters.contains(&player)
            })
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "damage result conditionally taps its source",
            ));
        }
        Ok((self.number(*amount)?, self.boolean(*tapped)?))
    }

    pub(super) fn destroy_target(&self) -> Result<bool, RulesTextErrorKind> {
        let [target, regeneration_allowed] = self.action(ActionKind::DestroyObject)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "destroy target and regeneration flag",
            ));
        };
        self.require_validated_target(*target)?;
        self.boolean(*regeneration_allowed)
    }

    pub(super) fn regenerate_target(&self) -> Result<(), RulesTextErrorKind> {
        let [target] = self.action(ActionKind::RegenerateObject)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one regeneration target",
            ));
        };
        self.require_validated_target(*target)
    }

    /// The single-target tap action, or the tap state proposal of a
    /// node-lowered program. The action retires with the matchers that emit
    /// it; until then class coverage reads both forms.
    pub(super) fn set_object_tapped(&self) -> Result<bool, RulesTextErrorKind> {
        let inputs = match self.action(ActionKind::SetObjectTapped) {
            Ok(inputs) => inputs,
            Err(error) => self.proposal(ProposalKind::TapState).map_err(|_| error)?,
        };
        let [target, tapped] = inputs else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "object target and tapped state",
            ));
        };
        self.require_validated_target(*target)?;
        self.boolean(*tapped)
    }

    pub(super) fn unique_set_object_tapped(&self) -> Result<bool, RulesTextErrorKind> {
        let [target, tapped] = self.unique_action(ActionKind::SetObjectTapped)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "object target and tapped state",
            ));
        };
        self.require_validated_target(*target)?;
        self.boolean(*tapped)
    }

    pub(super) fn selects_legal_targets(&self) -> bool {
        matches!(
            self.program.operations.first(),
            Some(Operation::Select {
                selector: SelectorKind::LegalTargets,
                ..
            })
        )
    }

    pub(super) fn set_legal_targets_tapped(&self) -> Result<bool, RulesTextErrorKind> {
        let [ability] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one ability program parameter",
            ));
        };
        let [
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs,
                maximum,
            },
            leaf @ ..,
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "bounded legal-target selection",
            ));
        };
        if ability.value_type != ValueType::Ability
            || targets.value_type != ValueType::TargetSet
            || inputs.as_slice() != [*ability]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "legal-target selection operands",
            ));
        }
        if let Some(tapped) =
            super::ordered_object_effects_render::decode_group_tap(leaf, *targets, *maximum)
        {
            return Ok(tapped);
        }
        let [
            Operation::ConstBool { out: tapped, .. },
            Operation::ForEach {
                collection,
                item,
                maximum: iteration_maximum,
                operations,
                ..
            },
        ] = leaf
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "legal-target iteration and tapped action",
            ));
        };
        if collection != targets || maximum != iteration_maximum {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "bounded legal-target selection",
            ));
        }
        let [
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] = operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target tapped action",
            ));
        };
        if inputs.as_slice() != [*item, *tapped] {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "selected target and tapped state",
            ));
        }
        self.boolean(*tapped)
    }

    pub(super) fn set_objects_tapped(&self) -> Result<bool, RulesTextErrorKind> {
        let [objects] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one object-set program parameter",
            ));
        };
        let [
            Operation::ConstBool { out: tapped, .. },
            Operation::ForEach {
                collection,
                item,
                operations,
                ..
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "object-set iteration and tapped action",
            ));
        };
        if objects.value_type != ValueType::ObjectSet || collection != objects {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "object-set program parameter",
            ));
        }
        let [
            Operation::AsTarget { out: target, input },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] = operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "singular tapped action inside object-set iteration",
            ));
        };
        if input != item || inputs.as_slice() != [*target, *tapped] {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "object-set item target and tapped state",
            ));
        }
        self.boolean(*tapped)
    }

    pub(super) fn counter_target(&self) -> Result<(), RulesTextErrorKind> {
        let [target] = self.action(ActionKind::CounterStackObject)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one countered stack object",
            ));
        };
        self.require_validated_target(*target)
    }

    pub(super) fn grant_extra_turn(&self) -> Result<(), RulesTextErrorKind> {
        let [player] = self.action(ActionKind::GrantExtraTurn)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one extra-turn recipient",
            ));
        };
        self.require_player_parameter(*player)
    }

    pub(super) fn discard_random(&self) -> Result<NumberExpr, RulesTextErrorKind> {
        let [player, amount] = self.action(ActionKind::DiscardRandom)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "discarding player and random discard count",
            ));
        };
        self.require_validated_target(*player)?;
        self.number(*amount)
    }

    pub(super) fn discard_chosen(&self) -> Result<(), RulesTextErrorKind> {
        let [player, chooser] = self.action(ActionKind::DiscardChosen)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "chosen-discard player and chooser",
            ));
        };
        if player != chooser {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target player chooses their own discard",
            ));
        }
        self.require_validated_target(*player)
    }

    pub(super) fn inspect_hand(&self, random_card: bool) -> Result<(), RulesTextErrorKind> {
        let [viewer, subject, random] = self.action(ActionKind::InspectHand)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "hand viewer, subject and selection",
            ));
        };
        if self.boolean(*random)? != random_card {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "hand selection mode",
            ));
        }
        self.require_player_parameter(*viewer)?;
        self.require_player_parameter(*subject)
    }

    pub(super) fn prevention_shield(&self) -> Result<NumberExpr, RulesTextErrorKind> {
        let ([_, amount] | [_, amount, _, _]) =
            self.unique_action(ActionKind::CreatePreventionShield)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "prevention recipient and amount",
            ));
        };
        self.number(*amount)
    }

    pub(super) fn prevention_shield_counter_rider(
        &self,
    ) -> Result<(NumberExpr, PreventionCounterRider), RulesTextErrorKind> {
        let [_, amount, counter, per, _ability] =
            self.unique_action(ActionKind::PreventionShieldWithCounterRider)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "prevention recipient, amount, counter, and rate",
            ));
        };
        let counter = crate::CounterKind::from_runtime_tag(self.integer(*counter)?).ok_or(
            RulesTextErrorKind::InvalidProgramShape("registered prevention counter"),
        )?;
        let per = self.integer(*per)?;
        if per <= 0 {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "positive prevention counter rate",
            ));
        }
        Ok((
            self.number(*amount)?,
            PreventionCounterRider { counter, per },
        ))
    }

    pub(super) fn prevention_payment(&self) -> Result<Option<(u32, i64)>, RulesTextErrorKind> {
        let invalid = || RulesTextErrorKind::InvalidProgramShape("repeatable prevention payment");
        match self.unique_action(ActionKind::CreatePreventionShield)? {
            [_, _] => Ok(None),
            [_, _, cost, amount] => {
                let cost = u32::try_from(self.integer(*cost)?)
                    .ok()
                    .filter(|cost| *cost > 0)
                    .ok_or_else(invalid)?;
                let amount = self.integer(*amount)?;
                if amount <= 0 {
                    return Err(invalid());
                }
                Ok(Some((cost, amount)))
            }
            _ => Err(invalid()),
        }
    }

    pub(super) fn choose_tapped_state(&self) -> Result<(), RulesTextErrorKind> {
        let [target] = self.unique_action(ActionKind::ChooseTappedState)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "chosen tapped-state target",
            ));
        };
        self.require_validated_target(*target)
    }

    pub(super) fn conditional_prevention_shield(
        &self,
    ) -> Result<(i64, i64, ManaColor), RulesTextErrorKind> {
        let invalid = || {
            RulesTextErrorKind::InvalidProgramShape("conditional prevention branch and operands")
        };
        let mut branches = self
            .program
            .operations
            .iter()
            .filter_map(|operation| match operation {
                Operation::If {
                    condition,
                    then_operations,
                    else_operations,
                } => Some((condition, then_operations, else_operations)),
                _ => None,
            });
        let (condition, yes, no) = branches
            .next()
            .filter(|_| branches.next().is_none())
            .ok_or_else(invalid)?;
        let mut queries = self
            .program
            .operations
            .iter()
            .filter_map(|operation| match operation {
                Operation::Query {
                    out,
                    kind: QueryKind::TargetMatchesCharacteristics,
                    inputs,
                } if out == condition => Some(inputs),
                _ => None,
            });
        let [target, types, colors] = queries
            .next()
            .filter(|_| queries.next().is_none())
            .ok_or_else(invalid)?
            .as_slice()
        else {
            return Err(invalid());
        };
        self.require_validated_target(*target)?;
        if self.integer(*types)? != i64::from(crate::PermanentType::Creature.runtime_bit()) {
            return Err(invalid());
        }
        let color = ManaColor::ALL
            .into_iter()
            .find(|color| i64::from(color.runtime_bit()) == self.integer(*colors).unwrap_or(0))
            .ok_or_else(invalid)?;
        let amount = |operations: &[Operation]| {
            let [
                Operation::ApplyAction {
                    kind: ActionKind::CreatePreventionShield,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                },
            ] = operations
            else {
                return Err(invalid());
            };
            let [actual_target, amount] = inputs.as_slice() else {
                return Err(invalid());
            };
            if actual_target != target {
                return Err(invalid());
            }
            let amount = self.integer(*amount)?;
            if amount <= 0 {
                return Err(invalid());
            }
            Ok(amount)
        };
        Ok((amount(no)?, amount(yes)?, color))
    }

    pub(super) fn search_library_to_hand(&self) -> Result<(), RulesTextErrorKind> {
        let [owner, player, library, hand, count] = self.unique_action(ActionKind::SearchRegion)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "library owner, search player, source, destination, and count",
            ));
        };
        let [shuffle_player] = self.unique_action(ActionKind::ShuffleLibrary)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "searched-library shuffle player",
            ));
        };
        self.require_player_parameter(*player)?;
        if owner != player
            || player != shuffle_player
            || self.integer(*count)? != 1
            || !self.resolves_region(*library, RegionKind::Library, Some(*player))
            || !self.resolves_region(*hand, RegionKind::Hand, Some(*player))
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "own-library search to hand followed by shuffle",
            ));
        }
        Ok(())
    }

    pub(super) fn target_hand_exchange_search(&self) -> Result<(), RulesTextErrorKind> {
        let [player, controller, source, destination, count] =
            self.unique_action(ActionKind::SearchRegion)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target-hand exchange owner, chooser, source, destination, and count",
            ));
        };
        let [target, controller_parameter] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target-hand exchange target and controller parameters",
            ));
        };
        if target.value_type != ValueType::Target || controller_parameter != controller {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed target-hand exchange parameters",
            ));
        }
        self.require_validated_target(*target)?;
        self.require_player_parameter(*controller)?;
        if !self.resolves_target_controller(*player, *target)
            || self.integer(*count)? != i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            || !self.resolves_region(*source, RegionKind::Hand, Some(*player))
            || !self.resolves_region(*destination, RegionKind::Library, Some(*player))
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target-hand exchange hand to library",
            ));
        }
        Ok(())
    }

    pub(super) fn search_library_to_battlefield(&self) -> Result<(), RulesTextErrorKind> {
        let [player, chooser, library, battlefield, count] =
            self.unique_action(ActionKind::SearchRegion)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "search owner, chooser, source, destination, and count",
            ));
        };
        let [shuffle_player] = self.unique_action(ActionKind::ShuffleLibrary)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "searched-library shuffle player",
            ));
        };
        self.require_player_parameter(*player)?;
        if player != chooser
            || player != shuffle_player
            || self.integer(*count)? != 1
            || !self.resolves_region(*library, RegionKind::Library, Some(*player))
            || !self.resolves_region(*battlefield, RegionKind::Battlefield, None)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "own-library search to battlefield followed by shuffle",
            ));
        }
        Ok(())
    }

    /// Reads the counter kind a resolution divides among the targets of its
    /// first target group, with the total taken from the chosen X parameter.
    pub(super) fn distributed_counter(&self) -> Result<crate::CounterKind, RulesTextErrorKind> {
        let shape = RulesTextErrorKind::InvalidProgramShape("typed counter distribution");
        let [targets, counter, amount, target_group] =
            self.unique_action(ActionKind::DistributeCounters)?
        else {
            return Err(shape);
        };
        if self.program.kind != ProgramKind::Resolution
            || targets.value_type != ValueType::TargetSet
            || counter.value_type != ValueType::Int
            || amount.value_type != ValueType::Int
            || target_group.value_type != ValueType::Int
            || self.integer(*target_group)? != 1
            || !self
                .program
                .parameters
                .iter()
                .any(|parameter| parameter.value_type == ValueType::Int && *parameter == *amount)
        {
            return Err(shape);
        }
        crate::CounterKind::from_runtime_tag(self.integer(*counter)?).ok_or(shape)
    }

    pub(super) fn hand_reset(&self) -> Result<(bool, i64), RulesTextErrorKind> {
        let shuffled = if let Ok(inputs) = self.unique_action(ActionKind::MoveHandsToLibraries) {
            let [_, mode] = inputs else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "all-player library transfer",
                ));
            };
            if vizier_rules::HandLibraryTransfer::from_operand(self.integer(*mode)?)
                != Some(vizier_rules::HandLibraryTransfer::HandAndGraveyard)
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "hand and graveyard library transfer",
                ));
            }
            true
        } else {
            false
        };
        if !shuffled && self.unique_action(ActionKind::DiscardHands).is_err() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "all-player hand reset action",
            ));
        }
        let amount = self
            .program
            .operations
            .iter()
            .find_map(|operation| {
                let Operation::ForEach { operations, .. } = operation else {
                    return None;
                };
                operations.iter().find_map(|nested| {
                    let Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        inputs,
                    } = nested
                    else {
                        return None;
                    };
                    let [_, amount] = inputs.as_slice() else {
                        return None;
                    };
                    self.core.integers().get(amount).copied()
                })
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "all-player hand-reset draw amount",
            ))?;
        Ok((shuffled, amount))
    }

    pub(super) fn optional_draw(&self) -> Result<i64, RulesTextErrorKind> {
        let [player, amount] = self.unique_action(ActionKind::MayDrawCards)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "optional draw player and amount",
            ));
        };
        self.require_player_parameter(*player)?;
        self.integer(*amount)
    }

    pub(super) fn loses_game(&self) -> Result<(), RulesTextErrorKind> {
        let [player] = self.unique_action(ActionKind::LoseGame)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape("one losing player"));
        };
        self.require_player_parameter(*player)
    }

    pub(super) fn counter_change(&self) -> Result<DecodedCounterChange, RulesTextErrorKind> {
        self.counter_change_impl()
    }

    pub(super) fn captured_color(&self, tag: u16) -> Result<ManaColor, RulesTextErrorKind> {
        match self.captured_integer(tag)? {
            0 => Ok(ManaColor::White),
            1 => Ok(ManaColor::Blue),
            2 => Ok(ManaColor::Black),
            3 => Ok(ManaColor::Red),
            4 => Ok(ManaColor::Green),
            _ => Err(RulesTextErrorKind::InvalidProgramShape(
                "registered color tag",
            )),
        }
    }

    pub(super) fn captured_keyword(&self, tag: u16) -> Result<GrantedKeyword, RulesTextErrorKind> {
        GrantedKeyword::from_runtime_tag(self.captured_integer(tag)?).ok_or(
            RulesTextErrorKind::InvalidProgramShape("registered keyword tag"),
        )
    }

    pub(super) fn sacrificed_target(&self) -> Result<Register, RulesTextErrorKind> {
        let [
            Operation::ValidateTarget {
                target,
                target_spec: vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC,
            },
            Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "controller's source sacrifice action",
            ));
        };
        (self.program.parameters.as_slice() == [*target] && inputs.as_slice() == [*target])
            .then_some(*target)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source sacrifice parameter",
            ))
    }

    pub(super) fn captured_integer(&self, tag: u16) -> Result<i64, RulesTextErrorKind> {
        let register = self.captured_register(tag)?;
        self.integer(register)
    }

    pub(super) fn captured_number(&self, tag: u16) -> Result<NumberExpr, RulesTextErrorKind> {
        let register = self.captured_register(tag)?;
        self.number(register)
    }

    pub(super) fn captured_register(&self, tag: u16) -> Result<Register, RulesTextErrorKind> {
        self.core
            .captured_register(tag)
            .map_err(|error| RulesTextErrorKind::InvalidProgramShape(error.0))
    }

    pub(super) fn require_capture(
        &self,
        tag: u16,
        value_type: ValueType,
    ) -> Result<(), RulesTextErrorKind> {
        self.core
            .require_capture(tag, value_type)
            .map_err(|error| RulesTextErrorKind::InvalidProgramShape(error.0))
    }

    pub(super) fn proposal(
        &self,
        expected: ProposalKind,
    ) -> Result<&'a [Register], RulesTextErrorKind> {
        let mut found = None;
        let mut count = 0_usize;
        for operation in &self.program.operations {
            match operation {
                Operation::ProposeEvent { kind, inputs } => {
                    count += 1;
                    if *kind == expected {
                        found = Some(inputs.as_slice());
                    }
                }
                Operation::ApplyAction {
                    kind: ActionKind::ScheduleProgram,
                    ..
                } => {}
                Operation::ApplyAction { .. }
                | Operation::ProposeEventWithResult { .. }
                | Operation::NativeCall { .. }
                | Operation::EmitContribution { .. }
                | Operation::EmitSpellCostAdjustment { .. }
                | Operation::ChangeSpell { .. }
                | Operation::EmitPlayPermission { .. }
                | Operation::EmitProtection { .. }
                | Operation::EmitProhibition { .. }
                | Operation::EmitGraveyardExile { .. }
                | Operation::EmitDamageRule { .. }
                | Operation::EmitRestriction { .. }
                | Operation::ReplaceDamage { .. }
                | Operation::If { .. }
                | Operation::ForEach { .. }
                | Operation::Simultaneous { .. } => count += 1,
                _ => {}
            }
        }
        found
            .filter(|_| count == 1)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "one expected typed event proposal",
            ))
    }

    pub(super) fn number(&self, register: Register) -> Result<NumberExpr, RulesTextErrorKind> {
        if register.value_type != ValueType::Int {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "integer numeric input",
            ));
        }
        if let Some(value) = self.core.integers().get(&register) {
            return Ok(NumberExpr::Constant(*value));
        }
        if self.program.operations.iter().any(|operation| {
            matches!(operation, Operation::Query { out, kind: vizier_rules::QueryKind::ControlledBasicLandTypeCount, inputs }
                if *out == register && inputs.len() == 1 && inputs[0].value_type == ValueType::Player && self.program.parameters.contains(&inputs[0]))
        }) {
            return Ok(NumberExpr::Extension(crate::NumberQuery::ControlledBasicLandTypeCount));
        }
        if self.program.operations.iter().any(|operation| {
            matches!(operation, Operation::Query { out, kind: vizier_rules::QueryKind::ControlledPermanentCount, inputs }
                if *out == register
                    && inputs.len() == 2
                    && inputs[0].value_type == ValueType::Player
                    && self.program.parameters.contains(&inputs[0])
                    && self.core.integers().get(&inputs[1]) == Some(&-1))
        }) {
            return Ok(NumberExpr::Extension(crate::NumberQuery::ControlledCreatureCount));
        }
        if let Some(number) = source_power::number(self.program, register) {
            return Ok(number);
        }
        self.program
            .parameters
            .contains(&register)
            .then_some(NumberExpr::Variable(NumberVariable::ChosenX))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "constant or variable numeric input",
            ))
    }
}

include!("decode_action.rs");
include!("decode_counter.rs");

#[path = "decode_helpers.rs"]
mod helpers;
