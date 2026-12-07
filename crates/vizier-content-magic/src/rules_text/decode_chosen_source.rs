use crate::ManaColor;
use vizier_rules::{
    ActionKind, ChosenSourceFilterKind, DurationKind, Operation, QueryKind, ValueType,
};

use super::super::token::RulesTextErrorKind;
use super::ProgramDecoder;

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn attached_object_chosen_source_prevention(
        &self,
    ) -> Result<(), RulesTextErrorKind> {
        let [protected] = self.unique_action(ActionKind::ShieldObjectFromChosenSource)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attached-object chosen-source prevention target",
            ));
        };
        if protected.value_type != ValueType::Target
            || self.program.parameters.as_slice() != [*protected]
            || !self.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::ShieldObjectFromChosenSource,
                        inputs,
                        continuation_slot: Some(0),
                        item_bound: 1,
                    } if inputs.as_slice() == [*protected]
                )
            })
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attached-object chosen-source prevention program",
            ));
        }
        Ok(())
    }

    pub(in crate::rules_text) fn chosen_source_half_prevention(
        &self,
    ) -> Result<(), RulesTextErrorKind> {
        let [mode] = self.unique_action(ActionKind::SpecialDamagePrevention)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "chosen-source half-prevention filter",
            ));
        };
        if self.integer(*mode)? != vizier_rules::SPECIAL_PREVENTION_CHOSEN_SOURCE_HALF {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "chosen-source half-prevention filter",
            ));
        }
        Ok(())
    }

    pub(in crate::rules_text) fn flying_creature_prevention(
        &self,
    ) -> Result<(), RulesTextErrorKind> {
        let [mode] = self.unique_action(ActionKind::SpecialDamagePrevention)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "flying-creature prevention mode",
            ));
        };
        if self.integer(*mode)? != vizier_rules::SPECIAL_PREVENTION_FLYING_CREATURES {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "flying-creature prevention mode",
            ));
        }
        Ok(())
    }

    pub(in crate::rules_text) fn attacking_creatures_without_flying_prevention(
        &self,
    ) -> Result<(), RulesTextErrorKind> {
        let [player] =
            self.unique_action(ActionKind::InstallAttackingCreaturesWithoutFlyingDamagePrevention)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attacking-creatures-without-flying prevention operands",
            ));
        };
        if player.value_type != ValueType::Player || self.program.parameters.as_slice() != [*player]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attacking-creatures-without-flying prevention player",
            ));
        }
        Ok(())
    }

    pub(in crate::rules_text) fn target_mana_value_prevention(
        &self,
    ) -> Result<(), RulesTextErrorKind> {
        let [target] = self.unique_action(ActionKind::InstallObjectDamagePrevention)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "targeted damage prevention target",
            ));
        };
        let [ability, duration] = self.unique_action(ActionKind::CreateContinuousEffect)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target mana-value pump effect",
            ));
        };
        if target.value_type != ValueType::Target
            || ability.value_type != ValueType::Ability
            || duration.value_type != ValueType::Duration
            || self.action_duration(ActionKind::CreateContinuousEffect, 1)?
                != DurationKind::UntilEndOfTurn
            || !self.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::TargetManaValue,
                        inputs,
                        ..
                    } if inputs.as_slice() == [*target]
                )
            })
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "target mana-value prevention program",
            ));
        }
        Ok(())
    }

    pub(in crate::rules_text) fn source_damage_prevention(&self) -> Result<(), RulesTextErrorKind> {
        let [filter_kind, filter_mask, gain_life] =
            self.unique_action(ActionKind::CreateChosenSourceDamagePrevention)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-bound damage prevention filter",
            ));
        };
        if ChosenSourceFilterKind::from_runtime_tag(self.integer(*filter_kind)?)
            != Some(ChosenSourceFilterKind::Source)
            || self.integer(*filter_mask)? != 0
            || self.boolean(*gain_life)?
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-bound damage prevention filter",
            ));
        }
        Ok(())
    }

    pub(in crate::rules_text) fn combat_prevention(&self) -> Result<(), RulesTextErrorKind> {
        let [] = self.unique_action(ActionKind::CreateCombatDamagePrevention)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "combat prevention without operands",
            ));
        };
        Ok(())
    }

    pub(in crate::rules_text) fn unblocked_combat_prevention(
        &self,
    ) -> Result<i64, RulesTextErrorKind> {
        let [unprevented] =
            self.unique_action(ActionKind::CreateUnblockedCombatDamagePrevention)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "unprevented combat damage amount",
            ));
        };
        self.integer(*unprevented)
    }

    pub(in crate::rules_text) fn chosen_source_redirection(
        &self,
    ) -> Result<(), RulesTextErrorKind> {
        let [_target] = self.unique_action(ActionKind::CreateChosenSourceDamageRedirection)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "chosen-source redirection target",
            ));
        };
        Ok(())
    }

    pub(in crate::rules_text) fn chosen_source_redirection_to_target(
        &self,
    ) -> Result<(), RulesTextErrorKind> {
        let [_target] = self.unique_action(ActionKind::CreateChosenSourceDamageRedirection)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "chosen-source redirection-to-target operand",
            ));
        };
        crate::is_chosen_source_damage_redirection_to_target(self.program)
            .then_some(())
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "chosen-source redirection-to-target capture",
            ))
    }

    pub(in crate::rules_text) fn chosen_source_reflection(&self) -> Result<(), RulesTextErrorKind> {
        let [] = self.unique_action(ActionKind::CreateChosenSourceDamageReflection)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "chosen-source reflection without operands",
            ));
        };
        Ok(())
    }

    pub(in crate::rules_text) fn source_damage_redirection(
        &self,
    ) -> Result<i64, RulesTextErrorKind> {
        let [_target, _owner, amount] =
            self.unique_action(ActionKind::CreateDamageRedirectionToPlayer)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source, owner, and redirected amount",
            ));
        };
        self.integer(*amount)
    }

    pub(in crate::rules_text) fn unblocked_combat_damage_redirection(
        &self,
    ) -> Result<(), RulesTextErrorKind> {
        let [ability, duration] = self.unique_action(ActionKind::CreateReplacementEffect)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "unblocked-combat redirection ability and duration",
            ));
        };
        if ability.value_type != ValueType::Ability
            || self.program.parameters != [*ability]
            || self.action_duration(ActionKind::CreateReplacementEffect, 1)?
                != DurationKind::UntilEndOfTurn
            || duration.value_type != ValueType::Duration
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "unblocked-combat redirection program shape",
            ));
        }
        Ok(())
    }

    pub(in crate::rules_text) fn chosen_source_prevention(
        &self,
    ) -> Result<(Vec<ManaColor>, bool), RulesTextErrorKind> {
        let [filter_kind, filter_mask, gain_life] =
            self.unique_action(ActionKind::CreateChosenSourceDamagePrevention)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "chosen-source filter kind, mask, and life-gain flag",
            ));
        };
        let kind = ChosenSourceFilterKind::from_runtime_tag(self.integer(*filter_kind)?).ok_or(
            RulesTextErrorKind::InvalidProgramShape("registered chosen-source filter kind"),
        )?;
        if !matches!(
            kind,
            ChosenSourceFilterKind::Any | ChosenSourceFilterKind::Color
        ) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "chosen-source color filter",
            ));
        }
        let mask = self.integer(*filter_mask)?;
        let known = [
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
            ManaColor::Red,
            ManaColor::Green,
        ];
        if (kind == ChosenSourceFilterKind::Any && mask != 0)
            || (kind == ChosenSourceFilterKind::Color && (mask <= 0 || mask & !31 != 0))
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "registered chosen-source color mask",
            ));
        }
        let colors = if mask == 0 {
            Vec::new()
        } else {
            known
                .into_iter()
                .filter(|candidate| i64::from(candidate.runtime_bit()) & mask != 0)
                .collect()
        };
        Ok((colors, self.boolean(*gain_life)?))
    }

    pub(in crate::rules_text) fn chosen_permanent_type_source_prevention(
        &self,
    ) -> Result<crate::PermanentType, RulesTextErrorKind> {
        let [filter_kind, filter_mask, gain_life] =
            self.unique_action(ActionKind::CreateChosenSourceDamagePrevention)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "chosen-source filter kind, mask, and life-gain flag",
            ));
        };
        if ChosenSourceFilterKind::from_runtime_tag(self.integer(*filter_kind)?)
            != Some(ChosenSourceFilterKind::PermanentType)
            || self.boolean(*gain_life)?
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "chosen-source permanent type filter",
            ));
        }
        let mask = self.integer(*filter_mask)?;
        crate::PermanentType::ALL
            .into_iter()
            .find(|candidate| i64::from(candidate.runtime_bit()) == mask)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered chosen-source permanent type",
            ))
    }
}
