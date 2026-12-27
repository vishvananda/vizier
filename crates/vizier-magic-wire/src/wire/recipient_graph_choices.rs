//! Encode and decode typed casting choices without allocating engine identities.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::{
    ModeId, SemanticAnnouncementChoices, SemanticDivision, SemanticObjectReference, TargetSpecId,
    VariableId, WireError, Wired, invalid, mtg, proto,
};
use crate::wire::web_slinging::decode as decode_web_slinging;

pub(super) fn decode(
    choices: proto::Choices,
    reference: &impl Fn(mtg::ObjectReference) -> Wired<SemanticObjectReference>,
) -> Wired<SemanticAnnouncementChoices> {
    if choices.kicked != (choices.times_kicked > 0) {
        return Err(invalid("graph.choices.times_kicked"));
    }
    let empty_modes_selected = match choices.empty_modes_selected {
        0 => false,
        1 if choices.modes.is_empty() => true,
        _ => return Err(invalid("graph.choices.empty_modes_selected")),
    };
    Ok::<_, WireError>(SemanticAnnouncementChoices {
        empty_modes_selected,
        collect_evidence: choices
            .collect_evidence
            .map(|value| {
                Ok::<_, WireError>((
                    u16::try_from(value.minimum).map_err(|_| invalid("graph.evidence.minimum"))?,
                    value
                        .selected
                        .into_iter()
                        .map(reference)
                        .collect::<Wired<_>>()?,
                ))
            })
            .transpose()?,
        splices: choices
            .splices
            .into_iter()
            .map(|text| {
                Ok(vizier_magic::SemanticSplicedText {
                    face: vizier_content_magic::FaceDefId::from_index(text.face),
                    ability_ordinal: text.ability_ordinal,
                    source: text.source.map(reference).transpose()?,
                })
            })
            .collect::<Wired<_>>()?,
        gift: super::decode_gift(choices.gift)?,
        mode_chooser: choices.mode_chooser.map(vizier_core::PlayerId),
        target_chooser: choices.target_chooser.map(vizier_core::PlayerId),
        cost_recipient: choices.cost_recipient.map(vizier_core::PlayerId),
        main_phase_caster: choices.main_phase_caster.map(vizier_core::PlayerId),
        held_as_cast: choices.held_as_cast,
        cast_outside_sorcery_timing: crate::wire::cast_timing::decode(
            choices.cast_outside_sorcery_timing,
        )?,
        times_kicked: choices.times_kicked,
        second_kicker: crate::wire::second_kicker::decode(
            choices.second_kicker,
            choices.times_kicked,
        )?,
        replicate_payments: crate::wire::replicate::decode_elections(choices.replicate_payments)?,
        teamwork_paid: match choices.teamwork_paid {
            0 => false.into(),
            1 => true.into(),
            2 => vizier_magic::state::TeamworkPayment::Declined,
            _ => return Err(invalid("graph.choices.teamwork_paid")),
        },
        bargained: match choices.bargained {
            0 => false.into(),
            1 => true.into(),
            _ => return Err(invalid("graph.choices.bargained")),
        },
        offspring: crate::wire::offspring_cost::decode(choices.offspring)?,
        casualty_paid: crate::wire::casualty_payment::decode(choices.casualty_paid)?,
        buyback_paid: choices.buyback_paid,
        waiver_declined: choices.waiver_declined,
        evoked: choices.evoked,
        web_slinging: decode_web_slinging(choices.web_slinging)?,
        surged: crate::wire::surge_cost::decode(choices.surged)?,
        offered: choices
            .offered_cost_ability
            .map(vizier_content_magic::AbilityDefId::from_index),
        emerged: crate::wire::emerge_cost::decode(choices.emerged)?,
        warped: crate::wire::warp_cost::decode(choices.warped)?,
        blitzed: crate::wire::blitz_cost::decode(choices.blitzed)?,
        dashed: crate::wire::dash_cost::decode(choices.dashed)?,
        freerunning: crate::wire::freerunning_cost::decode(choices.freerunning)?,
        prowl: crate::wire::prowl_cost::decode(choices.prowl)?,
        spectacle: crate::wire::spectacle_cost::decode(choices.spectacle)?,
        sneak: choices.sneak.map(|_| crate::state::SneakCostElection),
        modes: choices.modes.into_iter().map(ModeId).collect(),
        variables: choices
            .variables
            .into_iter()
            .map(|variable| (VariableId(variable.variable), variable.value.into()))
            .collect(),
        restrictions: choices.restrictions.into_iter().map(TargetSpecId).collect(),
        divisions: choices
            .divisions
            .into_iter()
            .map(|division| {
                Ok(SemanticDivision {
                    group: u16::try_from(division.group).map_err(|_| invalid("graph.division"))?,
                    target: u16::try_from(division.target)
                        .map_err(|_| invalid("graph.division"))?,
                    amount: division.amount.into(),
                })
            })
            .collect::<Wired<_>>()?,
    })
}

