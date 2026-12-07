use vizier_rules::{
    ActionKind, DurationKind, Operation, ProposalKind, QueryKind, SelectorKind, ValueType,
};

use crate::{GrantedKeyword, NumberExpr, PermanentType};

use super::decode::ProgramDecoder;
use super::decode_support::foreach_damage_amount;
use super::token::RulesTextErrorKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum MassDamageCreatureFilter {
    Any,
    With(GrantedKeyword),
    Without(GrantedKeyword),
    WithoutSubtype(String),
    Attacking,
    AttackingWith(GrantedKeyword),
    AttackingWithout(GrantedKeyword),
}

pub(super) struct MassDamageRecipients {
    pub(super) creature_filter: MassDamageCreatureFilter,
    pub(super) exclude_source: bool,
    pub(super) players: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CombatRoleFilter {
    All,
    Attacking,
    Blocking,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ObjectSetControllerFilter {
    Any,
    You,
    Opponents,
    NotYou,
}

const COMBINED_KEYWORD_CAPTURE: u16 = 3;

type ObjectSetPump = (
    NumberExpr,
    NumberExpr,
    CombatRoleFilter,
    ObjectSetControllerFilter,
    Option<(crate::ManaColor, bool)>,
    Option<GrantedKeyword>,
    Option<(String, bool)>,
    bool,
);

impl ProgramDecoder<'_> {
    pub(super) fn resolution_quantity(
        &self,
        quantity: vizier_rules::Register,
        variable: Option<u16>,
    ) -> Result<crate::ResolutionNumberExpression, RulesTextErrorKind> {
        if quantity.value_type == ValueType::Int
            && self.program.parameters.contains(&quantity)
            && self
                .program
                .parameters
                .iter()
                .filter(|parameter| parameter.value_type == ValueType::Int)
                .count()
                == 1
        {
            Ok(crate::ResolutionNumberExpression::ResolutionVariable {
                variable: variable.ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "declared resolution quantity",
                ))?,
            })
        } else {
            self.integer(quantity)
                .map(crate::ResolutionNumberExpression::Constant)
        }
    }

    pub(super) fn source_counter_quantity(
        &self,
        variable: Option<u16>,
    ) -> Result<(crate::CounterKind, crate::ResolutionNumberExpression), RulesTextErrorKind> {
        let [source, counter, amount] = self.unique_proposal(ProposalKind::CounterChange)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source counter proposal",
            ));
        };
        if source.value_type != ValueType::Target || self.program.parameters.first() != Some(source)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source counter subject",
            ));
        }
        let counter = crate::CounterKind::from_runtime_tag(self.integer(*counter)?).ok_or(
            RulesTextErrorKind::InvalidProgramShape("registered counter kind"),
        )?;
        Ok((counter, self.resolution_quantity(*amount, variable)?))
    }

    pub(super) fn object_set_pump(
        &self,
        target_capture: u16,
        power_capture: u16,
        toughness_capture: u16,
        exclude_source: bool,
        scale_by_count: bool,
    ) -> Result<ObjectSetPump, RulesTextErrorKind> {
        let integers = self.core.integers();
        let (source, ability) = self.object_set_pump_parameters(exclude_source)?;
        let mut count = None;
        let mut excluded = false;
        let mut creatures = None;
        let mut selected = None;
        let mut role = Some(CombatRoleFilter::All);
        let mut controlled = ObjectSetControllerFilter::Any;
        let mut color = None;
        let keyword = self.combined_keyword();
        let mut required_subtype = None;
        let mut creatures_only = true;
        let mut shared_type_with_attached_object = false;
        let creature_type = i64::from(PermanentType::Creature.runtime_bit());
        for operation in &self.program.operations {
            match operation {
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInRegion,
                    ..
                } => {
                    creatures = Some(*out);
                    creatures_only = false;
                }
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInRegionByCardType,
                    inputs,
                    ..
                } if inputs.len() == 2 && integers.get(&inputs[1]) == Some(&creature_type) => {
                    creatures = Some(*out);
                }
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInRegionByCardTypeWithoutColor,
                    inputs,
                    ..
                } if inputs.len() == 3 && integers.get(&inputs[1]) == Some(&creature_type) => {
                    let color_value = integers.get(&inputs[2]).copied().ok_or(
                        RulesTextErrorKind::InvalidProgramShape("object-set pump color"),
                    )?;
                    creatures = Some(*out);
                    color = Some((Self::object_set_color(color_value)?, true));
                }
                Operation::Select {
                    out,
                    selector:
                        selector @ (SelectorKind::ObjectsInSetAttacking
                        | SelectorKind::ObjectsInSetBlocking),
                    inputs,
                    ..
                } if inputs.len() == 1 && Some(inputs[0]) == selected.or(creatures) => {
                    selected = Some(*out);
                    role = Some(if *selector == SelectorKind::ObjectsInSetAttacking {
                        CombatRoleFilter::Attacking
                    } else {
                        CombatRoleFilter::Blocking
                    });
                }
                Operation::Select {
                    out,
                    selector:
                        selector @ (SelectorKind::ObjectsInSetControlledByPlayer
                        | SelectorKind::ObjectsInSetControlledByOpponent
                        | SelectorKind::ObjectsInSetNotControlledByPlayer),
                    inputs,
                    ..
                } if inputs.len() == 2 && Some(inputs[0]) == selected.or(creatures) => {
                    selected = Some(*out);
                    controlled = ObjectSetControllerFilter::from_selector(*selector);
                }
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInSetWithColor,
                    inputs,
                    ..
                } if inputs.len() == 2 && Some(inputs[0]) == selected.or(creatures) => {
                    let color_value = integers.get(&inputs[1]).copied().ok_or(
                        RulesTextErrorKind::InvalidProgramShape("object-set pump color"),
                    )?;
                    let actual_color = Self::object_set_color(color_value)?;
                    selected = Some(*out);
                    color = Some((actual_color, false));
                }
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInSetWithSubtype,
                    inputs,
                    ..
                } if inputs.len() == 2 && Some(inputs[0]) == selected.or(creatures) => {
                    let subtype =
                        self.object_set_pump_subtype(inputs[1], required_subtype.as_ref())?;
                    selected = Some(*out);
                    required_subtype = Some(subtype);
                }
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInSetOtherThanObject,
                    inputs,
                    ..
                } if inputs.len() == 2
                    && Some(inputs[0]) == selected.or(creatures)
                    && Some(inputs[1]) == source
                    && !excluded =>
                {
                    selected = Some(*out);
                    excluded = true;
                }
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject,
                    inputs,
                    ..
                } if inputs.len() == 2
                    && Some(inputs[0]) == selected.or(creatures)
                    && Some(inputs[1]) == source
                    && !shared_type_with_attached_object =>
                {
                    selected = Some(*out);
                    shared_type_with_attached_object = true;
                }
                Operation::Query {
                    out,
                    kind: QueryKind::ObjectSetSize,
                    inputs,
                } if inputs.len() == 1 && Some(inputs[0]) == selected => {
                    count = Some(*out);
                }
                Operation::ForEach {
                    collection,
                    item,
                    operations,
                    ..
                } if Some(*collection) == selected.or(creatures) => {
                    if (!creatures_only && required_subtype.is_none())
                        || excluded != exclude_source
                        || count.is_some() != scale_by_count
                        || (shared_type_with_attached_object
                            && (!creatures_only || required_subtype.is_some()))
                    {
                        return Err(RulesTextErrorKind::InvalidProgramShape(
                            "object-set pump selection axes",
                        ));
                    }
                    let (power, toughness) = object_set_pump_values(
                        operations,
                        *item,
                        count,
                        [target_capture, power_capture, toughness_capture],
                    )?;
                    let duration = operations.iter().find_map(|operation| match operation {
                        Operation::ConstDuration {
                            out,
                            value: DurationKind::UntilEndOfTurn,
                        } => Some(*out),
                        _ => None,
                    });
                    let Some(duration) = duration else {
                        return Err(RulesTextErrorKind::InvalidProgramShape(
                            "object-set pump duration",
                        ));
                    };
                    if !creates_object_set_pump_effect(operations, ability, duration) {
                        return Err(RulesTextErrorKind::InvalidProgramShape(
                            "object-set pump effect creation",
                        ));
                    }
                    return Ok((
                        NumberExpr::Constant(power),
                        NumberExpr::Constant(toughness),
                        role.ok_or(RulesTextErrorKind::InvalidProgramShape(
                            "object-set pump combat role",
                        ))?,
                        controlled,
                        color,
                        keyword,
                        required_subtype.map(|subtype| (subtype, creatures_only)),
                        shared_type_with_attached_object,
                    ));
                }
                _ => {}
            }
        }
        Err(RulesTextErrorKind::InvalidProgramShape(
            "bounded object-set pump",
        ))
    }

    fn object_set_pump_subtype(
        &self,
        register: vizier_rules::Register,
        existing: Option<&String>,
    ) -> Result<String, RulesTextErrorKind> {
        if existing.is_some() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one object-set pump subtype",
            ));
        }
        self.program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::ConstSubtype { out, value } if *out == register => Some(value.clone()),
                _ => None,
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "object-set pump subtype",
            ))
    }

    fn object_set_pump_parameters(
        &self,
        exclude_source: bool,
    ) -> Result<(Option<vizier_rules::Register>, vizier_rules::Register), RulesTextErrorKind> {
        let (source, ability) = match self.program.parameters.as_slice() {
            [ability] if !exclude_source => (None, *ability),
            [source, ability] if source.value_type == ValueType::Object => {
                (Some(*source), *ability)
            }
            [controller, ability]
                if !exclude_source && controller.value_type == ValueType::Player =>
            {
                (None, *ability)
            }
            [source, controller, ability]
                if source.value_type == ValueType::Object
                    && controller.value_type == ValueType::Player =>
            {
                (Some(*source), *ability)
            }
            _ => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "object-set pump parameters",
                ));
            }
        };
        if ability.value_type != ValueType::Ability {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed object-set pump ability",
            ));
        }
        Ok((source, ability))
    }

    pub(super) fn object_set_pumps(
        &self,
        target_capture: u16,
        power_capture: u16,
        toughness_capture: u16,
        exclude_source: bool,
        scale_by_count: bool,
    ) -> Result<Vec<ObjectSetPump>, RulesTextErrorKind> {
        let mut start = 0;
        let mut decoded = Vec::new();
        for (index, operation) in self.program.operations.iter().enumerate() {
            if !matches!(operation, Operation::ForEach { .. }) {
                continue;
            }
            let mut segment = self.program.clone();
            segment.operations = self.program.operations[start..=index].to_vec();
            decoded.push(ProgramDecoder::new(&segment)?.object_set_pump(
                target_capture,
                power_capture,
                toughness_capture,
                exclude_source,
                scale_by_count,
            )?);
            start = index + 1;
        }
        (!decoded.is_empty())
            .then_some(decoded)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "object-set pump sequences",
            ))
    }

    fn combined_keyword(&self) -> Option<GrantedKeyword> {
        self.program.operations.iter().find_map(|operation| {
            let nested = match operation {
                Operation::ForEach { operations, .. } => operations.as_slice(),
                _ => std::slice::from_ref(operation),
            };
            let value = nested.iter().find_map(|operation| match operation {
                Operation::Capture { capture_tag, value }
                    if *capture_tag == COMBINED_KEYWORD_CAPTURE =>
                {
                    Some(*value)
                }
                _ => None,
            })?;
            let keyword = nested.iter().find_map(|operation| match operation {
                Operation::ConstInt {
                    out,
                    value: keyword,
                } if *out == value => Some(*keyword),
                _ => None,
            })?;
            GrantedKeyword::from_runtime_tag(keyword)
        })
    }

    fn object_set_color(value: i64) -> Result<crate::ManaColor, RulesTextErrorKind> {
        crate::ManaColor::ALL
            .into_iter()
            .find(|candidate| i64::from(candidate.runtime_bit()) == value)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "object-set pump color",
            ))
    }

    pub(super) fn source_combat_role_pump(
        &self,
        target_capture: u16,
        power_capture: u16,
        toughness_capture: u16,
    ) -> Result<(NumberExpr, NumberExpr, String, CombatRoleFilter), RulesTextErrorKind> {
        let [source, ability, chosen_x] = self.program.parameters.as_slice() else {
            let [source, ability] = self.program.parameters.as_slice() else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "source combat-role pump parameters",
                ));
            };
            if source.value_type != ValueType::Object || ability.value_type != ValueType::Ability {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "source combat-role pump parameter types",
                ));
            }
            return self.source_combat_role_pump_with_parameters(
                *source,
                *ability,
                None,
                target_capture,
                power_capture,
                toughness_capture,
            );
        };
        if source.value_type != ValueType::Object
            || ability.value_type != ValueType::Ability
            || chosen_x.value_type != ValueType::Int
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source combat-role pump parameter types",
            ));
        }
        self.source_combat_role_pump_with_parameters(
            *source,
            *ability,
            Some(*chosen_x),
            target_capture,
            power_capture,
            toughness_capture,
        )
    }

    fn source_combat_role_pump_with_parameters(
        &self,
        source: vizier_rules::Register,
        ability: vizier_rules::Register,
        chosen_x: Option<vizier_rules::Register>,
        target_capture: u16,
        power_capture: u16,
        toughness_capture: u16,
    ) -> Result<(NumberExpr, NumberExpr, String, CombatRoleFilter), RulesTextErrorKind> {
        let creatures = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInRegionByCardType,
                    inputs,
                    ..
                } if inputs.len() == 2
                    && self.core.integers().get(&inputs[1])
                        == Some(&i64::from(PermanentType::Creature.runtime_bit())) =>
                {
                    Some(*out)
                }
                _ => None,
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source combat-role creature selection",
            ))?;
        let (subtype_register, subtype) = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::ConstSubtype { out, value } => Some((*out, value.clone())),
                _ => None,
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source combat-role subtype",
            ))?;
        let matching = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInSetWithSubtype,
                    inputs,
                    ..
                } if inputs.as_slice() == [creatures, subtype_register] => Some(*out),
                _ => None,
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source combat-role subtype selection",
            ))?;
        let (role, role_filter) = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInSetAttacking,
                    inputs,
                    ..
                } if inputs.as_slice() == [matching] => Some((*out, CombatRoleFilter::Attacking)),
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInSetBlocking,
                    inputs,
                    ..
                } if inputs.as_slice() == [matching] => Some((*out, CombatRoleFilter::Blocking)),
                _ => None,
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source combat-role role selection",
            ))?;
        let others = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInSetOtherThanObject,
                    inputs,
                    ..
                } if inputs.as_slice() == [role, source] => Some(*out),
                _ => None,
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source combat-role source exclusion",
            ))?;
        let count = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::Query {
                    out,
                    kind: QueryKind::ObjectSetSize,
                    inputs,
                } if inputs.as_slice() == [others] => Some(*out),
                _ => None,
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source combat-role count",
            ))?;
        let source_capture = self.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::Capture { capture_tag, value }
                    if *capture_tag == target_capture && *value == source
            )
        });
        if !source_capture {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source combat-role capture",
            ));
        }
        let scaled_number = |capture: u16| {
            let value = self.captured_register(capture)?;
            let base = self
                .program
                .operations
                .iter()
                .find_map(|operation| match operation {
                    Operation::CheckedMultiply { out, left, right }
                        if *out == value && *right == count =>
                    {
                        Some(*left)
                    }
                    _ => None,
                })
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "source combat-role scaled value",
                ))?;
            if chosen_x.is_none()
                && self
                    .program
                    .parameters
                    .iter()
                    .any(|parameter| parameter.value_type == ValueType::Int)
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "source combat-role chosen value",
                ));
            }
            self.number(base)
        };
        let power = scaled_number(power_capture)?;
        let toughness = scaled_number(toughness_capture)?;
        let Some(duration) = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::ConstDuration {
                    out,
                    value: DurationKind::UntilEndOfTurn,
                } => Some(*out),
                _ => None,
            })
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source combat-role duration",
            ));
        };
        if !self.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                } if inputs.as_slice() == [ability, duration]
            )
        }) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source combat-role effect creation",
            ));
        }
        Ok((power, toughness, subtype, role_filter))
    }

    pub(super) fn draw_then_discard_chosen(&self) -> Result<(i64, i64, bool), RulesTextErrorKind> {
        let [player, draw_count, discard_count, only_drawn] =
            self.unique_action(ActionKind::DrawThenDiscardChosen)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "draw player, draw count, discard count, and draw restriction",
            ));
        };
        self.require_player_parameter(*player)?;
        let draw_count = self.integer(*draw_count)?;
        let discard_count = self.integer(*discard_count)?;
        if draw_count < 1 || discard_count < 1 {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "positive draw and discard counts",
            ));
        }
        Ok((draw_count, discard_count, self.boolean(*only_drawn)?))
    }

    pub(super) fn additional_cost_object_toughness_life_gain(
        &self,
    ) -> Result<(), RulesTextErrorKind> {
        let [object, player] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "additional-cost object and controller parameters",
            ));
        };
        if object.value_type != vizier_rules::ValueType::Object
            || player.value_type != vizier_rules::ValueType::Player
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed additional-cost object and controller parameters",
            ));
        }
        let toughness = self.program.operations.iter().find_map(|operation| {
            if let Operation::Query {
                out,
                kind: QueryKind::ObjectToughness,
                inputs,
            } = operation
                && inputs.as_slice() == [*object]
            {
                Some(*out)
            } else {
                None
            }
        });
        let Some(toughness) = toughness else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "additional-cost object toughness query",
            ));
        };
        let [recipient, amount] = self.unique_proposal(ProposalKind::LifeChange)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "toughness life-change proposal",
            ));
        };
        (*recipient == *player && *amount == toughness)
            .then_some(())
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "controller gains additional-cost object toughness",
            ))
    }

    pub(super) fn filtered_damage_this_turn_life_gain(
        &self,
    ) -> Result<(PermanentType, i64), RulesTextErrorKind> {
        let [player] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "controller parameter",
            ));
        };
        let Some((damage, permanent_type)) = self.program.operations.iter().find_map(|operation| {
            let Operation::Query {
                out,
                kind: QueryKind::PlayerDamageByPermanentTypeThisTurn,
                inputs,
            } = operation
            else {
                return None;
            };
            let [query_player, permanent_type] = inputs.as_slice() else {
                return None;
            };
            (*query_player == *player).then_some((*out, *permanent_type))
        }) else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "filtered damage-this-turn query",
            ));
        };
        let permanent_type_mask = self.core.integers().get(&permanent_type).copied().ok_or(
            RulesTextErrorKind::InvalidProgramShape("permanent type mask"),
        )?;
        let permanent_type = PermanentType::ALL
            .into_iter()
            .find(|candidate| i64::from(candidate.runtime_bit()) == permanent_type_mask)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "single permanent type",
            ))?;
        let Some((amount, multiplier)) = self.program.operations.iter().find_map(|operation| {
            let Operation::CheckedMultiply { out, left, right } = operation else {
                return None;
            };
            if *left == damage {
                self.core
                    .integers()
                    .get(right)
                    .copied()
                    .map(|value| (*out, value))
            } else if *right == damage {
                self.core
                    .integers()
                    .get(left)
                    .copied()
                    .map(|value| (*out, value))
            } else {
                None
            }
        }) else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "filtered damage multiplier",
            ));
        };
        self.program
            .operations
            .iter()
            .any(|operation| {
                matches!(operation, Operation::ProposeEvent { kind: ProposalKind::LifeChange, inputs }
                    if inputs.as_slice() == [*player, amount])
            })
            .then_some((permanent_type, multiplier))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "filtered damage life gain proposal",
            ))
    }

    pub(super) fn mass_creature_and_player_damage(
        &self,
        costs: &[crate::AdditionalCostDefinition],
    ) -> Result<(NumberExpr, MassDamageRecipients), RulesTextErrorKind> {
        let creature_type = i64::from(PermanentType::Creature.runtime_bit());
        let mut amount = None;
        let mut creature_set = None;
        let mut filtered_set = None;
        let mut filter = MassDamageCreatureFilter::Any;
        let mut exclude_source = false;
        let mut players = None;
        let mut creature_damage = false;
        let mut player_damage = false;

        for operation in &self.program.operations {
            match operation {
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInRegionByCardType,
                    inputs,
                    ..
                } if inputs.len() == 2
                    && self.core.integers().get(&inputs[1]) == Some(&creature_type) =>
                {
                    creature_set = Some(*out);
                    filtered_set = Some(*out);
                }
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInSetAttacking,
                    inputs,
                    ..
                } if inputs.len() == 1 && Some(inputs[0]) == filtered_set => {
                    filter = match filter {
                        MassDamageCreatureFilter::Any => MassDamageCreatureFilter::Attacking,
                        MassDamageCreatureFilter::With(keyword) => {
                            MassDamageCreatureFilter::AttackingWith(keyword)
                        }
                        MassDamageCreatureFilter::Without(keyword) => {
                            MassDamageCreatureFilter::AttackingWithout(keyword)
                        }
                        MassDamageCreatureFilter::Attacking
                        | MassDamageCreatureFilter::AttackingWith(_)
                        | MassDamageCreatureFilter::AttackingWithout(_)
                        | MassDamageCreatureFilter::WithoutSubtype(_) => {
                            return Err(RulesTextErrorKind::InvalidProgramShape(
                                "one attacking-creature mass-damage filter",
                            ));
                        }
                    };
                    filtered_set = Some(*out);
                }
                Operation::Select {
                    out,
                    selector:
                        selector @ (SelectorKind::ObjectsInSetWithKeyword
                        | SelectorKind::ObjectsInSetWithoutKeyword),
                    inputs,
                    ..
                } if inputs.len() == 2 && Some(inputs[0]) == creature_set => {
                    let keyword = GrantedKeyword::from_runtime_tag(self.integer(inputs[1])?)
                        .ok_or(RulesTextErrorKind::InvalidProgramShape(
                            "registered creature keyword filter",
                        ))?;
                    filter = if *selector == SelectorKind::ObjectsInSetWithKeyword {
                        MassDamageCreatureFilter::With(keyword)
                    } else {
                        MassDamageCreatureFilter::Without(keyword)
                    };
                    filtered_set = Some(*out);
                }
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInSetWithoutSubtype,
                    inputs,
                    ..
                } if inputs.len() == 2 && Some(inputs[0]) == filtered_set => {
                    if filter != MassDamageCreatureFilter::Any {
                        return Err(RulesTextErrorKind::InvalidProgramShape(
                            "one creature mass-damage filter",
                        ));
                    }
                    let subtype = self
                        .program
                        .operations
                        .iter()
                        .find_map(|operation| match operation {
                            Operation::ConstSubtype { out, value } if *out == inputs[1] => {
                                Some(value.clone())
                            }
                            _ => None,
                        })
                        .ok_or(RulesTextErrorKind::InvalidProgramShape(
                            "fixed excluded subtype",
                        ))?;
                    filter = MassDamageCreatureFilter::WithoutSubtype(subtype);
                    filtered_set = Some(*out);
                }
                Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInSetOtherThanObject,
                    inputs,
                    ..
                } if inputs.len() == 2 && Some(inputs[0]) == filtered_set => {
                    let source = inputs[1];
                    if exclude_source
                        || !self
                            .program
                            .parameters
                            .iter()
                            .filter(|parameter| parameter.value_type == ValueType::Object)
                            .copied()
                            .eq([source])
                    {
                        return Err(RulesTextErrorKind::InvalidProgramShape(
                            "exact source exclusion in mass damage",
                        ));
                    }
                    exclude_source = true;
                    filtered_set = Some(*out);
                }
                Operation::Select {
                    out,
                    selector: SelectorKind::PlayersInTurnOrder,
                    inputs,
                    ..
                } if inputs.is_empty() => players = Some(*out),
                Operation::Simultaneous { operations, .. } => {
                    if amount.is_some() || operations.is_empty() {
                        return Err(RulesTextErrorKind::InvalidProgramShape(
                            "one simultaneous mass-damage batch",
                        ));
                    }
                    for operation in operations {
                        let Operation::ForEach {
                            collection,
                            item,
                            operations,
                            ..
                        } = operation
                        else {
                            return Err(RulesTextErrorKind::InvalidProgramShape(
                                "simultaneous recipient collections",
                            ));
                        };
                        if Some(*collection) == filtered_set && !creature_damage {
                            creature_damage = true;
                        } else if Some(*collection) == players && !player_damage {
                            player_damage = true;
                        } else {
                            return Err(RulesTextErrorKind::InvalidProgramShape(
                                "distinct mass-damage recipient domains",
                            ));
                        }
                        let candidate = foreach_damage_amount(operations, *item).ok_or(
                            RulesTextErrorKind::InvalidProgramShape("damage each recipient"),
                        )?;
                        if amount.is_some_and(|existing| existing != candidate) {
                            return Err(RulesTextErrorKind::InvalidProgramShape(
                                "shared mass-damage amount",
                            ));
                        }
                        amount = Some(candidate);
                    }
                }
                _ => {}
            }
        }
        if !creature_damage || (filter == MassDamageCreatureFilter::Attacking && player_damage) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mass-damage recipient domain",
            ));
        }
        let amount = amount.ok_or(RulesTextErrorKind::InvalidProgramShape(
            "mass-damage amount",
        ))?;
        let amount = if costs == [crate::AdditionalCostDefinition::SacrificeAttachedCreature] {
            let [object] = self.program.parameters.as_slice() else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "single sacrificed-object binding",
                ));
            };
            self.additional_cost_power(*object, amount)?
        } else {
            self.number(amount)?
        };
        Ok((
            amount,
            MassDamageRecipients {
                creature_filter: filter,
                exclude_source,
                players: player_damage,
            },
        ))
    }

    pub(super) fn additional_cost_power(
        &self,
        object: vizier_rules::Register,
        amount: vizier_rules::Register,
    ) -> Result<NumberExpr, RulesTextErrorKind> {
        if object.value_type == ValueType::Object && self.program.operations.iter().any(|operation| {
            let Operation::CheckedSubtractFloorZero { out, left, right } = operation else { return false; };
            *out == amount && self.core.integers().get(right) == Some(&0) && self.program.operations.iter().any(|query| {
                matches!(query, Operation::Query { out, kind: QueryKind::ObjectPower, inputs } if out == left && inputs.as_slice() == [object])
            })
        }) {
            Ok(NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower))
        } else {
            Err(RulesTextErrorKind::InvalidProgramShape("sacrificed-object power query"))
        }
    }

    pub(super) fn mass_creature_subtype_damage(
        &self,
    ) -> Result<(NumberExpr, String), RulesTextErrorKind> {
        let creature_type = i64::from(PermanentType::Creature.runtime_bit());
        let Some((_creature_set, subtype_set, subtype)) =
            self.program.operations.iter().find_map(|operation| {
                let Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInSetWithSubtype,
                    inputs,
                    ..
                } = operation
                else {
                    return None;
                };
                let [creature_set, subtype_register] = inputs.as_slice() else {
                    return None;
                };
                let creature_set_is_typed = self.program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        Operation::Select {
                            out,
                            selector: SelectorKind::ObjectsInRegionByCardType,
                            inputs,
                            ..
                        } if *out == *creature_set
                            && inputs.len() == 2
                            && self.core.integers().get(&inputs[1]) == Some(&creature_type)
                    )
                });
                let Operation::ConstSubtype {
                    out: constant,
                    value,
                } = self.program.operations.iter().find(|operation| {
                    matches!(
                        operation,
                        Operation::ConstSubtype { out, .. } if *out == *subtype_register
                    )
                })?
                else {
                    return None;
                };
                (creature_set_is_typed && *constant == *subtype_register).then_some((
                    *creature_set,
                    *out,
                    value.clone(),
                ))
            })
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "creature subtype mass-damage filter",
            ));
        };
        let mut amount = None;
        let mut matching_batches = 0;
        for operation in &self.program.operations {
            let Operation::Simultaneous { operations, .. } = operation else {
                continue;
            };
            for operation in operations {
                let Operation::ForEach {
                    collection,
                    item,
                    operations,
                    ..
                } = operation
                else {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "subtype mass-damage recipient collection",
                    ));
                };
                if *collection != subtype_set {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "subtype mass-damage collection",
                    ));
                }
                matching_batches += 1;
                let candidate = super::decode_support::foreach_damage_amount(operations, *item)
                    .ok_or(RulesTextErrorKind::InvalidProgramShape(
                        "subtype mass-damage amount",
                    ))?;
                if amount.is_some_and(|existing| existing != candidate) {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "subtype mass-damage amount consistency",
                    ));
                }
                amount = Some(candidate);
            }
        }
        if matching_batches != 1 {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one subtype mass-damage batch",
            ));
        }
        Ok((
            self.number(amount.ok_or(RulesTextErrorKind::InvalidProgramShape(
                "subtype mass-damage amount",
            ))?)?,
            subtype,
        ))
    }
}

