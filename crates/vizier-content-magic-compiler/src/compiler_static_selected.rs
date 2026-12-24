use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, ContributionKind, IR_VERSION, Operation, Program, ProgramKind, Register,
    RestrictionKind, ValueType,
};

#[cfg(test)]
use crate::{AbilityAst, EffectSpec};
use crate::{PermanentType, StaticControllerScope, StaticPermanentEffect, StaticPermanentSelector};

#[path = "compiler_static_selected_blocking.rs"]
mod blocking;
#[path = "compiler_static_selected_characteristics.rs"]
mod characteristics;
#[path = "compiler_static_selected_restriction.rs"]
mod restriction;
#[path = "compiler_static_selected_supertype.rs"]
mod supertype;

#[cfg(test)]
pub(crate) fn assert_selected_artifact_or_white_blocker_qualification_support() {
    blocking::assert_selected_artifact_or_white_blocker_qualification_support();
}

#[cfg(test)]
#[cfg(feature = "oracle-grammar")]
pub(crate) fn source_cant_be_enchanted() -> (AbilityAst, &'static str, &'static str) {
    selected_effects(
        source_selector(),
        vec![StaticPermanentEffect::RestrictAuraAttachment {
            source_attachment_exempt: false,
            preserve_existing: false,
        }],
    )
}

#[cfg(test)]
pub(crate) fn selected_effects(
    selector: StaticPermanentSelector,
    effects: Vec<StaticPermanentEffect>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects,
        }),
        "static.selected_permanent_effects",
        "continuous.selected_permanent_effects",
    )
}

#[cfg(test)]
fn source_selector() -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: Vec::new(),
        type_match: crate::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: crate::StaticObjectRelation::Source,
        predicate: None,
    }
}

pub(super) fn global_creature_selector() -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: vec![PermanentType::Creature],
        type_match: crate::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: crate::StaticObjectRelation::Any,
        predicate: None,
    }
}

