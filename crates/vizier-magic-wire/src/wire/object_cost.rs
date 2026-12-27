#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    CostAdjustment, CostAlternative, CostComponent, CostComponentKind, CostMinimum, CostStage,
    DivisionAssignment, EventSeq, LockedCost, ManaRequirement, Payment, PaymentRecord,
    StackChoices, TargetGroup, WireError, core, decode_cost_component_id, decode_mana_kind,
    decode_mana_restriction_id, decode_mana_rider_id, decode_mode_id, decode_reference,
    decode_rule_tag, decode_source, decode_target, decode_target_occurrence_id,
    decode_target_spec_id, decode_variable_id, encode_cost_component_id, encode_mana_kind,
    encode_mana_restriction_id, encode_mana_rider_id, encode_mode_id, encode_reference,
    encode_rule_tag, encode_source, encode_target, encode_target_occurrence_id,
    encode_target_spec_id, encode_variable_id, required, wire,
};
use crate::wire::web_slinging::decode as decode_web_slinging;

#[cfg(test)]
#[path = "object_cost_bargain_tests.rs"]
mod bargain_tests;
#[cfg(test)]
#[path = "object_cost_casualty_tests.rs"]
pub(super) mod casualty_tests;

#[cfg(test)]
#[path = "object_cost_buyback_tests.rs"]
pub(crate) mod buyback_tests;

#[cfg(test)]
#[path = "object_cost_emerge_tests.rs"]
mod emerge_tests;
#[cfg(test)]
#[path = "object_cost_multikicker_tests.rs"]
mod multikicker_tests;

// A keyless entry is reserved for the casting election. Real variables always
// carry an ID, including engine-private IDs at the top of the u32 range.

pub(crate) fn encode_choices_for_execution(value: &StackChoices) -> wire::StackChoices {
    let StackChoices {
        modes,
        empty_modes_selected,
        variables,
        target_groups,
        divisions,
        ordered_objects,
        held_as_cast,
        cast_outside_sorcery_timing,
        times_kicked,
        second_kicker,
        bargained,
        casualty_paid,
        offspring,
        teamwork_paid,
        buyback_paid,
        evoked,
        web_slinging,
        surged,
        offered,
        waiver_declined,
        emerged,
        warped,
        blitzed,
        dashed,
        freerunning,
        prowl,
        spectacle,
        sneak,
        gift,
        extras,
    } = value;
    let empty_extras = crate::state::StackChoiceExtras::default();
    let crate::state::StackChoiceExtras {
        collect_evidence,
        mode_chooser,
        target_chooser,
        cost_recipient,
        splices,
        main_phase_caster,
        replicate_payments,
        sneak_defender,
        counter_picks,
    } = extras.as_deref().unwrap_or(&empty_extras);
    wire::StackChoices {
        counter_picks: counter_picks
            .iter()
            .copied()
            .map(crate::wire::encode_counter_pick)
            .collect(),
        replicate_payments: crate::wire::replicate::encode_elections(replicate_payments),
        collect_evidence: collect_evidence.as_ref().map(|(minimum, cards)| {
            wire::CollectEvidenceElection {
                minimum_mana_value: u32::from(*minimum),
                cards: cards.iter().map(encode_reference).collect(),
            }
        }),
        splices: splices
            .iter()
            .map(|text| wire::SplicedText {
                announcement_source: text.announcement_source.map(super::encode_object_id),
                face: Some(super::super::encode_face_id(text.face)),
                ability_ordinal: text.ability_ordinal,
            })
            .collect(),
        main_phase_caster: main_phase_caster.map(super::encode_player),
        held_as_cast: *held_as_cast,
        cast_outside_sorcery_timing: crate::wire::cast_timing::encode(*cast_outside_sorcery_timing),
        gift: crate::wire::gift::encode(*gift),
        second_kicker: crate::wire::second_kicker::encode(*second_kicker),
        offspring: crate::wire::offspring_cost::encode(*offspring),
        mode_chooser: mode_chooser.map(|player| player.0),
        target_chooser: target_chooser.map(|player| player.0),
        cost_recipient: cost_recipient.map(|player| player.0),
        buyback_paid: *buyback_paid,
        bargained: bargained.is_paid(),
        teamwork_paid: teamwork_paid.tag(),
        casualty_paid: crate::wire::casualty_payment::encode(*casualty_paid),
        evoked: *evoked,
        web_slinging: u32::from(*web_slinging),
        surged: crate::wire::surge_cost::encode(*surged),
        offered_cost_ability: offered.map(vizier_content_magic::AbilityDefId::index),
        waiver_declined: *waiver_declined,
        emerged: crate::wire::emerge_cost::encode(*emerged),
        warped: crate::wire::warp_cost::encode(*warped),
        blitzed: crate::wire::blitz_cost::encode(*blitzed),
        dashed: crate::wire::dash_cost::encode(*dashed),
        freerunning: crate::wire::freerunning_cost::encode(*freerunning),
        prowl: crate::wire::prowl_cost::encode(*prowl),
        spectacle: crate::wire::spectacle_cost::encode(*spectacle),
        sneak: sneak.map(|_| wire::Empty {}),
        sneak_defender: sneak_defender
            .as_ref()
            .map(|(defender, player)| wire::SneakDefender {
                defender: Some(crate::wire::topology::encode_defender(defender)),
                defending_player: Some(super::encode_player(*player)),
            }),
        modes: modes.iter().copied().map(encode_mode_id).collect(),
        empty_modes_selected: u32::from(*empty_modes_selected),
        variables: variables
            .iter()
            .map(|(key, value)| wire::IntegerEntry {
                key: Some(encode_variable_id(*key)),
                value: value.get(),
            })
            .chain((*times_kicked > 0).then(|| wire::IntegerEntry {
                key: None,
                value: i64::from(*times_kicked),
            }))
            .collect(),
        target_groups: target_groups
            .iter()
            .map(
                |TargetGroup {
                     occurrence,
                     restriction,
                     targets,
                 }| wire::TargetGroup {
                    occurrence: Some(encode_target_occurrence_id(*occurrence)),
                    restriction: Some(encode_target_spec_id(*restriction)),
                    targets: targets.iter().map(encode_target).collect(),
                },
            )
            .collect(),
        divisions: divisions
            .iter()
            .map(
                |DivisionAssignment {
                     occurrence,
                     target_index,
                     amount,
                 }| wire::DivisionAssignment {
                    occurrence: Some(encode_target_occurrence_id(*occurrence)),
                    target_index: u32::from(*target_index),
                    amount: amount.get(),
                },
            )
            .collect(),
        ordered_objects: ordered_objects.iter().map(encode_reference).collect(),
    }
}

