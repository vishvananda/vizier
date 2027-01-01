//! Decode scalar answers by their typed data flow, including the ordered effects.
use super::{ProgramDecoder, RulesTextErrorKind};
use vizier_rules::{
    ActionKind, DecisionKind, DurationKind, Operation, ProposalKind, QueryKind, RegionKind,
    SelectorKind, ValueType,
};

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn named_library_consultation(
        &self,
    ) -> Result<i64, RulesTextErrorKind> {
        let invalid = || {
            RulesTextErrorKind::InvalidProgramShape("named library consultation choice and count")
        };
        let [player] = self.program.parameters.as_slice() else {
            return Err(invalid());
        };
        let [
            Operation::Select {
                out: options,
                selector: SelectorKind::CardNameOptions,
                inputs: option_inputs,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Choose {
                out: chosen,
                player: chooser,
                options: choice_options,
                kind: DecisionKind::NameCard,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ConstInt { out: count, value },
            Operation::ApplyAction {
                kind: ActionKind::ConsultLibraryForNamedCard,
                inputs,
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(invalid());
        };
        if self.program.kind != vizier_rules::ProgramKind::Resolution
            || self.program.version != vizier_rules::IR_VERSION
            || self.program.continuation_version != vizier_rules::CONTINUATION_VERSION
            || !self.program.captures.is_empty()
            || player.value_type != ValueType::Player
            || options.value_type != ValueType::DecisionOptionSet
            || chosen.value_type != ValueType::CardName
            || count.value_type != ValueType::Int
            || !option_inputs.is_empty()
            || chooser != player
            || choice_options != options
            || inputs != &[*player, *chosen, *count]
            || *value < 0
        {
            return Err(invalid());
        }
        Ok(*value)
    }

    pub(in crate::rules_text) fn target_color_choice(&self) -> Result<(), RulesTextErrorKind> {
        let invalid = || {
            RulesTextErrorKind::InvalidProgramShape(
                "target color choice and permanent continuous effect",
            )
        };
        let [target, player, ability] = self.program.parameters.as_slice() else {
            return Err(invalid());
        };
        let [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            Operation::Select {
                out: options,
                selector: SelectorKind::ColorOptions,
                inputs,
                maximum: 5,
            },
            Operation::Choose {
                out: chosen,
                player: chooser,
                options: choice_options,
                kind: DecisionKind::Color,
                continuation_slot: 0,
                maximum: 1,
            },
            tail @ ..,
        ] = self.program.operations.as_slice()
        else {
            return Err(invalid());
        };
        // The checked-in comparison pack still records this value on the target.
        let tail = match tail {
            [
                Operation::ProposeEvent {
                    kind: ProposalKind::RecordChosenValue,
                    inputs,
                },
                rest @ ..,
            ] if inputs == &[*target, *chosen] => rest,
            _ => tail,
        };
        let [
            Operation::Capture {
                capture_tag: target_capture,
                value: captured_target,
            },
            Operation::Capture {
                capture_tag: color_capture,
                value: captured_color,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::Permanent,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: action_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = tail
        else {
            return Err(invalid());
        };
        if self.program.kind != vizier_rules::ProgramKind::Resolution
            || target.value_type != ValueType::Target
            || player.value_type != ValueType::Player
            || ability.value_type != ValueType::Ability
            || validated != target
            || !inputs.is_empty()
            || player != chooser
            || options != choice_options
            || chosen.value_type != ValueType::Color
            || *target_capture != 0
            || captured_target != target
            || *color_capture != 1
            || captured_color != chosen
            || action_inputs != &[*ability, *duration]
        {
            return Err(invalid());
        }
        self.require_capture(0, ValueType::Target)?;
        self.require_capture(1, ValueType::Color)?;
        Ok(())
    }

    pub(in crate::rules_text) fn source_color_choice(&self) -> Result<(), RulesTextErrorKind> {
        let invalid =
            || RulesTextErrorKind::InvalidProgramShape("counter followed by a typed color choice");
        let [source, player] = self.program.parameters.as_slice() else {
            return Err(invalid());
        };
        let [
            Operation::ConstInt {
                out: counter,
                value: counter_kind,
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: counter_inputs,
            },
            Operation::Select {
                out: options,
                selector: SelectorKind::ColorOptions,
                inputs,
                maximum: 5,
            },
            Operation::Choose {
                out: chosen,
                player: chooser,
                options: choice_options,
                kind: DecisionKind::Color,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::RecordChosenValue,
                inputs: record_inputs,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(invalid());
        };
        if source.value_type != ValueType::Target
            || player.value_type != ValueType::Player
            || chosen.value_type != ValueType::Color
            || *counter_kind != crate::CounterKind::Sleight.runtime_tag()
            || counter_inputs != &[*source, *counter, *amount]
            || !inputs.is_empty()
            || player != chooser
            || options != choice_options
            || record_inputs != &[*source, *chosen]
        {
            return Err(invalid());
        }
        Ok(())
    }

    pub(in crate::rules_text) fn card_name_reveal_top_card(
        &self,
    ) -> Result<Option<i64>, RulesTextErrorKind> {
        let invalid = || {
            RulesTextErrorKind::InvalidProgramShape(
                "named top-card comparison and ordered movement",
            )
        };
        let [player] = self.program.parameters.as_slice() else {
            return Err(invalid());
        };
        let [
            Operation::Select {
                out: options,
                selector: SelectorKind::CardNameOptions,
                inputs: option_inputs,
                ..
            },
            Operation::Choose {
                out: chosen,
                player: chooser,
                options: choice_options,
                kind: DecisionKind::NameCard,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(library_owner),
            },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::Select {
                out: cards,
                selector: SelectorKind::TopObjectsInRegion,
                inputs: top_inputs,
                maximum: 1,
            },
            Operation::Select {
                out: viewers,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: viewer_inputs,
                ..
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Reveal,
                inputs: reveal_inputs,
            },
            Operation::ResolveRegion {
                out: hand,
                kind: RegionKind::Hand,
                owner: Some(hand_owner),
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(graveyard_owner),
            },
            damage @ ..,
            Operation::ForEach {
                collection,
                item,
                maximum: 1,
                operations,
                ..
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(invalid());
        };
        let [
            Operation::Query {
                out: matches,
                kind: QueryKind::ObjectHasCardName,
                inputs: comparison_inputs,
            },
            Operation::AsTarget {
                out: target,
                input: target_input,
            },
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
        ] = operations.as_slice()
        else {
            return Err(invalid());
        };
        if player.value_type != ValueType::Player
            || chosen.value_type != ValueType::CardName
            || !option_inputs.is_empty()
            || options != choice_options
            || chooser != player
            || library_owner != player
            || hand_owner != player
            || graveyard_owner != player
            || top_inputs != &[*library, *count]
            || !viewer_inputs.is_empty()
            || reveal_inputs != &[*cards, *viewers]
            || collection != cards
            || comparison_inputs != &[*item, *chosen]
            || target_input != item
            || condition != matches
        {
            return Err(invalid());
        }
        if *then_operations
            != [Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![*target, *hand, *player],
            }]
        {
            return Err(invalid());
        }
        let [
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: moved,
            },
            tail @ ..,
        ] = else_operations.as_slice()
        else {
            return Err(invalid());
        };
        if moved != &[*target, *graveyard, *player] {
            return Err(invalid());
        }
        match (damage, tail) {
            ([], []) => Ok(None),
            (
                [Operation::ConstInt { out, value }],
                [
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        inputs,
                    },
                ],
            ) if *value >= 0 && inputs == &[*player, *out] => Ok(Some(*value)),
            _ => Err(invalid()),
        }
    }
}
