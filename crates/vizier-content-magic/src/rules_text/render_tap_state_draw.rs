use vizier_rules::{
    ActionKind, DecisionKind, Operation, ProgramKind, ProposalKind, SelectorKind, ValueType,
};

use super::super::fragments::{TokenBuilder, target_phrase};
use super::super::token::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::AbilityDefinition;

impl RulesTextRenderer<'_> {
    pub(super) fn render_tap_state_choice_then_draw(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let [target_definition] = ability.targets.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one target for tap-state choice",
            ));
        };
        let program = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "tap-state choice followed by draw resolution",
            ))?;
        if program.kind != ProgramKind::Resolution {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "tap-state choice followed by draw resolution",
            ));
        }
        let [
            Operation::ValidateTarget {
                target: validated_target,
                target_spec: 1,
            },
            Operation::ConstBool {
                out: tapped_value,
                value: true,
            },
            Operation::ConstBool {
                out: untapped_value,
                value: false,
            },
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: select_inputs,
                maximum: 2,
            },
            Operation::Choose {
                out: tap_choice,
                player: tap_player,
                options: tap_options,
                kind: DecisionKind::Boolean,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::If {
                condition: tap_condition,
                then_operations: tap_branch,
                else_operations: untap_operations,
            },
            Operation::ConstInt {
                out: draw_count,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: draw_inputs,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "validated tap-state choice followed by draw",
            ));
        };
        let [
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: tap_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] = tap_branch.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "tap choice state action",
            ));
        };
        let [tap_target, tap_value] = tap_inputs.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "tap choice target and state",
            ));
        };
        let [
            Operation::Select {
                out: untap_options,
                selector: SelectorKind::BooleanOptions,
                inputs: untap_select_inputs,
                maximum: 2,
            },
            Operation::Choose {
                out: untap_choice,
                player: untap_player,
                options: untap_option_set,
                kind: DecisionKind::Boolean,
                continuation_slot: 1,
                maximum: 1,
            },
            Operation::If {
                condition: untap_condition,
                then_operations: untap_action_operations,
                else_operations: untap_else_branch,
            },
        ] = untap_operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "optional untap choice branch",
            ));
        };
        let [
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: untap_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] = untap_action_operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "untap choice state action",
            ));
        };
        let [untap_target, untap_value] = untap_inputs.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "untap choice target and state",
            ));
        };
        if !select_inputs.is_empty()
            || !untap_select_inputs.is_empty()
            || !untap_else_branch.is_empty()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "boolean options and decline branch",
            ));
        }
        let [player, draw_register] = draw_inputs.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "draw player and count",
            ));
        };
        let [target_parameter, player_parameter] = program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "tap-state draw parameters",
            ));
        };
        if validated_target != target_parameter
            || tap_target != target_parameter
            || untap_target != target_parameter
            || tap_value != tapped_value
            || untap_value != untapped_value
            || tap_choice != tap_condition
            || untap_choice != untap_condition
            || tap_player != player_parameter
            || untap_player != player_parameter
            || options != tap_options
            || untap_options != untap_option_set
            || player != player_parameter
            || player.value_type != ValueType::Player
            || *draw_register != *draw_count
            || target_parameter.value_type != ValueType::Target
            || tap_choice.value_type != ValueType::Bool
            || untap_choice.value_type != ValueType::Bool
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "validated optional tap-state choices followed by draw",
            ));
        }

        let mut output = TokenBuilder::default();
        output.text("You may tap or untap target ");
        output.extend(target_phrase(self.catalog, target_definition)?);
        output.text(".\nDraw a card.");
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: output.finish(),
        })
    }
}