pub(crate) fn decode_choices_for_execution(
    value: wire::StackChoices,
) -> Result<StackChoices, WireError> {
    let mut variables: std::collections::BTreeMap<crate::state::VariableId, crate::state::GameInt> =
        std::collections::BTreeMap::new();
    let mut times_kicked = 0;
    for entry in value.variables {
        if entry.key.is_none() {
            if times_kicked != 0 || entry.value <= 0 || entry.value > i64::from(u32::MAX) {
                return Err(WireError::new(
                    super::super::WireErrorKind::InvalidDomain,
                    "stack_choices.times_kicked",
                ));
            }
            times_kicked = u32::try_from(entry.value).map_err(|_| {
                WireError::new(
                    super::super::WireErrorKind::InvalidDomain,
                    "stack_choices.times_kicked",
                )
            })?;
            continue;
        }
        if variables
            .insert(
                decode_variable_id(entry.key, "stack_choices.variables.key")?,
                entry.value.into(),
            )
            .is_some()
        {
            return Err(WireError::new(
                super::super::WireErrorKind::DuplicateKey,
                "stack_choices.variables",
            ));
        }
    }
    let empty_modes_selected = match value.empty_modes_selected {
        0 => false,
        1 if value.modes.is_empty() => true,
        _ => {
            return Err(super::super::WireError::new(
                crate::WireErrorKind::InvalidDomain,
                "stack_choices.empty_modes_selected",
            ));
        }
    };
    let second_kicker = crate::wire::second_kicker::decode(value.second_kicker, times_kicked)?;
    let extras = crate::state::StackChoiceExtras {
        splices: value
            .splices
            .into_iter()
            .map(|text| {
                Ok(crate::state::SplicedText {
                    announcement_source: text
                        .announcement_source
                        .map(super::decode_object_id)
                        .transpose()?,
                    face: super::super::decode_face_id(text.face, "stack_choices.splice.face")?,
                    ability_ordinal: text.ability_ordinal,
                })
            })
            .collect::<Result<_, WireError>>()?,
        mode_chooser: value.mode_chooser.map(vizier_core::PlayerId),
        target_chooser: value.target_chooser.map(vizier_core::PlayerId),
        cost_recipient: value.cost_recipient.map(vizier_core::PlayerId),
        collect_evidence: value
            .collect_evidence
            .map(|election| {
                let minimum = u16::try_from(election.minimum_mana_value)
                    .ok()
                    .filter(|value| *value > 0)
                    .ok_or_else(|| {
                        super::super::WireError::new(
                            crate::WireErrorKind::InvalidDomain,
                            "collect_evidence.minimum",
                        )
                    })?;
                Ok((
                    minimum,
                    election
                        .cards
                        .into_iter()
                        .map(decode_reference)
                        .collect::<Result<Vec<_>, WireError>>()?,
                ))
            })
            .transpose()?,
        counter_picks: value
            .counter_picks
            .into_iter()
            .map(crate::wire::decode_counter_pick)
            .collect::<Result<_, _>>()?,
        main_phase_caster: value.main_phase_caster.map(super::decode_player),
        replicate_payments: crate::wire::replicate::decode_elections(value.replicate_payments)?,
        sneak_defender: value
            .sneak_defender
            .map(|value| {
                Ok((
                    crate::wire::topology::decode_defender(super::required(
                        value.defender,
                        "choices.sneak.defender",
                    )?)?,
                    super::decode_player(super::required(
                        value.defending_player,
                        "choices.sneak.player",
                    )?),
                ))
            })
            .transpose()?,
    };
    Ok(StackChoices {
        second_kicker,
        empty_modes_selected,
        gift: crate::wire::gift::decode(value.gift)?,
        buyback_paid: value.buyback_paid,
        bargained: value.bargained.into(),
        casualty_paid: crate::wire::casualty_payment::decode(value.casualty_paid)?,
        held_as_cast: value.held_as_cast,
        cast_outside_sorcery_timing: crate::wire::cast_timing::decode(
            value.cast_outside_sorcery_timing,
        )?,
        times_kicked,

        offspring: crate::wire::offspring_cost::decode(value.offspring)?,
        teamwork_paid: match value.teamwork_paid {
            0 => false.into(),
            1 => true.into(),
            2 => vizier_magic::state::TeamworkPayment::Declined,
            _ => {
                return Err(WireError::new(
                    super::super::WireErrorKind::InvalidDomain,
                    "choices.teamwork_paid",
                ));
            }
        },
        evoked: value.evoked,
        web_slinging: decode_web_slinging(value.web_slinging)?,
        surged: crate::wire::surge_cost::decode(value.surged)?,
        offered: value
            .offered_cost_ability
            .map(vizier_content_magic::AbilityDefId::from_index),
        waiver_declined: value.waiver_declined,
        emerged: crate::wire::emerge_cost::decode(value.emerged)?,
        warped: crate::wire::warp_cost::decode(value.warped)?,
        blitzed: crate::wire::blitz_cost::decode(value.blitzed)?,
        dashed: crate::wire::dash_cost::decode(value.dashed)?,
        freerunning: crate::wire::freerunning_cost::decode(value.freerunning)?,
        prowl: crate::wire::prowl_cost::decode(value.prowl)?,
        spectacle: crate::wire::spectacle_cost::decode(value.spectacle)?,
        sneak: value.sneak.map(|_| crate::state::SneakCostElection),
        modes: value
            .modes
            .into_iter()
            .map(|value| decode_mode_id(Some(value), "stack_choices.modes"))
            .collect::<Result<_, _>>()?,
        variables,
        target_groups: value
            .target_groups
            .into_iter()
            .map(|group| {
                Ok(TargetGroup {
                    occurrence: decode_target_occurrence_id(
                        group.occurrence,
                        "stack_choices.target_groups.occurrence",
                    )?,
                    restriction: decode_target_spec_id(
                        group.restriction,
                        "stack_choices.target_groups.restriction",
                    )?,
                    targets: group
                        .targets
                        .into_iter()
                        .map(decode_target)
                        .collect::<Result<_, _>>()?,
                })
            })
            .collect::<Result<_, _>>()?,
        divisions: value
            .divisions
            .into_iter()
            .map(|division| {
                Ok(DivisionAssignment {
                    occurrence: decode_target_occurrence_id(
                        division.occurrence,
                        "stack_choices.divisions.occurrence",
                    )?,
                    target_index: u16::try_from(division.target_index).map_err(|_| {
                        WireError::new(
                            super::super::WireErrorKind::OutOfRange,
                            "division.target_index",
                        )
                    })?,
                    amount: division.amount.into(),
                })
            })
            .collect::<Result<_, WireError>>()?,
        ordered_objects: value
            .ordered_objects
            .into_iter()
            .map(decode_reference)
            .collect::<Result<_, _>>()?,
        extras: (!extras.is_empty()).then(|| Box::new(extras)),
    })
}

