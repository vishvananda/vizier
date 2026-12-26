use vizier_rules::{ActionKind, DurationKind, Operation, SelectorKind, ValueType};

use super::{ProgramDecoder, RulesTextErrorKind};
use crate::rules_text::fragments::TokenBuilder;

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn action_duration(
        &self,
        action: ActionKind,
        input: usize,
    ) -> Result<DurationKind, RulesTextErrorKind> {
        let register = self.unique_action(action)?.get(input).copied().ok_or(
            RulesTextErrorKind::InvalidProgramShape("typed action duration input"),
        )?;
        self.core.durations().get(&register).cloned().ok_or(
            RulesTextErrorKind::InvalidProgramShape("constant typed action duration"),
        )
    }

    pub(in crate::rules_text) fn require_continuous_effect(
        &self,
        duration: &DurationKind,
    ) -> Result<(), RulesTextErrorKind> {
        if &self.continuous_effect_duration()? != duration {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed continuous-effect duration",
            ));
        }
        Ok(())
    }

    pub(in crate::rules_text) fn continuous_effect_duration(
        &self,
    ) -> Result<DurationKind, RulesTextErrorKind> {
        let [ability, duration_register] = self.continuous_effect_action_inputs()?;
        if ability.value_type != ValueType::Ability
            || !self.program.parameters.contains(&ability)
            || !self.core.durations().contains_key(&duration_register)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed continuous-effect duration",
            ));
        }
        Ok(self
            .core
            .durations()
            .get(&duration_register)
            .expect("validated duration register")
            .clone())
    }

    pub(in crate::rules_text) fn legal_targets_continuous_effect(
        &self,
        capture_tag: u16,
        duration: &DurationKind,
    ) -> Result<(), RulesTextErrorKind> {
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
            Operation::ForEach {
                collection,
                item,
                maximum: iteration_maximum,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "legal-target iteration and continuous effect",
            ));
        };
        if ability.value_type != ValueType::Ability
            || inputs.as_slice() != [*ability]
            || collection != targets
            || maximum != iteration_maximum
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "bounded legal-target selection",
            ));
        }
        let [
            Operation::Capture {
                capture_tag: program_capture_tag,
                value: program_capture_target,
            },
            Operation::ConstDuration {
                out: duration_register,
                value: captured_duration,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: action_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] = operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target capture and continuous effect",
            ));
        };
        if *program_capture_tag != capture_tag
            || *program_capture_target != *item
            || program_capture_target.value_type != ValueType::Target
            || captured_duration != duration
            || action_inputs.as_slice() != [*ability, *duration_register]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target-set continuous effect inputs",
            ));
        }
        Ok(())
    }
}

pub(in crate::rules_text) fn append_duration_suffix(
    output: &mut TokenBuilder,
    duration: &DurationKind,
) -> Result<(), RulesTextErrorKind> {
    output.text(" ");
    append_duration_words(output, duration, false)?;
    output.text(".");
    Ok(())
}

pub(in crate::rules_text) fn append_duration_prefix(
    output: &mut TokenBuilder,
    duration: &DurationKind,
) -> Result<(), RulesTextErrorKind> {
    append_duration_words(output, duration, true)?;
    output.text(", ");
    Ok(())
}

pub(in crate::rules_text) fn append_duration_words(
    output: &mut TokenBuilder,
    duration: &DurationKind,
    capitalized: bool,
) -> Result<(), RulesTextErrorKind> {
    output.text(if capitalized { "Until " } else { "until " });
    match duration {
        DurationKind::UntilNextTurn {
            player: vizier_rules::DurationPlayer::EffectController,
        } => output.text("your next turn"),
        DurationKind::UntilEndOfTurn => output.text("end of turn"),
        DurationKind::UntilEndOfCombat => output.text("end of combat"),
        DurationKind::UntilOccurrence(vizier_rules::DurationEvent::Planeswalk) => {
            output.text("a player planeswalks");
        }
        DurationKind::UntilOccurrence(vizier_rules::DurationEvent::CreatureSpellCast) => {
            output.text("a player casts a creature spell");
        }
        DurationKind::UntilOccurrence(vizier_rules::DurationEvent::SourceCardCastFromExile) => {
            output.text("this card is cast from exile");
        }
        DurationKind::UntilOccurrence(vizier_rules::DurationEvent::PlaneswalkAwayFromPlane) => {
            output.text("a player planeswalks away from a plane");
        }
        DurationKind::UntilNextStep {
            player: vizier_rules::DurationPlayer::EffectController,
            step: vizier_rules::DurationStep::Upkeep,
        } => output.text("your next upkeep"),
        DurationKind::UntilNextStep {
            player: vizier_rules::DurationPlayer::EffectController,
            step: vizier_rules::DurationStep::Cleanup,
        } => output.text("the end of your next turn"),
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "renderable continuous-effect duration",
            ));
        }
    }
    Ok(())
}
