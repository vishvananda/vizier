use super::{StaticOperation, StaticProgramError};
use vizier_rules::{ContributionKind, Operation, Program, ProgramKind, RestrictionKind};

impl StaticOperation {
    /// The shared recipient of a resolution-created characteristic effect.
    /// `None` denotes the source's attachment; query effects are not layer parts.
    ///
    /// # Errors
    /// Returns an error for operations that do not create characteristic parts.
    pub fn characteristic_target_capture(&self) -> Result<Option<u16>, StaticProgramError> {
        match *self {
            Self::ProtectionFromCapturedColors { target_capture, .. }
            | Self::SwitchPowerToughness { target_capture }
            | Self::ModifyCapturedPowerToughness { target_capture, .. }
            | Self::SetCapturedBasePowerToughness { target_capture, .. }
            | Self::SetCapturedBaseToughness { target_capture, .. }
            | Self::GrantCapturedKeyword { target_capture, .. }
            | Self::GrantCapturedSupertype { target_capture, .. }
            | Self::RemoveCapturedSupertype { target_capture, .. }
            | Self::GrantCapturedLandTypeLandwalk { target_capture, .. }
            | Self::GrantCapturedSnowLandTypeLandwalk { target_capture, .. }
            | Self::RemoveCapturedKeywordFromTarget { target_capture, .. }
            | Self::GrantKeyword { target_capture, .. }
            | Self::GrantSupertype { target_capture, .. }
            | Self::SetCapturedBasicLandType { target_capture, .. }
            | Self::SetCapturedColor { target_capture, .. }
            | Self::SetSourceChosenColor { target_capture, .. }
            | Self::SetCapturedColors { target_capture, .. }
            | Self::GrantActivatedAbilitiesFromPermanent { target_capture, .. }
            | Self::SetCapturedController { target_capture, .. }
            | Self::SetCapturedCreatureType { target_capture, .. }
            | Self::AddCapturedSubtype { target_capture, .. }
            | Self::ChangeCapturedCardTypes { target_capture, .. }
            | Self::SetCapturedBasePowerToughnessToManaValue { target_capture }
            | Self::ModifyConstantPowerToughness { target_capture, .. }
            | Self::CantBeBlockedByWallsForTarget { target_capture }
            | Self::TimedObjectRule { target_capture }
            | Self::TimedBlockRequirement { target_capture }
            | Self::CantBeBlockedByObjects { target_capture, .. }
            | Self::CanAttackAsThoughNoDefenderForTarget { target_capture } => {
                Ok(Some(target_capture))
            }
            Self::PlayersCantCastSpells
            | Self::RuleMatching { .. }
            | Self::PlayerRule { .. }
            | Self::RemoveCapturedKeywordFromSourceAttachment { .. }
            | Self::ChooseLandTapColor { .. }
            | Self::ReplaceManaProduction { .. }
            | Self::AddManaOnTap { .. } => Ok(None),
            _ => Err(StaticProgramError),
        }
    }

    /// Returns the shared target capture, including targeted grant-ability
    /// contributions whose operation carries their target in the program.
    ///
    /// # Errors
    /// Returns an error for operations that do not create characteristic parts.
    pub fn characteristic_target_capture_for_program(
        &self,
        program: &Program,
    ) -> Result<Option<u16>, StaticProgramError> {
        if matches!(self, Self::GrantAbility { .. })
            && let [capture] = program.captures.as_slice()
            && super::valid_object_capture(*capture)
        {
            return Ok(Some(capture.tag));
        }
        if super::captured_constant::eligible(self)
            && let [capture] = program.captures.as_slice()
            && super::valid_object_capture(*capture)
        {
            return Ok(Some(capture.tag));
        }
        self.characteristic_target_capture()
    }
}

pub(super) fn decode_captured_target_restriction(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [target_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !super::valid_object_capture(*target_capture)
    {
        return Err(StaticProgramError);
    }
    let [
        Operation::EmitContribution { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticProgramError);
    };
    if !inputs.is_empty() {
        return Err(StaticProgramError);
    }
    match kind {
        ContributionKind::SwitchPowerToughness => Ok(Some(StaticOperation::SwitchPowerToughness {
            target_capture: target_capture.tag,
        })),
        ContributionKind::CantBeBlocked => Ok(Some(StaticOperation::CantBeBlocked {
            target_capture: target_capture.tag,
        })),
        ContributionKind::CantBeRegenerated => Ok(Some(StaticOperation::CantBeRegenerated {
            target_capture: target_capture.tag,
        })),
        ContributionKind::CanAttackAsThoughNoDefender => Ok(Some(
            StaticOperation::CanAttackAsThoughNoDefenderForTarget {
                target_capture: target_capture.tag,
            },
        )),
        ContributionKind::SetSourceChosenColor => Ok(None),
        _ => Err(StaticProgramError),
    }
}

pub(super) fn decode_captured_target_wall_restriction(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [target_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !super::valid_object_capture(*target_capture)
    {
        return Ok(None);
    }
    let [
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if *kind != RestrictionKind::CantBeBlockedByWalls || !inputs.is_empty() {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::CantBeBlockedByWallsForTarget {
        target_capture: target_capture.tag,
    }))
}