pub(crate) fn encode_choices(value: &StackChoices) -> wire::StackChoices {
    encode_choices_for_execution(value)
}

pub(crate) fn decode_choices(value: wire::StackChoices) -> Result<StackChoices, WireError> {
    decode_choices_for_execution(value)
}

pub(crate) fn encode_cost(value: &LockedCost) -> wire::LockedCost {
    let LockedCost {
        alternatives,
        selected_alternative,
        components,
        additions,
        increases,
        reductions,
        minimums,
        chosen_variables,
        calculation_order,
    } = value;
    wire::LockedCost {
        alternatives: alternatives.iter().map(encode_cost_alternative).collect(),
        selected_alternative: selected_alternative.map(u32::from),
        components: components.iter().map(encode_cost_component).collect(),
        additions: additions.iter().map(encode_cost_adjustment).collect(),
        increases: increases.iter().map(encode_cost_adjustment).collect(),
        reductions: reductions.iter().map(encode_cost_adjustment).collect(),
        minimums: minimums.iter().map(encode_cost_minimum).collect(),
        chosen_variables: chosen_variables
            .iter()
            .map(|(key, value)| wire::IntegerEntry {
                key: Some(encode_variable_id(*key)),
                value: value.get(),
            })
            .collect(),
        calculation_order: calculation_order
            .iter()
            .map(|value| encode_cost_stage(*value))
            .collect(),
    }
}

