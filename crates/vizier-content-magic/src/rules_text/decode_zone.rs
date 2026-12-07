use vizier_rules::{
    ActionKind, ObjectRelationKind, Operation, ProgramKind, ProposalKind, QueryKind, RegionKind,
    SelectorKind, ValueType,
};

use crate::{AbilityZone, BasicLandType, ManaColor, PermanentType};

use super::{
    DecodedDestroyObjects, DecodedDestroySelector, ProgramDecoder, RulesTextErrorKind, region_zone,
};

impl ProgramDecoder<'_> {
    pub(crate) fn zone_move_source(&self) -> Result<AbilityZone, RulesTextErrorKind> {
        self.zone_move_source_in(ProgramKind::Resolution)
    }

    pub(crate) fn zone_move_source_in(
        &self,
        kind: ProgramKind,
    ) -> Result<AbilityZone, RulesTextErrorKind> {
        let [source, controller] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source and controller parameters",
            ));
        };
        let [
            Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: owner_inputs,
            },
            Operation::ResolveRegion {
                out: destination,
                kind: RegionKind::Hand,
                owner: Some(destination_owner),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source zone-move program",
            ));
        };
        if self.program.kind != kind
            || !self.program.captures.is_empty()
            || source.value_type != ValueType::Target
            || controller.value_type != ValueType::Player
            || owner.value_type != ValueType::Player
            || destination.value_type != ValueType::Region
            || owner_inputs.as_slice() != [*source]
            || *destination_owner != *owner
            || inputs.as_slice() != [*source, *destination, *controller]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source zone-move operands",
            ));
        }
        Ok(AbilityZone::Hand)
    }

    pub(crate) fn zone_move_target_and_source(
        &self,
    ) -> Result<(AbilityZone, AbilityZone), RulesTextErrorKind> {
        let [target, source, controller] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target, source, and controller parameters",
            ));
        };
        let [
            Operation::ValidateTarget {
                target: validated_target,
                target_spec: 1,
            },
            Operation::Query {
                out: target_owner,
                kind: QueryKind::Owner,
                inputs: target_owner_inputs,
            },
            Operation::ResolveRegion {
                out: target_destination,
                kind: RegionKind::Hand,
                owner: Some(target_destination_owner),
            },
            Operation::Query {
                out: source_owner,
                kind: QueryKind::Owner,
                inputs: source_owner_inputs,
            },
            Operation::ResolveRegion {
                out: source_destination,
                kind: RegionKind::Hand,
                owner: Some(source_destination_owner),
            },
            Operation::Simultaneous {
                maximum: 2,
                operations,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target and source zone-move program",
            ));
        };
        let [
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: target_inputs,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: source_inputs,
            },
        ] = operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "simultaneous target and source zone moves",
            ));
        };
        if self.program.kind != ProgramKind::Resolution
            || !self.program.captures.is_empty()
            || target.value_type != ValueType::Target
            || source.value_type != ValueType::Target
            || controller.value_type != ValueType::Player
            || *validated_target != *target
            || target_owner.value_type != ValueType::Player
            || source_owner.value_type != ValueType::Player
            || target_destination.value_type != ValueType::Region
            || source_destination.value_type != ValueType::Region
            || target_owner_inputs.as_slice() != [*target]
            || source_owner_inputs.as_slice() != [*source]
            || *target_destination_owner != *target_owner
            || *source_destination_owner != *source_owner
            || target_inputs.as_slice() != [*target, *target_destination, *controller]
            || source_inputs.as_slice() != [*source, *source_destination, *controller]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target and source zone-move operands",
            ));
        }
        Ok((AbilityZone::Hand, AbilityZone::Hand))
    }

    pub(crate) fn destroy_objects(&self) -> Result<DecodedDestroyObjects, RulesTextErrorKind> {
        let [objects, regeneration_allowed] = self.action(ActionKind::DestroyObjects)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "object set and regeneration policy",
            ));
        };
        let mut base_objects = *objects;
        let mana_value = if let Some((inputs, maximum)) =
            self.program
                .operations
                .iter()
                .find_map(|operation| match operation {
                    Operation::Select {
                        out,
                        selector: SelectorKind::ObjectsInSetByManaValue,
                        inputs,
                        maximum,
                    } if *out == base_objects => Some((inputs.as_slice(), *maximum)),
                    _ => None,
                }) {
            let [base, any, comparison, bound] = inputs else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "bounded mana-value selection operands",
                ));
            };
            if maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
                || self.boolean(*any)?
                || self.integer(*comparison)?
                    != i64::from(vizier_rules::IntegerComparison::LessThanOrEqual.tag())
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "bounded mana-value selection",
                ));
            }
            let bound = u32::try_from(self.integer(*bound)?)
                .map_err(|_| RulesTextErrorKind::InvalidProgramShape("mana-value bound"))?;
            base_objects = *base;
            Some(bound)
        } else {
            None
        };
        let tapped_for_ability_this_turn = self.program.operations.iter().find_map(|operation| {
            let Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetTappedForAbilityThisTurn,
                inputs,
                ..
            } = operation
            else {
                return None;
            };
            (*out == base_objects)
                .then_some(inputs.as_slice())
                .and_then(|inputs| match inputs {
                    [base, _source] => Some(*base),
                    _ => None,
                })
        });
        if let Some(base) = tapped_for_ability_this_turn {
            base_objects = base;
        }
        let mut required_subtypes = Vec::new();
        while let Some((base, subtype)) = self.program.operations.iter().find_map(|operation| {
            let Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetWithSubtype,
                inputs,
                ..
            } = operation
            else {
                return None;
            };
            if *out != base_objects {
                return None;
            }
            let [base, subtype] = inputs.as_slice() else {
                return None;
            };
            let value = self.program.operations.iter().find_map(|operation| {
                matches!(
                    operation,
                    Operation::ConstSubtype { out, .. } if out == subtype
                )
                .then(|| match operation {
                    Operation::ConstSubtype { value, .. } => value.clone(),
                    _ => unreachable!(),
                })
            })?;
            Some((*base, value))
        }) {
            base_objects = base;
            required_subtypes.push(subtype);
        }
        required_subtypes.reverse();
        let (region, mask, color, selector) = if !required_subtypes.is_empty()
            && let Some(region) = self.program.operations.iter().find_map(|operation| {
                let Operation::Select {
                    out,
                    selector: SelectorKind::ObjectsInRegion,
                    inputs,
                    ..
                } = operation
                else {
                    return None;
                };
                (*out == base_objects)
                    .then_some(inputs.as_slice())
                    .and_then(|inputs| (inputs.len() == 1).then(|| inputs[0]))
            }) {
            (region, None, None, SelectorKind::ObjectsInRegion)
        } else {
            self.program
                .operations
                .iter()
                .find_map(|operation| match operation {
                    Operation::Select {
                        out,
                        selector,
                        inputs,
                        ..
                    } if *out == base_objects
                        && matches!(
                            selector,
                            SelectorKind::ObjectsInRegionByCardType
                                | SelectorKind::ObjectsInRegionByCardTypeWithoutColor
                                | SelectorKind::ObjectsInRegionByBasicLandType
                        ) =>
                    {
                        match (selector, inputs.as_slice()) {
                            (
                                SelectorKind::ObjectsInRegionByCardType
                                | SelectorKind::ObjectsInRegionByBasicLandType,
                                [region, mask],
                            ) => Some((*region, Some(*mask), None, *selector)),
                            (
                                SelectorKind::ObjectsInRegionByCardTypeWithoutColor,
                                [region, mask, color],
                            ) => Some((*region, Some(*mask), Some(*color), *selector)),
                            _ => None,
                        }
                    }
                    Operation::Select {
                        out,
                        selector: SelectorKind::ObjectsInSetWithColor,
                        inputs,
                        ..
                    } if *out == base_objects => {
                        let [base, mask] = inputs.as_slice() else {
                            return None;
                        };
                        self.program.operations.iter().find_map(|base_operation| {
                            if let Operation::Select {
                                out,
                                selector: SelectorKind::ObjectsInRegion,
                                inputs,
                                ..
                            } = base_operation
                                && *out == *base
                                && inputs.len() == 1
                            {
                                Some((
                                    inputs[0],
                                    Some(*mask),
                                    None,
                                    SelectorKind::ObjectsInSetWithColor,
                                ))
                            } else {
                                None
                            }
                        })
                    }
                    _ => None,
                })
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "battlefield card-type selection",
                ))?
        };
        let is_battlefield = self.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ResolveRegion {
                    out,
                    kind: RegionKind::Battlefield,
                    owner: None,
                } if *out == region
            )
        });
        if !is_battlefield {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "battlefield object selection",
            ));
        }
        let selector = self.decode_destroy_selector(
            selector,
            mask,
            color,
            required_subtypes,
            tapped_for_ability_this_turn.is_some(),
        )?;
        let selector = match (selector, mana_value) {
            (DecodedDestroySelector::PermanentTypes(types), Some(maximum)) => {
                DecodedDestroySelector::PermanentTypesAtMostManaValue(types, maximum)
            }
            (selector, None) => selector,
            (_, Some(_)) => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "mana-value filtered permanent types",
                ));
            }
        };
        Ok(DecodedDestroyObjects {
            selector,
            regeneration_allowed: self.boolean(*regeneration_allowed)?,
        })
    }

    fn decode_destroy_selector(
        &self,
        selector: SelectorKind,
        mask: Option<vizier_rules::Register>,
        color: Option<vizier_rules::Register>,
        required_subtypes: Vec<String>,
        tapped_for_ability_this_turn: bool,
    ) -> Result<DecodedDestroySelector, RulesTextErrorKind> {
        Ok(match selector {
            SelectorKind::ObjectsInRegion => {
                if required_subtypes.is_empty() {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "registered permanent subtype",
                    ));
                }
                if tapped_for_ability_this_turn {
                    DecodedDestroySelector::PermanentSubtypesTappedForAbilityThisTurn(
                        required_subtypes,
                    )
                } else {
                    DecodedDestroySelector::PermanentSubtypes(required_subtypes)
                }
            }
            SelectorKind::ObjectsInRegionByCardType => {
                let mask = u8::try_from(self.integer(mask.ok_or(
                    RulesTextErrorKind::InvalidProgramShape("registered permanent-type mask"),
                )?)?)
                .map_err(|_| {
                    RulesTextErrorKind::InvalidProgramShape("registered permanent-type mask")
                })?;
                let types = PermanentType::ALL
                    .into_iter()
                    .filter(|permanent_type| mask & permanent_type.runtime_bit() != 0)
                    .collect::<Vec<_>>();
                if types.is_empty() || mask & !0b1111 != 0 {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "registered permanent-type mask",
                    ));
                }
                if required_subtypes.is_empty() {
                    DecodedDestroySelector::PermanentTypes(types)
                } else {
                    DecodedDestroySelector::PermanentTypesWithSubtypes(types, required_subtypes)
                }
            }
            SelectorKind::ObjectsInRegionByCardTypeWithoutColor => {
                let mask = u8::try_from(self.integer(mask.ok_or(
                    RulesTextErrorKind::InvalidProgramShape("registered permanent-type mask"),
                )?)?)
                .map_err(|_| {
                    RulesTextErrorKind::InvalidProgramShape("registered permanent-type mask")
                })?;
                if !required_subtypes.is_empty() {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "destroy-all subtype and excluded color",
                    ));
                }
                let color = color.ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "registered excluded-color operand",
                ))?;
                let color_value = self.integer(color)?;
                let color = ManaColor::ALL
                    .into_iter()
                    .find(|candidate| i64::from(candidate.runtime_bit()) == color_value)
                    .ok_or(RulesTextErrorKind::InvalidProgramShape(
                        "registered excluded-color operand",
                    ))?;
                let types = PermanentType::ALL
                    .into_iter()
                    .filter(|permanent_type| mask & permanent_type.runtime_bit() != 0)
                    .collect::<Vec<_>>();
                if types.is_empty() || mask & !0b1111 != 0 {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "registered permanent-type mask",
                    ));
                }
                DecodedDestroySelector::PermanentTypesWithoutColor(types, color)
            }
            SelectorKind::ObjectsInRegionByBasicLandType => {
                let mask = u8::try_from(self.integer(mask.ok_or(
                    RulesTextErrorKind::InvalidProgramShape("registered basic-land-type mask"),
                )?)?)
                .map_err(|_| {
                    RulesTextErrorKind::InvalidProgramShape("registered basic-land-type mask")
                })?;
                if !required_subtypes.is_empty() {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "destroy-all basic land subtype",
                    ));
                }
                let types = BasicLandType::ALL
                    .into_iter()
                    .filter(|land_type| mask & land_type.runtime_bit() != 0)
                    .collect::<Vec<_>>();
                if types.is_empty() || mask & !0b1_1111 != 0 {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "registered basic-land-type mask",
                    ));
                }
                DecodedDestroySelector::BasicLandTypes(types)
            }
            SelectorKind::ObjectsInSetWithColor => {
                if !required_subtypes.is_empty() {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "destroy-all subtype and color",
                    ));
                }
                let mask = u8::try_from(self.integer(mask.ok_or(
                    RulesTextErrorKind::InvalidProgramShape("registered permanent color"),
                )?)?)
                .map_err(|_| {
                    RulesTextErrorKind::InvalidProgramShape("registered permanent color")
                })?;
                DecodedDestroySelector::PermanentColor(ManaColor::from_runtime_bit(mask).ok_or(
                    RulesTextErrorKind::InvalidProgramShape("registered permanent color"),
                )?)
            }
            _ => unreachable!(),
        })
    }

    pub(crate) fn destroy_related_objects(
        &self,
        relation_kind: ObjectRelationKind,
    ) -> Result<bool, RulesTextErrorKind> {
        let [objects, regeneration_allowed] = self.action(ActionKind::DestroyObjects)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "related object set and regeneration policy",
            ));
        };
        let (subject, relation) = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::Select {
                    out,
                    selector: SelectorKind::RelatedObjectsOfObject,
                    inputs,
                    ..
                } if *out == *objects => {
                    let [subject, relation] = inputs.as_slice() else {
                        return None;
                    };
                    Some((*subject, *relation))
                }
                _ => None,
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "typed related-object selection",
            ))?;
        if subject.value_type != ValueType::Object
            || !self.program.parameters.contains(&subject)
            || ObjectRelationKind::from_runtime_tag(self.integer(relation)?) != Some(relation_kind)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "related-object subject and relation kind",
            ));
        }
        self.boolean(*regeneration_allowed)
    }

    pub(crate) fn zone_move_target(&self) -> Result<AbilityZone, RulesTextErrorKind> {
        let (target, destination) = if let Ok(inputs) = self.action(ActionKind::RelocateObject) {
            let [
                target,
                destination,
                _player,
                _ability,
                _ordinal,
                grant,
                exile,
            ] = inputs
            else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "targeted movement operands",
                ));
            };
            if self.boolean(*grant)? || self.boolean(*exile)? {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "movement without successor effects",
                ));
            }
            (target, destination)
        } else if let Ok(inputs) = self.action(ActionKind::CounteredObjectRelocation) {
            let [
                target,
                destination,
                _player,
                _ability,
                _ordinal,
                grant,
                exile,
                _counter,
                _counter_amount,
                counter_enabled,
            ] = inputs
            else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "countered targeted movement operands",
                ));
            };
            if self.boolean(*grant)? || self.boolean(*exile)? || self.boolean(*counter_enabled)? {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "movement without successor effects",
                ));
            }
            (target, destination)
        } else {
            let [target, destination, _player] = self.proposal(ProposalKind::ZoneMove)? else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "moved object, destination, and resolving player",
                ));
            };
            (target, destination)
        };
        self.require_validated_target(*target)?;
        let mut destinations = self.program.operations.iter().filter_map(|operation| {
            if let Operation::ResolveRegion { out, kind, .. } = operation
                && *out == *destination
            {
                return Some(region_zone(*kind));
            }
            None
        });
        let destination = destinations
            .next()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "typed zone-move destination",
            ))?;
        if destinations.next().is_some() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "unique zone-move destination",
            ));
        }
        Ok(destination)
    }
}