pub(super) fn static_selected_permanent_effects_program(
    effects: &[StaticPermanentEffect],
) -> Program {
    if let Some(program) = special_program(effects) {
        return program;
    }
    let (mut next_register, mut operations) = (0_u16, Vec::new());
    for effect in effects {
        if characteristics::append(effect, &mut next_register, &mut operations) {
            continue;
        }
        if append_direct_contribution(effect, &mut next_register, &mut operations) {
            continue;
        }
        if blocking::append_blocker_qualification(effect, &mut next_register, &mut operations) {
            continue;
        }
        if append_special_selected_effect(effect, &mut next_register, &mut operations) {
            continue;
        }
        if append_shared_restriction(effect, &mut next_register, &mut operations) {
            continue;
        }
        if supertype::append(effect, &mut next_register, &mut operations) {
            continue;
        }
        match effect {
            StaticPermanentEffect::RestrictAuraAttachment {
                source_attachment_exempt,
                preserve_existing,
            } => {
                let exempt_register = Register::new(next_register, ValueType::Bool);
                let existing_register = Register::new(next_register + 1, ValueType::Bool);
                next_register += 2;
                operations.extend([
                    Operation::ConstBool {
                        out: exempt_register,
                        value: *source_attachment_exempt,
                    },
                    Operation::ConstBool {
                        out: existing_register,
                        value: *preserve_existing,
                    },
                    Operation::EmitRestriction {
                        kind: RestrictionKind::AuraAttachment,
                        inputs: vec![exempt_register, existing_register],
                    },
                ]);
            }
            StaticPermanentEffect::RestrictControllerChangeToOtherPlayers => {
                operations.push(Operation::EmitRestriction {
                    kind: RestrictionKind::ControllerChangeToOtherPlayer,
                    inputs: Vec::new(),
                });
            }
            StaticPermanentEffect::RestrictBlockersByPermanentTypes(permanent_types) => {
                let permanent_types_register = Register::new(next_register, ValueType::Int);
                next_register += 1;
                operations.extend([
                    Operation::ConstInt {
                        out: permanent_types_register,
                        value: permanent_type_mask(permanent_types),
                    },
                    Operation::EmitRestriction {
                        kind: RestrictionKind::CantBeBlockedByPermanentTypes,
                        inputs: vec![permanent_types_register],
                    },
                ]);
            }
            StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesLand => {
                // The selector already names the colored creatures the cost
                // applies to, so the restriction itself carries no operand.
                operations.push(Operation::EmitRestriction {
                    kind: RestrictionKind::CantAttackUnlessControllerSacrificesLand,
                    inputs: Vec::new(),
                });
            }
            StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesBasicLands {
                count,
                basic_land_type,
            } => {
                let count_register = Register::new(next_register, ValueType::Int);
                next_register += 1;
                let land_type_register = Register::new(next_register, ValueType::Int);
                next_register += 1;
                operations.extend([
                    Operation::ConstInt {
                        out: count_register,
                        value: i64::from(*count),
                    },
                    Operation::ConstInt {
                        out: land_type_register,
                        value: i64::from(basic_land_type.runtime_bit()),
                    },
                    Operation::EmitRestriction {
                        kind: RestrictionKind::CantAttackUnlessControllerSacrificesBasicLands,
                        inputs: vec![count_register, land_type_register],
                    },
                ]);
            }
            StaticPermanentEffect::RestrictBlockersByColor(color) => {
                let color_register = Register::new(next_register, ValueType::Int);
                next_register += 1;
                operations.extend([
                    Operation::ConstInt {
                        out: color_register,
                        value: i64::from(color.runtime_bit()),
                    },
                    Operation::EmitRestriction {
                        kind: RestrictionKind::CantBeBlockedByColors,
                        inputs: vec![color_register],
                    },
                ]);
            }
            StaticPermanentEffect::RestrictBlockersByPowerAtLeast { minimum_power } => {
                restriction::append_blocker_power_at_least(
                    *minimum_power,
                    &mut next_register,
                    &mut operations,
                );
            }
            StaticPermanentEffect::CombatParticipationRequirement {
                role,
                minimum_other_creatures,
            } => {
                let minimum = Register::new(next_register, ValueType::Int);
                next_register += 1;
                operations.extend([
                    Operation::ConstInt {
                        out: minimum,
                        value: i64::from(*minimum_other_creatures),
                    },
                    Operation::EmitRestriction {
                        kind: match role {
                            crate::CombatParticipationRole::Attacker => {
                                RestrictionKind::CantAttackUnlessOtherCreaturesAttack
                            }
                            crate::CombatParticipationRole::Blocker => {
                                RestrictionKind::CantBlockUnlessOtherCreaturesBlock
                            }
                        },
                        inputs: vec![minimum],
                    },
                ]);
            }
            StaticPermanentEffect::AssignCombatDamageEqualToToughness => operations.push(
                restriction::emit(RestrictionKind::AssignCombatDamageUsingToughness),
            ),
            StaticPermanentEffect::RequireAttackEachCombatIfAble
            | StaticPermanentEffect::ChangeCardTypes { .. }
            | StaticPermanentEffect::RemoveAllAbilities
            | StaticPermanentEffect::SetBasePowerToughness { .. }
            | StaticPermanentEffect::SetBasePower(_)
            | StaticPermanentEffect::SourceChosenSubtype { .. }
            | StaticPermanentEffect::SetBaseToughness(_)
            | StaticPermanentEffect::ModifyPowerToughness { .. }
            | StaticPermanentEffect::SetColors(_)
            | StaticPermanentEffect::AddColor(_)
            | StaticPermanentEffect::ProtectionFromMulticolored { .. }
            | StaticPermanentEffect::SetCardName(_)
            | StaticPermanentEffect::ControlByMonarch
            | StaticPermanentEffect::GrantActivatedAbilitiesFromLandCardsInGraveyards
            | StaticPermanentEffect::SetSourceChosenColor
            | StaticPermanentEffect::AddSourceChosenColorToAllObjects
            | StaticPermanentEffect::GrantKeyword(_)
            | StaticPermanentEffect::RemoveKeyword(_)
            | StaticPermanentEffect::BlockableOnlyByWalls
            | StaticPermanentEffect::CanBlockAnyNumber
            | StaticPermanentEffect::GrantSupertype(_)
            | StaticPermanentEffect::RemoveSupertype(_)
            | StaticPermanentEffect::RestrictBlockersByPermanentTypesOrColor { .. }
            | StaticPermanentEffect::ReplaceLandManaWith(_)
            | StaticPermanentEffect::RestrictAttackIfAttackedDuringControllersLastTurn
            | StaticPermanentEffect::RestrictControllerSpellCastingByPermanentType(_)
            | StaticPermanentEffect::GrantChosenLandTypeLandwalk
            | StaticPermanentEffect::ModifyPowerToughnessSnowLands
            | StaticPermanentEffect::RestrictBlockersByPowerAtLeastIfDefenderControlsSnowLand {
                ..
            }
            | StaticPermanentEffect::GrantChosenSnowLandTypeLandwalk
            | StaticPermanentEffect::RestrictTargetingUnlessAttackedOrBlocked
            | StaticPermanentEffect::RestrictBlockUnlessControllerPays { .. }
            | StaticPermanentEffect::RestrictAttackUnlessControllerPays { .. }
            | StaticPermanentEffect::RestrictAttackOfSourceControllerUnlessPaid { .. }
            | StaticPermanentEffect::RestrictBlockersUnlessAttackingOwnerOrOwnersPermanent
            | StaticPermanentEffect::RestrictTargetingByPermanentTypes { .. }
            | StaticPermanentEffect::RestrictTargetingByColor { .. }
            | StaticPermanentEffect::RestrictAttackersToAlone
            | StaticPermanentEffect::RestrictAttacking
            | StaticPermanentEffect::RestrictAttackOfSourceController
            | StaticPermanentEffect::RestrictAttackOfSourceControllerOrPlaneswalkers
            | StaticPermanentEffect::RequireAttackAttachedControllerEachCombatIfAble
            | StaticPermanentEffect::RestrictBlocking
            | StaticPermanentEffect::RestrictToAtMostOneBlocker
            | StaticPermanentEffect::RestrictActivatedAbilities
            | StaticPermanentEffect::AllowControllerIgnoreAttachedRestrictions { .. } => {
                unreachable!("special selected effects were handled before shared lowering")
            }
        }
    }
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations,
    }
}