pub(crate) fn decode_cost(value: wire::LockedCost) -> Result<LockedCost, WireError> {
    let mut chosen_variables = std::collections::BTreeMap::new();
    for entry in value.chosen_variables {
        if chosen_variables
            .insert(
                decode_variable_id(entry.key, "locked_cost.variables.key")?,
                entry.value.into(),
            )
            .is_some()
        {
            return Err(WireError::new(
                super::super::WireErrorKind::DuplicateKey,
                "locked_cost.variables",
            ));
        }
    }
    Ok(LockedCost {
        alternatives: value
            .alternatives
            .into_iter()
            .map(decode_cost_alternative)
            .collect::<Result<_, _>>()?,
        selected_alternative: value
            .selected_alternative
            .map(|value| {
                u16::try_from(value).map_err(|_| {
                    WireError::new(
                        super::super::WireErrorKind::OutOfRange,
                        "locked_cost.alternative",
                    )
                })
            })
            .transpose()?,
        components: value
            .components
            .into_iter()
            .map(decode_cost_component)
            .collect::<Result<_, _>>()?,
        additions: value
            .additions
            .into_iter()
            .map(decode_cost_adjustment)
            .collect::<Result<_, _>>()?,
        increases: value
            .increases
            .into_iter()
            .map(decode_cost_adjustment)
            .collect::<Result<_, _>>()?,
        reductions: value
            .reductions
            .into_iter()
            .map(decode_cost_adjustment)
            .collect::<Result<_, _>>()?,
        minimums: value
            .minimums
            .into_iter()
            .map(decode_cost_minimum)
            .collect::<Result<_, _>>()?,
        chosen_variables,
        calculation_order: value
            .calculation_order
            .into_iter()
            .map(decode_cost_stage)
            .collect::<Result<_, _>>()?,
    })
}

pub(crate) fn encode_cost_alternative(value: &CostAlternative) -> wire::CostAlternative {
    let CostAlternative {
        id,
        components,
        source,
    } = value;
    wire::CostAlternative {
        id: u32::from(*id),
        components: components.iter().map(encode_cost_component).collect(),
        source: Some(encode_source(source)),
    }
}

pub(crate) fn decode_cost_alternative(
    value: wire::CostAlternative,
) -> Result<CostAlternative, WireError> {
    Ok(CostAlternative {
        id: u16::try_from(value.id).map_err(|_| {
            WireError::new(
                super::super::WireErrorKind::OutOfRange,
                "cost_alternative.id",
            )
        })?,
        components: value
            .components
            .into_iter()
            .map(decode_cost_component)
            .collect::<Result<_, _>>()?,
        source: decode_source(required(value.source, "cost_alternative.source")?)?,
    })
}