pub(super) fn encode(choices: &SemanticAnnouncementChoices) -> Wired<proto::Choices> {
    if choices.empty_modes_selected && !choices.modes.is_empty() {
        return Err(invalid("graph.choices.empty_modes_selected"));
    }
    Ok::<_, WireError>(proto::Choices {
        collect_evidence: super::encode_evidence(choices.collect_evidence.as_ref())?,
        splices: choices
            .splices
            .iter()
            .map(|text| {
                Ok(proto::SplicedText {
                    face: text.face.index(),
                    ability_ordinal: text.ability_ordinal,
                    source: text
                        .source
                        .as_ref()
                        .map(|source| {
                            super::ids::reference(source)
                                .map(|source| super::encode_reference(&source))
                        })
                        .transpose()?,
                })
            })
            .collect::<Wired<_>>()?,
        gift: match choices.gift {
            vizier_magic::state::GiftPromise::Unannounced => None,
            vizier_magic::state::GiftPromise::Declined => {
                Some(proto::choices::Gift::GiftDeclined(true))
            }
            vizier_magic::state::GiftPromise::Promised(player) => {
                Some(proto::choices::Gift::GiftRecipient(player.0))
            }
        },
        kicked: choices.times_kicked > 0,
        teamwork_paid: choices.teamwork_paid.tag(),
        mode_chooser: choices.mode_chooser.map(|player| player.0),
        target_chooser: choices.target_chooser.map(|player| player.0),
        cost_recipient: choices.cost_recipient.map(|player| player.0),
        main_phase_caster: choices.main_phase_caster.map(|player| player.0),
        held_as_cast: choices.held_as_cast,
        cast_outside_sorcery_timing: crate::wire::cast_timing::encode(
            choices.cast_outside_sorcery_timing,
        ),
        times_kicked: choices.times_kicked,
        second_kicker: crate::wire::second_kicker::encode(choices.second_kicker),
        replicate_payments: crate::wire::replicate::encode_elections(&choices.replicate_payments),
        bargained: u32::from(choices.bargained.is_paid()),
        offspring: crate::wire::offspring_cost::encode(choices.offspring),
        casualty_paid: crate::wire::casualty_payment::encode(choices.casualty_paid),
        buyback_paid: choices.buyback_paid,
        waiver_declined: choices.waiver_declined,
        evoked: choices.evoked,
        web_slinging: u32::from(choices.web_slinging),
        surged: crate::wire::surge_cost::encode(choices.surged),
        offered_cost_ability: choices
            .offered
            .map(vizier_content_magic::AbilityDefId::index),
        emerged: crate::wire::emerge_cost::encode(choices.emerged),
        sneak: choices.sneak.map(|_| mtg::Empty {}),
        warped: crate::wire::warp_cost::encode(choices.warped),
        blitzed: crate::wire::blitz_cost::encode(choices.blitzed),
        dashed: crate::wire::dash_cost::encode(choices.dashed),
        freerunning: crate::wire::freerunning_cost::encode(choices.freerunning),
        prowl: crate::wire::prowl_cost::encode(choices.prowl),
        spectacle: crate::wire::spectacle_cost::encode(choices.spectacle),
        modes: choices.modes.iter().map(|mode| mode.0).collect(),
        empty_modes_selected: u32::from(choices.empty_modes_selected),
        variables: choices
            .variables
            .iter()
            .map(|(variable, value)| proto::Variable {
                variable: variable.0,
                value: value.get(),
            })
            .collect(),
        restrictions: choices.restrictions.iter().map(|spec| spec.0).collect(),
        divisions: choices
            .divisions
            .iter()
            .map(|division| proto::Division {
                group: u32::from(division.group),
                target: u32::from(division.target),
                amount: division.amount.get(),
            })
            .collect(),
    })
}

#[cfg(test)]
#[path = "recipient_graph_addendum_tests.rs"]
pub(super) mod addendum_tests;

#[cfg(test)]
#[path = "recipient_graph_flash_cleanup_tests.rs"]
pub(super) mod flash_cleanup_tests;

#[cfg(test)]
#[test]
fn explicit_empty_mode_choice_recipient_refuses_unknown_and_mixed_tags() {
    let value = proto::Choices {
        empty_modes_selected: 1,
        ..Default::default()
    };
    let choices = decode(value.clone(), &|_| unreachable!()).unwrap();
    assert!(choices.empty_modes_selected);
    assert_eq!(encode(&choices).unwrap(), value);
    let mut invalid = value.clone();
    invalid.empty_modes_selected = 2;
    assert!(decode(invalid, &|_| unreachable!()).is_err());
    let mut mixed = value;
    mixed.modes.push(1);
    assert!(decode(mixed, &|_| unreachable!()).is_err());
}