fn append_direct_contribution(
    effect: &StaticPermanentEffect,
    next_register: &mut u16,
    operations: &mut Vec<Operation>,
) -> bool {
    if let StaticPermanentEffect::ProtectionFromMulticolored {
        source_attachment_exempt,
    } = effect
    {
        let exemption = Register::new(*next_register, ValueType::Bool);
        *next_register += 1;
        operations.extend([
            Operation::ConstBool {
                out: exemption,
                value: *source_attachment_exempt,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ProtectionFromMulticolored,
                inputs: vec![exemption],
            },
        ]);
        return true;
    }
    if matches!(effect, StaticPermanentEffect::ControlByMonarch) {
        operations.push(Operation::EmitContribution {
            kind: ContributionKind::SetControllerToMonarch,
            inputs: Vec::new(),
        });
        return true;
    }
    if let StaticPermanentEffect::ChangeCardTypes {
        card_types,
        subtype,
        type_change,
    } = effect
    {
        let Some(subtype_tag) = subtype
            .as_deref()
            .map_or(Some(-1), crate::rules_text::characteristic_subtype_tag)
        else {
            return false;
        };
        let card_types_register = Register::new(*next_register, ValueType::Int);
        let type_change_register = Register::new(*next_register + 1, ValueType::Int);
        let subtype_register = Register::new(*next_register + 2, ValueType::Int);
        *next_register += 3;
        operations.extend([
            Operation::ConstInt {
                out: card_types_register,
                value: permanent_type_mask(card_types),
            },
            Operation::ConstInt {
                out: type_change_register,
                value: type_change.runtime_tag(),
            },
            Operation::ConstInt {
                out: subtype_register,
                value: subtype_tag,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ChangeCardTypes,
                inputs: vec![card_types_register, type_change_register, subtype_register],
            },
        ]);
        return true;
    }
    if matches!(effect, StaticPermanentEffect::RemoveAllAbilities) {
        let lingering = Register::new(*next_register, ValueType::Bool);
        *next_register += 1;
        operations.extend([
            Operation::ConstBool {
                out: lingering,
                value: false,
            },
            Operation::EmitContribution {
                kind: ContributionKind::RemoveAllAbilities,
                inputs: vec![lingering],
            },
        ]);
        return true;
    }
    let (kind, value) = match effect {
        StaticPermanentEffect::GrantActivatedAbilitiesFromLandCardsInGraveyards => {
            operations.push(Operation::EmitContribution {
                kind: ContributionKind::GrantActivatedAbilitiesFromLandCardsInGraveyards,
                inputs: Vec::new(),
            });
            return true;
        }
        StaticPermanentEffect::AddSourceChosenColorToAllObjects
        | StaticPermanentEffect::SetSourceChosenColor => {
            operations.push(Operation::EmitContribution {
                kind: if *effect == StaticPermanentEffect::SetSourceChosenColor {
                    ContributionKind::SetSourceChosenColor
                } else {
                    ContributionKind::AddSourceChosenColor
                },
                inputs: Vec::new(),
            });
            return true;
        }
        StaticPermanentEffect::SetColors(colors) => {
            let mask = colors
                .iter()
                .fold(0_i64, |mask, color| mask | i64::from(color.runtime_bit()));
            (ContributionKind::SetColorSet, mask)
        }
        StaticPermanentEffect::AddColor(color) => (
            ContributionKind::AddColorSet,
            i64::from(color.runtime_bit()),
        ),
        StaticPermanentEffect::ModifyPowerToughnessSnowLands => {
            operations.push(Operation::EmitContribution {
                kind: ContributionKind::ModifyAttachedPowerToughnessSnowLands,
                inputs: Vec::new(),
            });
            return true;
        }
        StaticPermanentEffect::SourceChosenSubtype { land, type_change } => {
            let mode = Register::new(*next_register, ValueType::Int);
            let chosen = Register::new(*next_register + 1, ValueType::Int);
            *next_register += 2;
            operations.extend([
                Operation::ConstInt {
                    out: mode,
                    value: type_change.runtime_tag(),
                },
                Operation::ConstInt {
                    out: chosen,
                    value: i64::from(*land),
                },
                Operation::EmitContribution {
                    kind: ContributionKind::SourceChosenSubtype,
                    inputs: vec![mode, chosen],
                },
            ]);
            return true;
        }
        StaticPermanentEffect::ModifyPowerToughness { power, toughness }
        | StaticPermanentEffect::SetBasePowerToughness { power, toughness } => {
            let power_register = Register::new(*next_register, ValueType::Int);
            let toughness_register = Register::new(*next_register + 1, ValueType::Int);
            *next_register += 2;
            operations.extend([
                Operation::ConstInt {
                    out: power_register,
                    value: *power,
                },
                Operation::ConstInt {
                    out: toughness_register,
                    value: *toughness,
                },
            ]);
            operations.push(Operation::EmitContribution {
                kind: if matches!(effect, StaticPermanentEffect::SetBasePowerToughness { .. }) {
                    ContributionKind::SetBasePowerToughness
                } else {
                    ContributionKind::ModifyPowerToughness
                },
                inputs: vec![power_register, toughness_register],
            });
            return true;
        }
        StaticPermanentEffect::SetBasePower(power) => (ContributionKind::SetBasePower, *power),
        StaticPermanentEffect::SetBaseToughness(toughness) => {
            (ContributionKind::SetBaseToughness, *toughness)
        }
        StaticPermanentEffect::GrantKeyword(keyword) => {
            (ContributionKind::GrantKeyword, keyword.runtime_tag())
        }
        StaticPermanentEffect::RemoveKeyword(keyword) => {
            (ContributionKind::RemoveKeyword, keyword.runtime_tag())
        }
        _ => return false,
    };
    let register = Register::new(*next_register, ValueType::Int);
    *next_register += 1;
    operations.extend([
        Operation::ConstInt {
            out: register,
            value,
        },
        Operation::EmitContribution {
            kind,
            inputs: vec![register],
        },
    ]);
    true
}