pub(crate) fn encode_cost_component(value: &CostComponent) -> wire::CostComponent {
    use wire::cost_component::Kind;
    let CostComponent { id, kind, source } = value;
    wire::CostComponent {
        id: Some(encode_cost_component_id(*id)),
        kind: Some(match kind {
            CostComponentKind::Mana(requirement) => Kind::Mana(encode_requirement(requirement)),
            CostComponentKind::NonMana(rule) => Kind::NonmanaRule(encode_rule_tag(*rule)),
        }),
        source: source.as_ref().map(encode_source),
    }
}

pub(crate) fn decode_cost_component(
    value: wire::CostComponent,
) -> Result<CostComponent, WireError> {
    use wire::cost_component::Kind;
    let kind = match required(value.kind, "cost_component.kind")? {
        Kind::Mana(value) => CostComponentKind::Mana(decode_requirement(value)?),
        Kind::NonmanaRule(value) => {
            CostComponentKind::NonMana(decode_rule_tag(Some(value), "cost_component.nonmana_rule")?)
        }
    };
    Ok(CostComponent {
        id: decode_cost_component_id(value.id, "cost_component.id")?,
        kind,
        source: value.source.map(decode_source).transpose()?,
    })
}

pub(crate) fn encode_cost_adjustment(value: &CostAdjustment) -> wire::CostAdjustment {
    let CostAdjustment { source, amount } = value;
    wire::CostAdjustment {
        source: Some(encode_source(source)),
        amount: amount.get(),
    }
}

pub(crate) fn decode_cost_adjustment(
    value: wire::CostAdjustment,
) -> Result<CostAdjustment, WireError> {
    Ok(CostAdjustment {
        source: decode_source(required(value.source, "cost_adjustment.source")?)?,
        amount: value.amount.into(),
    })
}

pub(crate) fn encode_cost_minimum(value: &CostMinimum) -> wire::CostMinimum {
    let CostMinimum { source, minimum } = value;
    wire::CostMinimum {
        source: Some(encode_source(source)),
        minimum: minimum.get(),
    }
}

pub(crate) fn decode_cost_minimum(value: wire::CostMinimum) -> Result<CostMinimum, WireError> {
    Ok(CostMinimum {
        source: decode_source(required(value.source, "cost_minimum.source")?)?,
        minimum: value.minimum.into(),
    })
}

pub(crate) const fn encode_cost_stage(value: CostStage) -> i32 {
    match value {
        CostStage::Alternative => wire::CostStage::Alternative as i32,
        CostStage::Additional => wire::CostStage::Additional as i32,
        CostStage::Increase => wire::CostStage::Increase as i32,
        CostStage::Reduction => wire::CostStage::Reduction as i32,
        CostStage::Minimum => wire::CostStage::Minimum as i32,
    }
}

pub(crate) fn decode_cost_stage(value: i32) -> Result<CostStage, WireError> {
    match wire::CostStage::try_from(value) {
        Ok(wire::CostStage::Alternative) => Ok(CostStage::Alternative),
        Ok(wire::CostStage::Additional) => Ok(CostStage::Additional),
        Ok(wire::CostStage::Increase) => Ok(CostStage::Increase),
        Ok(wire::CostStage::Reduction) => Ok(CostStage::Reduction),
        Ok(wire::CostStage::Minimum) => Ok(CostStage::Minimum),
        Ok(wire::CostStage::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "locked_cost.calculation_order",
        )),
    }
}

pub(crate) fn encode_requirement(value: &ManaRequirement) -> wire::ManaRequirement {
    let (kind, amount) = match value {
        ManaRequirement::Generic(value) => (wire::ManaRequirementKind::Generic as i32, value.get()),
        ManaRequirement::Colored(color, value) => {
            let kind = match color {
                crate::state::Color::White => wire::ManaRequirementKind::White,
                crate::state::Color::Blue => wire::ManaRequirementKind::Blue,
                crate::state::Color::Black => wire::ManaRequirementKind::Black,
                crate::state::Color::Red => wire::ManaRequirementKind::Red,
                crate::state::Color::Green => wire::ManaRequirementKind::Green,
            };
            (kind as i32, value.get())
        }
        ManaRequirement::Hybrid(first, second, value) => (
            super::super::mana_requirement_kind::encode_hybrid_colors(*first, *second),
            value.get(),
        ),
        ManaRequirement::Colorless(value) => {
            (wire::ManaRequirementKind::Colorless as i32, value.get())
        }
        ManaRequirement::Snow(value) => (wire::ManaRequirementKind::Snow as i32, value.get()),
    };
    wire::ManaRequirement { kind, amount }
}

