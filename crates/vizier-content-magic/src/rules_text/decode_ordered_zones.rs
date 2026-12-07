use vizier_rules::{
    ActionKind, Operation, ProgramKind, ProposalKind, QueryKind, RegionKind, SelectorKind,
    ValueType,
};

use super::{ProgramDecoder, RulesTextErrorKind};

#[cfg(test)]
#[path = "decode_scry_trigger_tests.rs"]
mod scry_trigger_tests;
#[cfg(test)]
#[path = "decode_surveil_trigger_tests.rs"]
mod surveil_trigger_tests;
#[cfg(test)]
pub(crate) use scry_trigger_tests::trigger_scry_decoding_requires_the_controllers_library_as_destination;

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn scry_count(
        &self,
        draw_first: bool,
    ) -> Result<u16, RulesTextErrorKind> {
        let [controller] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one scry controller parameter",
            ));
        };
        self.require_player_parameter(*controller)?;
        if !matches!(
            self.program.kind,
            ProgramKind::Resolution | ProgramKind::TriggerResolution
        ) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "scry resolution program",
            ));
        }
        let [chooser, library, count, destination] =
            self.unique_action(ActionKind::ReorderRegionTop)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "scry library action operands",
            ));
        };
        if chooser != controller
            || library != destination
            || !self.resolves_region(*library, RegionKind::Library, Some(*controller))
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "scry uses its controller's library",
            ));
        }
        if draw_first {
            let [player, cards] = self.unique_proposal(ProposalKind::Draw)? else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "draw one before scry",
                ));
            };
            if player != controller || self.integer(*cards)? != 1 {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "controller draws one before scry",
                ));
            }
        }
        let count = u16::try_from(self.integer(*count)?)
            .map_err(|_| RulesTextErrorKind::InvalidProgramShape("bounded scry count"))?;
        (count > 0)
            .then_some(count)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "positive scry count",
            ))
    }
    pub(in crate::rules_text) fn surveil_count(&self) -> Result<u16, RulesTextErrorKind> {
        let action_position = |kind| {
            self.program.operations.iter().position(|operation| {
            matches!(operation, Operation::ApplyAction { kind: actual, .. } if *actual == kind)
        })
        };
        if !matches!((action_position(ActionKind::InspectLibraryTop), action_position(ActionKind::ReorderRegionTop)),
            (Some(inspect), Some(reorder)) if inspect < reorder)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "inspect before surveil movement",
            ));
        }
        let [controller] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "surveil controller",
            ));
        };
        self.require_player_parameter(*controller)?;
        if !matches!(
            self.program.kind,
            ProgramKind::Resolution | ProgramKind::TriggerResolution
        ) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "surveil resolution",
            ));
        }
        let [viewer, owner, inspected] = self.unique_action(ActionKind::InspectLibraryTop)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "surveil inspection",
            ));
        };
        let [chooser, source, count, destination] =
            self.unique_action(ActionKind::ReorderRegionTop)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape("surveil movement"));
        };
        if viewer != controller
            || owner != controller
            || chooser != controller
            || inspected != count
            || !self.resolves_region(*source, RegionKind::Library, Some(*controller))
            || !self.resolves_region(*destination, RegionKind::Graveyard, Some(*controller))
        {
            return Err(RulesTextErrorKind::InvalidProgramShape("surveil operands"));
        }
        let amount = u16::try_from(self.integer(*count)?)
            .map_err(|_| RulesTextErrorKind::InvalidProgramShape("surveil count"))?;
        (amount > 0)
            .then_some(amount)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "positive surveil count",
            ))
    }

    pub(in crate::rules_text) fn choose_top_region_object_to_hand_and_reorder(
        &self,
        expected_count: u16,
    ) -> Result<(), RulesTextErrorKind> {
        let [controller] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one library-choice controller parameter",
            ));
        };
        self.require_player_parameter(*controller)?;
        if self.program.kind != ProgramKind::Resolution {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "library-choice resolution program",
            ));
        }
        let [action_controller, source, count, destination] =
            self.unique_action(ActionKind::ReorderRegionTop)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one top-library choice action",
            ));
        };
        let count_value = self.integer(*count)?;
        if action_controller != controller
            || count_value != i64::from(expected_count)
            || !self.resolves_region(*source, RegionKind::Library, Some(*controller))
            || !self.resolves_region(*destination, RegionKind::Hand, Some(*controller))
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "top-library choice action operands",
            ));
        }
        Ok(())
    }

    pub(in crate::rules_text) fn move_hand_cards_to_library_in_chosen_order(
        &self,
    ) -> Result<u16, RulesTextErrorKind> {
        let [player, ability] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target player and ability parameters",
            ));
        };
        self.require_player_parameter(*player)?;
        if ability.value_type != ValueType::Ability || self.program.kind != ProgramKind::Resolution
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "resolution ability parameter",
            ));
        }
        let [decision_player, hand, library, count] =
            self.unique_action(ActionKind::OrderRegionCardsIntoRegion)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "ordered hand movement operands",
            ));
        };
        if decision_player != player
            || !self.resolves_region(*hand, RegionKind::Hand, Some(*player))
            || !self.resolves_region(*library, RegionKind::Library, Some(*player))
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target player orders cards from hand into their library",
            ));
        }
        let count = self.integer(*count).and_then(|count| {
            u16::try_from(count).map_err(|_| {
                RulesTextErrorKind::InvalidProgramShape("positive ordered hand movement count")
            })
        })?;
        (count > 0)
            .then_some(count)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "positive ordered hand movement count",
            ))
    }

    pub(in crate::rules_text) fn repeated_opponent_graveyard_choice(
        &self,
    ) -> Result<crate::ManaKind, RulesTextErrorKind> {
        let [chooser, controller] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "repeated-graveyard chooser and controller parameters",
            ));
        };
        self.require_player_parameter(*chooser)?;
        self.require_player_parameter(*controller)?;
        if self.program.kind != ProgramKind::Resolution {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "repeated-graveyard resolution program",
            ));
        }
        let [
            action_chooser,
            action_controller,
            graveyard,
            hand,
            mana_kind,
            mana_amount,
        ] = self.unique_action(ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "repeated-graveyard action operands",
            ));
        };
        if action_chooser != chooser
            || action_controller != controller
            || !self.resolves_region(*graveyard, RegionKind::Graveyard, Some(*controller))
            || !self.resolves_region(*hand, RegionKind::Hand, Some(*controller))
            || self.integer(*mana_amount)? != 1
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "repeated-graveyard owner and chooser",
            ));
        }
        self.mana_kind(*mana_kind)
    }

    pub(in crate::rules_text) fn move_selected_region_then_shuffle(
        &self,
        source_kind: RegionKind,
        destination_kind: RegionKind,
        destination_uses_object_owner: bool,
    ) -> Result<(), RulesTextErrorKind> {
        let [controller, objects] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "controller and selected-object parameters",
            ));
        };
        if controller.value_type != ValueType::Player
            || objects.value_type != ValueType::ObjectSet
            || self.program.kind != ProgramKind::Resolution
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed selected-region resolution parameters",
            ));
        }
        let [shuffle_player] = self.unique_action(ActionKind::ShuffleLibrary)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one selected-region shuffle player",
            ));
        };
        if shuffle_player != controller {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "selected-region controller shuffles",
            ));
        }
        let source = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::ResolveRegion {
                    out,
                    kind,
                    owner: Some(owner),
                } if *kind == source_kind && owner == controller => Some(*out),
                _ => None,
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "selected-object source region",
            ))?;
        let shared_destination = (!destination_uses_object_owner)
            .then(|| {
                self.program
                    .operations
                    .iter()
                    .find_map(|operation| match operation {
                        Operation::ResolveRegion {
                            out,
                            kind,
                            owner: None,
                        } if *kind == destination_kind => Some(*out),
                        _ => None,
                    })
                    .ok_or(RulesTextErrorKind::InvalidProgramShape(
                        "shared selected-object destination",
                    ))
            })
            .transpose()?;
        let simultaneous = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::Simultaneous { operations, .. } => Some(operations.as_slice()),
                _ => None,
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "simultaneous selected-object movement",
            ))?;
        let [
            Operation::ForEach {
                collection,
                item,
                operations,
                ..
            },
        ] = simultaneous
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "bounded selected-object iteration",
            ));
        };
        if collection != objects {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "iterate selected objects",
            ));
        }
        let [
            Operation::Query {
                out: present,
                kind: QueryKind::ObjectInRegion,
                inputs: presence_inputs,
            },
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
        ] = operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "selected object remains in source region",
            ));
        };
        if presence_inputs.as_slice() != [*item, source]
            || condition != present
            || !else_operations.is_empty()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "guard selected movement by source membership",
            ));
        }
        let (target, destination) = if destination_uses_object_owner {
            let [
                Operation::Query {
                    out: owner,
                    kind: QueryKind::ObjectOwner,
                    inputs: owner_inputs,
                },
                Operation::ResolveRegion {
                    out: destination,
                    kind,
                    owner: Some(destination_owner),
                },
                Operation::AsTarget { out: target, input },
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs: move_inputs,
                },
            ] = then_operations.as_slice()
            else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "selected object moves to owner region",
                ));
            };
            if owner_inputs.as_slice() != [*item]
                || destination_owner != owner
                || *kind != destination_kind
                || input != item
                || move_inputs.as_slice() != [*target, *destination, *controller]
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "owner-region selected movement operands",
                ));
            }
            (*target, *destination)
        } else {
            let [
                Operation::AsTarget { out: target, input },
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs: move_inputs,
                },
            ] = then_operations.as_slice()
            else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "selected object moves to shared region",
                ));
            };
            let destination = shared_destination.expect("checked shared destination");
            if input != item || move_inputs.as_slice() != [*target, destination, *controller] {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "shared-region selected movement operands",
                ));
            }
            (*target, destination)
        };
        if target.value_type != ValueType::Target || destination.value_type != ValueType::Region {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed selected-object movement operands",
            ));
        }
        Ok(())
    }

    pub(in crate::rules_text) fn move_target_group_to_library_in_chosen_order(
        &self,
    ) -> Result<u16, RulesTextErrorKind> {
        let [player, ability] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target player and ability parameters",
            ));
        };
        self.require_player_parameter(*player)?;
        if ability.value_type != ValueType::Ability || self.program.kind != ProgramKind::Resolution
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "resolution ability parameter",
            ));
        }
        let [decision_player, targets, destination] =
            self.unique_action(ActionKind::MoveTargetsToRegionInChosenOrder)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "ordered target movement operands",
            ));
        };
        if decision_player != player
            || !self.resolves_region(*destination, RegionKind::Library, Some(*player))
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target player orders cards into their library",
            ));
        }
        let group = self
            .program
            .operations
            .iter()
            .find_map(|operation| {
                let Operation::Select {
                    out,
                    selector: SelectorKind::LegalTargetsInGroup,
                    inputs,
                    ..
                } = operation
                else {
                    return None;
                };
                let [selected_ability, group] = inputs.as_slice() else {
                    return None;
                };
                (*out == *targets && *selected_ability == *ability).then_some(*group)
            })
            .and_then(|group| self.core.integers().get(&group).copied())
            .and_then(|group| u16::try_from(group).ok())
            .filter(|group| *group != 0)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "bounded selected target group",
            ))?;
        Ok(group)
    }

    pub(in crate::rules_text) fn move_owned_region_to_library_then_shuffle(
        &self,
        source_kind: RegionKind,
    ) -> Result<(), RulesTextErrorKind> {
        let [player] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one region owner parameter",
            ));
        };
        let [shuffle_player] = self.unique_action(ActionKind::ShuffleLibrary)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one library shuffle player",
            ));
        };
        self.require_player_parameter(*player)?;
        if player != shuffle_player || self.program.kind != ProgramKind::Resolution {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "region owner also shuffles their library",
            ));
        }
        let (source, objects, destination) = self
            .program
            .operations
            .iter()
            .find_map(|operation| {
                let Operation::Select {
                    out: objects,
                    selector: SelectorKind::ObjectsInRegion,
                    inputs,
                    ..
                } = operation
                else {
                    return None;
                };
                let [source] = inputs.as_slice() else {
                    return None;
                };
                let destination = self.program.operations.iter().find_map(|candidate| {
                    let Operation::Simultaneous { operations, .. } = candidate else {
                        return None;
                    };
                    let [
                        Operation::ForEach {
                            collection,
                            item,
                            operations,
                            ..
                        },
                    ] = operations.as_slice()
                    else {
                        return None;
                    };
                    let [
                        Operation::AsTarget { out: target, input },
                        Operation::ProposeEvent {
                            kind: ProposalKind::ZoneMove,
                            inputs,
                        },
                    ] = operations.as_slice()
                    else {
                        return None;
                    };
                    let [proposal_target, destination, controller] = inputs.as_slice() else {
                        return None;
                    };
                    (*collection == *objects
                        && *input == *item
                        && *proposal_target == *target
                        && *controller == *player)
                        .then_some(*destination)
                })?;
                Some((*source, *objects, destination))
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "bounded simultaneous region movement",
            ))?;
        if objects.value_type != ValueType::ObjectSet
            || !self.resolves_region(source, source_kind, Some(*player))
            || !self.resolves_region(destination, RegionKind::Library, Some(*player))
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "owned source region moved into own library",
            ));
        }
        Ok(())
    }
}