fn special_program(effects: &[StaticPermanentEffect]) -> Option<Program> {
    match effects {
        [StaticPermanentEffect::GrantChosenLandTypeLandwalk] => {
            Some(crate::compiler_static::ice::captured_land_type_landwalk_program())
        }
        [StaticPermanentEffect::GrantChosenSnowLandTypeLandwalk] => {
            Some(crate::compiler_static::ice::captured_snow_land_type_landwalk_program())
        }
        _ => None,
    }
}
fn append_shared_restriction(
    effect: &StaticPermanentEffect,
    next_register: &mut u16,
    operations: &mut Vec<Operation>,
) -> bool {
    let (kind, inputs) = match effect {
        StaticPermanentEffect::RequireAttackEachCombatIfAble => {
            (RestrictionKind::AttacksEachCombatIfAble, Vec::new())
        }
        StaticPermanentEffect::RestrictAttackOfSourceControllerOrPlaneswalkers => (
            RestrictionKind::CantAttackSourceControllerOrPlaneswalkers,
            Vec::new(),
        ),
        StaticPermanentEffect::RestrictAttackOfSourceController => {
            (RestrictionKind::CantAttackSourceController, Vec::new())
        }
        StaticPermanentEffect::RestrictBlockersUnlessAttackingOwnerOrOwnersPermanent => (
            RestrictionKind::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent,
            Vec::new(),
        ),
        StaticPermanentEffect::RestrictTargetingByPermanentTypes {
            origin,
            permanent_types,
        } => {
            let origin_register = Register::new(*next_register, ValueType::Int);
            let permanent_types_register = Register::new(*next_register + 1, ValueType::Int);
            *next_register += 2;
            operations.extend([
                Operation::ConstInt {
                    out: origin_register,
                    value: origin.runtime_tag(),
                },
                Operation::ConstInt {
                    out: permanent_types_register,
                    value: permanent_type_mask(permanent_types),
                },
            ]);
            (
                RestrictionKind::CantBeTargetedByPermanentTypes,
                vec![origin_register, permanent_types_register],
            )
        }
        StaticPermanentEffect::RestrictTargetingByColor { origin, color } => {
            let origin_register = Register::new(*next_register, ValueType::Int);
            let color_register = Register::new(*next_register + 1, ValueType::Int);
            *next_register += 2;
            operations.extend([
                Operation::ConstInt {
                    out: origin_register,
                    value: origin.runtime_tag(),
                },
                Operation::ConstInt {
                    out: color_register,
                    value: i64::from(color.runtime_bit()),
                },
            ]);
            (
                RestrictionKind::CantBeTargetedByColor,
                vec![origin_register, color_register],
            )
        }
        StaticPermanentEffect::RestrictAttackersToAlone => {
            (RestrictionKind::AttacksAlone, Vec::new())
        }
        StaticPermanentEffect::RestrictAttacking => (RestrictionKind::CantAttack, Vec::new()),
        StaticPermanentEffect::RestrictToAtMostOneBlocker => {
            (RestrictionKind::CantBeBlockedByMoreThanOne, Vec::new())
        }
        StaticPermanentEffect::RequireAttackAttachedControllerEachCombatIfAble => (
            RestrictionKind::AttacksAttachedControllerEachCombatIfAble,
            Vec::new(),
        ),
        StaticPermanentEffect::RestrictBlocking => {
            let minimum_power_register = Register::new(*next_register, ValueType::Int);
            *next_register += 1;
            operations.push(Operation::ConstInt {
                out: minimum_power_register,
                value: i64::MIN,
            });
            (
                RestrictionKind::CantBlockAttackerPowerAtLeast,
                vec![minimum_power_register],
            )
        }
        StaticPermanentEffect::AllowControllerIgnoreAttachedRestrictions { sacrifice } => {
            let cost = Register::new(*next_register, ValueType::Int);
            *next_register += 1;
            operations.push(Operation::ConstInt {
                out: cost,
                value: i64::from(*sacrifice),
            });
            (
                RestrictionKind::AllowControllerIgnoreAttachedRestrictions,
                vec![cost],
            )
        }
        StaticPermanentEffect::RestrictActivatedAbilities => {
            (RestrictionKind::CantActivateAbilities, Vec::new())
        }
        StaticPermanentEffect::RestrictBlockersByPowerAtLeastIfDefenderControlsSnowLand {
            minimum_power,
        } => {
            let minimum_power_register = Register::new(*next_register, ValueType::Int);
            *next_register += 1;
            operations.push(Operation::ConstInt {
                out: minimum_power_register,
                value: *minimum_power,
            });
            (
                RestrictionKind::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand,
                vec![minimum_power_register],
            )
        }
        _ => return false,
    };
    operations.push(Operation::EmitRestriction { kind, inputs });
    true
}