pub(crate) fn decode_requirement(
    value: wire::ManaRequirement,
) -> Result<ManaRequirement, WireError> {
    let amount = value.amount.into();
    if let Some(requirement) =
        super::super::mana_requirement_kind::decode_hybrid_requirement(value.kind, amount)
    {
        return Ok(requirement);
    }
    match wire::ManaRequirementKind::try_from(value.kind) {
        Ok(wire::ManaRequirementKind::Generic) => Ok(ManaRequirement::Generic(amount)),
        Ok(wire::ManaRequirementKind::White) => {
            Ok(ManaRequirement::Colored(crate::state::Color::White, amount))
        }
        Ok(wire::ManaRequirementKind::Blue) => {
            Ok(ManaRequirement::Colored(crate::state::Color::Blue, amount))
        }
        Ok(wire::ManaRequirementKind::Black) => {
            Ok(ManaRequirement::Colored(crate::state::Color::Black, amount))
        }
        Ok(wire::ManaRequirementKind::Red) => {
            Ok(ManaRequirement::Colored(crate::state::Color::Red, amount))
        }
        Ok(wire::ManaRequirementKind::Green) => {
            Ok(ManaRequirement::Colored(crate::state::Color::Green, amount))
        }
        Ok(wire::ManaRequirementKind::Colorless) => Ok(ManaRequirement::Colorless(amount)),
        Ok(wire::ManaRequirementKind::Snow) => Ok(ManaRequirement::Snow(amount)),
        Ok(
            wire::ManaRequirementKind::HybridWhiteBlue
            | wire::ManaRequirementKind::HybridWhiteBlack
            | wire::ManaRequirementKind::HybridWhiteRed
            | wire::ManaRequirementKind::HybridWhiteGreen
            | wire::ManaRequirementKind::HybridBlueBlack
            | wire::ManaRequirementKind::HybridBlueRed
            | wire::ManaRequirementKind::HybridBlueGreen
            | wire::ManaRequirementKind::HybridBlackRed
            | wire::ManaRequirementKind::HybridBlackGreen
            | wire::ManaRequirementKind::HybridRedGreen,
        ) => unreachable!("decoded hybrid first"),
        Ok(wire::ManaRequirementKind::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "mana_requirement.kind",
        )),
    }
}

pub(crate) fn encode_payment(value: &PaymentRecord) -> wire::PaymentRecord {
    let PaymentRecord { payments } = value;
    wire::PaymentRecord {
        payments: payments
            .iter()
            .map(
                |Payment {
                     requirement,
                     source,
                     produced_by,
                     amount,
                     riders,
                     kind,
                     snow,
                     restrictions,
                 }| wire::Payment {
                    requirement: Some(encode_cost_component_id(*requirement)),
                    source: Some(encode_source(source)),
                    produced_by: Some(core::EventSeq {
                        value: produced_by.0,
                    }),
                    amount: amount.get(),
                    riders: riders.iter().copied().map(encode_mana_rider_id).collect(),
                    kind: encode_mana_kind(*kind),
                    snow: *snow,
                    restrictions: restrictions
                        .iter()
                        .copied()
                        .map(encode_mana_restriction_id)
                        .collect(),
                },
            )
            .collect(),
    }
}