fn creates_object_set_pump_effect(
    operations: &[Operation],
    ability: vizier_rules::Register,
    duration: vizier_rules::Register,
) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            } if inputs.as_slice() == [ability, duration]
        )
    })
}

impl ObjectSetControllerFilter {
    fn from_selector(selector: SelectorKind) -> Self {
        match selector {
            SelectorKind::ObjectsInSetNotControlledByPlayer => Self::NotYou,
            SelectorKind::ObjectsInSetControlledByOpponent => Self::Opponents,
            SelectorKind::ObjectsInSetControlledByPlayer => Self::You,
            _ => unreachable!("controller selection decoded above"),
        }
    }
}

fn object_set_pump_values(
    operations: &[Operation],
    item: vizier_rules::Register,
    count: Option<vizier_rules::Register>,
    capture_tags: [u16; 3],
) -> Result<(i64, i64), RulesTextErrorKind> {
    let target = operations.iter().find_map(|operation| match operation {
        Operation::AsTarget { out, input } if *input == item => Some(*out),
        _ => None,
    });
    let Some(target) = target else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set pump target conversion",
        ));
    };
    let captured = |tag: u16| {
        operations.iter().find_map(|operation| match operation {
            Operation::Capture { capture_tag, value } if *capture_tag == tag => Some(*value),
            _ => None,
        })
    };
    if captured(capture_tags[0]) != Some(target) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set pump locked target",
        ));
    }
    let constant = |register| super::decode_pump_constant::constant(operations, register, count);
    let power = captured(capture_tags[1]).and_then(constant).ok_or(
        RulesTextErrorKind::InvalidProgramShape("object-set pump power"),
    )?;
    let toughness = captured(capture_tags[2]).and_then(constant).ok_or(
        RulesTextErrorKind::InvalidProgramShape("object-set pump toughness"),
    )?;
    Ok((power, toughness))
}