fn append_special_selected_effect(
    effect: &StaticPermanentEffect,
    next_register: &mut u16,
    operations: &mut Vec<Operation>,
) -> bool {
    let (kind, operand) = match effect {
        StaticPermanentEffect::BlockableOnlyByWalls => {
            (RestrictionKind::BlockableOnlyByWalls, None)
        }
        StaticPermanentEffect::CanBlockAnyNumber => (RestrictionKind::CanBlockAnyNumber, None),
        StaticPermanentEffect::ReplaceLandManaWith(kind) => (
            RestrictionKind::LandManaProduction,
            Some(crate::compiler_mana::mana_kind_tag(*kind)),
        ),
        StaticPermanentEffect::RestrictAttackIfAttackedDuringControllersLastTurn => (
            RestrictionKind::CantAttackIfAttackedDuringControllersLastTurn,
            None,
        ),
        StaticPermanentEffect::RestrictControllerSpellCastingByPermanentType(permanent_type) => (
            RestrictionKind::CantCastSpellsWithPermanentType,
            Some(i64::from(permanent_type.runtime_bit())),
        ),
        StaticPermanentEffect::RestrictTargetingUnlessAttackedOrBlocked => (
            RestrictionKind::CantBeTargetedBySpellsUnlessAttackedOrBlocked,
            None,
        ),
        StaticPermanentEffect::RestrictBlockUnlessControllerPays { generic_cost } => (
            RestrictionKind::CantBlockUnlessControllerPays,
            Some(i64::from(*generic_cost)),
        ),
        StaticPermanentEffect::RestrictAttackUnlessControllerPays { generic_cost } => (
            RestrictionKind::CantAttackUnlessControllerPays,
            Some(i64::from(*generic_cost)),
        ),
        StaticPermanentEffect::RestrictAttackOfSourceControllerUnlessPaid {
            generic_cost,
            player,
            planeswalkers,
        } => (
            match (player, planeswalkers) {
                (true, false) => RestrictionKind::CantAttackSourceControllerUnlessPaid,
                (true, true) => {
                    RestrictionKind::CantAttackSourceControllerOrPlaneswalkersUnlessPaid
                }
                (false, true) => {
                    RestrictionKind::CantAttackSourceControllersPlaneswalkersUnlessPaid
                }
                (false, false) => return false,
            },
            Some(i64::from(*generic_cost)),
        ),
        _ => return false,
    };
    let inputs = operand.map_or_else(Vec::new, |value| {
        let register = Register::new(*next_register, ValueType::Int);
        *next_register += 1;
        operations.push(Operation::ConstInt {
            out: register,
            value,
        });
        vec![register]
    });
    operations.push(Operation::EmitRestriction { kind, inputs });
    true
}

fn permanent_type_mask(permanent_types: &[PermanentType]) -> i64 {
    i64::from(
        permanent_types
            .iter()
            .fold(0_u8, |mask, value| mask | value.runtime_bit()),
    )
}