pub(crate) fn decode_payment(value: wire::PaymentRecord) -> Result<PaymentRecord, WireError> {
    value
        .payments
        .into_iter()
        .map(|value| {
            Ok(Payment {
                requirement: decode_cost_component_id(value.requirement, "payment.requirement")?,
                source: decode_source(required(value.source, "payment.source")?)?,
                produced_by: EventSeq(required(value.produced_by, "payment.produced_by")?.value),
                amount: value.amount.into(),
                riders: value
                    .riders
                    .into_iter()
                    .map(|rider| decode_mana_rider_id(Some(rider), "payment.riders"))
                    .collect::<Result<_, _>>()?,
                kind: decode_mana_kind(value.kind)?,
                snow: value.snow,
                restrictions: value
                    .restrictions
                    .into_iter()
                    .map(|restriction| {
                        decode_mana_restriction_id(Some(restriction), "payment.restrictions")
                    })
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect::<Result<Vec<_>, WireError>>()
        .map(|payments| PaymentRecord { payments })
}

#[cfg(test)]
mod kicker_choice_tests {
    use super::{decode_choices, encode_choices};
    use crate::state::{StackChoices, VariableId};

    #[test]
    fn private_payment_variable_survives_kicker_round_trip() {
        crate::wire::recipient_graph::announcements::web_slinging_tests::election_roundtrips_execution_and_recipient_graph();
        crate::wire::recipient_graph::announcements::surge_choices_tests::election_roundtrips_execution_and_recipient_graph();
        super::multikicker_tests::payment_counts_round_trip_and_refuse_malformed_counts();
        super::bargain_tests::bargain_election_round_trips_independently_of_other_costs();
        crate::wire::collect_evidence_tests::collection_event_round_trips_and_requires_game_and_player();
        crate::wire::recipient_graph::announcements::blitz_choices_tests::blitz_keeps_bargain_and_evidence_choices_and_wire_tags_distinct();
        crate::wire::dash_tests::election_roundtrips();
        super::sneak_tests::choices_round_trip_sneak_defender();
        super::buyback_tests::buyback_election_round_trips_independently_of_kicker();
        crate::wire::warp_cost::tests::election_roundtrip_and_unknown_tag_refusal();
        super::emerge_tests::casting_choice_roundtrips_and_unknown_tags_refuse();
        super::evoke_tests::evoke_election_roundtrips_without_becoming_a_variable();
        for times_kicked in [0, 1, 3] {
            let mut choices = StackChoices {
                times_kicked,
                evoked: false,
                surged: false.into(),
                offered: None,
                waiver_declined: false,
                warped: vizier_magic::state::WarpCost::Unpaid,
                blitzed: vizier_magic::state::BlitzCost::Unpaid,
                dashed: vizier_magic::state::DashCost::Unpaid,
                freerunning: vizier_magic::state::FreerunningCost::Unpaid,
                prowl: vizier_magic::state::ProwlCost::Unpaid,
                spectacle: vizier_magic::state::SpectacleCost::Unpaid,
                ..StackChoices::default()
            };
            choices.variables.insert(VariableId(u32::MAX), 1.into());
            let encoded = encode_choices(&choices);
            assert_eq!(decode_choices(encoded).expect("decode choices"), choices);
        }
    }
}

#[cfg(test)]
mod evoke_tests {
    pub(super) fn evoke_election_roundtrips_without_becoming_a_variable() {
        for evoked in [true, false] {
            let choices = crate::state::StackChoices {
                evoked,
                ..Default::default()
            };
            let wire = super::encode_choices_for_execution(&choices);
            assert_eq!(wire.evoked, evoked);
            assert!(wire.variables.is_empty());
            assert_eq!(super::decode_choices_for_execution(wire).unwrap(), choices);
        }
    }
}

#[cfg(test)]
mod sneak_tests {
    pub(super) fn choices_round_trip_sneak_defender() {
        use crate::state::{DefenderRef, SneakCostElection, StackChoices};
        let mut choices = StackChoices {
            sneak: Some(SneakCostElection),
            ..Default::default()
        };
        choices.set_sneak_defender(Some((
            DefenderRef::Player(vizier_core::PlayerId(2)),
            vizier_core::PlayerId(2),
        )));
        assert_eq!(
            super::decode_choices(super::encode_choices(&choices)).unwrap(),
            choices
        );
    }
}

#[cfg(test)]
#[test]
fn explicit_empty_mode_choice_checkpoint_round_trips_and_refuses_invalid_tags() {
    let choices = StackChoices {
        empty_modes_selected: true,
        ..Default::default()
    };
    let encoded = encode_choices_for_execution(&choices);
    assert_eq!(encoded.empty_modes_selected, 1);
    assert_eq!(
        decode_choices_for_execution(encoded.clone()).unwrap(),
        choices
    );
    let mut invalid = encoded.clone();
    invalid.empty_modes_selected = 2;
    assert!(decode_choices_for_execution(invalid).is_err());
    let mut mixed = encoded;
    mixed.modes.push(encode_mode_id(crate::state::ModeId(1)));
    assert!(decode_choices_for_execution(mixed).is_err());
}
