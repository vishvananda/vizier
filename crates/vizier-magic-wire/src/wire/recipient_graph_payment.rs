//! A suspended payment's recipient-bound announcement and staged sources.

use super::super::{decode_requirement, encode_requirement};
use vizier_content_magic::AbilityDefId;
use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, SemanticCounterOffer, SemanticEffectHandle, SemanticEffectManaOffer,
    SemanticPendingPayment, SemanticPendingSubject, SemanticSuspendedManaAbility,
    SemanticTriggeredManaSelection,
};

use super::{
    WireError, WireErrorKind, Wired, decode_mana_kind, encode_cast_face, encode_mana_kind,
    encode_pending_subject, encode_selected_sources, nonzero, proto, references, required,
    semantic_cast_subject, semantic_references, semantic_selected_sources,
};

const MAX_SELECTED_SPECIAL_SOURCES: usize = 128;
const MAX_SELECTED_FLOATING: usize = vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES;
const MAX_PAYMENT_OFFERS: usize = vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES;
const MAX_TRIGGERED_MANA: usize = 128;

use super::combat_declaration as combat;

fn drawn_card_queue(subject: SemanticPendingSubject, cards: &[u64]) -> Wired<Vec<AnalysisHandle>> {
    let field = "graph.pending_payment.drawn_card_life_queue";
    if cards.len() > MAX_PAYMENT_OFFERS {
        return Err(WireError::new(WireErrorKind::OutOfRange, field));
    }
    if !cards.is_empty() && !matches!(subject, SemanticPendingSubject::ResolutionAbility(_)) {
        return Err(WireError::new(WireErrorKind::InvalidDomain, field));
    }
    let mut seen = std::collections::BTreeSet::new();
    cards
        .iter()
        .map(|card| {
            let handle = AnalysisHandle(nonzero(*card, field)?);
            if !seen.insert(handle) {
                return Err(WireError::new(WireErrorKind::InvalidDomain, field));
            }
            Ok(handle)
        })
        .collect()
}

fn check_combat_subject(subject: SemanticPendingSubject, declaration: bool) -> Wired<()> {
    if (subject == SemanticPendingSubject::CombatDeclaration) != declaration {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.pending_payment.combat_declaration",
        ));
    }
    Ok(())
}

fn check_mode_position(
    subject: SemanticPendingSubject,
    position: Option<u32>,
    instruction_payment: bool,
) -> Wired<()> {
    if let Some(position) = position {
        let field = "graph.pending_payment.mode_position";
        if position == 0 || position > 64 {
            return Err(WireError::new(WireErrorKind::OutOfRange, field));
        }
        if instruction_payment || !subject.is_resolving_spell() {
            return Err(WireError::new(WireErrorKind::InvalidDomain, field));
        }
    }
    Ok(())
}

fn payment_subject(
    handle: u64,
    kind: u32,
    ordinal: Option<u32>,
    cast_face: Option<u32>,
) -> Wired<SemanticPendingSubject> {
    if (handle, kind, ordinal, cast_face) == (0, 8, None, None) {
        return Ok(SemanticPendingSubject::CombatDeclaration);
    }
    semantic_cast_subject(
        handle,
        kind,
        ordinal,
        cast_face,
        "graph.pending_payment.subject",
    )
}

fn check_payment_sizes(
    sources: usize,
    special: usize,
    sacrifices: usize,
    floating: usize,
    remaining: usize,
) -> Wired<()> {
    for (size, field) in [
        (sources, "graph.pending_payment.offered_sources"),
        (special, "graph.pending_payment.offered_special_sources"),
        (sacrifices, "graph.pending_payment.offered_sacrifices"),
        (floating, "graph.pending_payment.choosable_floating"),
        (remaining, "graph.pending_payment.remaining"),
    ] {
        if size > MAX_PAYMENT_OFFERS {
            return Err(WireError::new(WireErrorKind::OutOfRange, field));
        }
    }
    Ok(())
}

pub(super) fn encode_suspended_mana_ability(
    value: &SemanticSuspendedManaAbility,
) -> Wired<proto::SuspendedManaAbility> {
    Ok(proto::SuspendedManaAbility {
        next_mana_trigger: value.next_mana_trigger,
        activation: encode_selected_sources(std::slice::from_ref(&value.activation))
            .into_iter()
            .next(),
        triggered_mana: value
            .triggered_mana
            .as_deref()
            .map(encode_rewards)
            .transpose()?,
    })
}

fn encode_rewards(
    selected: &[SemanticTriggeredManaSelection],
) -> Wired<proto::TriggeredManaSelections> {
    if selected.len() > MAX_TRIGGERED_MANA {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.triggered_mana",
        ));
    }
    Ok(proto::TriggeredManaSelections {
        selections: selected
            .iter()
            .map(|selection| proto::TriggeredManaSelection {
                source: selection.source.0,
                ability: selection.ability.index(),
                amount: selection.amount.get(),
                produced_kind: selection.produced_kind.map(encode_mana_kind),
            })
            .collect(),
    })
}

fn decode_rewards(
    value: proto::TriggeredManaSelections,
) -> Wired<Vec<SemanticTriggeredManaSelection>> {
    if value.selections.len() > MAX_TRIGGERED_MANA {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.triggered_mana",
        ));
    }
    let mut distinct = std::collections::BTreeSet::new();
    value
        .selections
        .into_iter()
        .map(|selection| {
            if !distinct.insert((selection.source, selection.ability)) {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "graph.triggered_mana",
                ));
            }
            Ok(SemanticTriggeredManaSelection {
                source: AnalysisHandle(nonzero(selection.source, "graph.triggered_mana.source")?),
                ability: AbilityDefId::from_index(selection.ability),
                amount: std::num::NonZeroU32::new(selection.amount).ok_or_else(|| {
                    WireError::new(WireErrorKind::InvalidDomain, "graph.triggered_mana.amount")
                })?,
                produced_kind: selection.produced_kind.map(decode_mana_kind).transpose()?,
            })
        })
        .collect()
}

fn decode_source_rewards(
    values: Vec<proto::PendingManaRewards>,
) -> Wired<vizier_magic::SemanticPaymentTriggeredMana> {
    if values.len() > MAX_PAYMENT_OFFERS {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_payment.source_rewards",
        ));
    }
    let mut rewards = vizier_magic::SemanticPaymentTriggeredMana::new();
    for value in values {
        let source = AnalysisHandle(nonzero(
            value.source,
            "graph.pending_payment.source_rewards.source",
        )?);
        let selection = decode_rewards(required(
            value.rewards,
            "graph.pending_payment.source_rewards.rewards",
        )?)?;
        if rewards.insert(source, selection).is_some() {
            return Err(WireError::new(
                WireErrorKind::InvalidDomain,
                "graph.pending_payment.source_rewards",
            ));
        }
    }
    Ok(rewards)
}

pub(super) fn semantic_suspended_mana_ability(
    value: proto::SuspendedManaAbility,
) -> Wired<SemanticSuspendedManaAbility> {
    let triggered_mana = value.triggered_mana.map(decode_rewards).transpose()?;
    let mut activation = semantic_selected_sources(
        vec![required(
            value.activation,
            "graph.suspended_mana_ability.activation",
        )?],
        "graph.suspended_mana_ability.activation.source",
    )?;
    Ok(SemanticSuspendedManaAbility {
        next_mana_trigger: value.next_mana_trigger,
        activation: activation.pop().ok_or_else(|| {
            WireError::new(
                WireErrorKind::InvalidDomain,
                "graph.suspended_mana_ability.activation",
            )
        })?,
        triggered_mana,
    })
}

pub(super) fn encode_pending_payment(
    payment: &SemanticPendingPayment,
) -> Wired<proto::PendingPayment> {
    check_combat_subject(payment.subject, payment.combat_declaration.is_some())?;
    check_mode_position(
        payment.subject,
        payment.mode_position,
        payment.instruction_payment,
    )?;
    check_payment_sizes(
        payment.offered_sources.len(),
        payment.offered_special_sources.len(),
        payment.offered_sacrifices.len() + payment.offered_counters.len(),
        payment.choosable_floating.len(),
        payment.remaining.len(),
    )?;
    if payment
        .assist
        .as_ref()
        .and_then(|(_, _, contribution)| contribution.as_ref())
        .is_some_and(|selection| !selection.floating_assignments.is_empty())
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "assist.contribution",
        ));
    }
    if payment.selected_special_sources.len() > MAX_SELECTED_SPECIAL_SOURCES {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_payment.selected_special_sources",
        ));
    }
    if payment.selected_floating.len() > MAX_SELECTED_FLOATING {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_payment.selected_floating",
        ));
    }
    if payment.drawn_card_life_queue.len() > MAX_PAYMENT_OFFERS {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_payment.drawn_card_life_queue",
        ));
    }
    let queue = payment
        .drawn_card_life_queue
        .iter()
        .map(|card| card.0)
        .collect::<Vec<_>>();
    drawn_card_queue(payment.subject, &queue)?;
    let (subject, subject_kind, ability_ordinal) = encode_pending_subject(payment.subject);
    Ok(proto::PendingPayment {
        assist: payment
            .assist
            .as_ref()
            .map(|(caster, assistant, contribution)| proto::AssistPayment {
                caster: caster.0,
                assistant: assistant.0,
                mana_windows: payment.assist_mana_windows.as_ref().map(|windows| {
                    proto::AssistManaWindows {
                        assistant: windows.assistant.as_deref().map(|sources| {
                            proto::AssistManaWindow {
                                sources: encode_selected_sources(sources),
                            }
                        }),
                        caster: windows
                            .caster
                            .as_deref()
                            .map(|sources| proto::AssistManaWindow {
                                sources: encode_selected_sources(sources),
                            }),
                    }
                }),
                contribution: contribution.as_ref().map(|selection| {
                    crate::wire::analysis_action::encode(&vizier_magic::SimulationAction {
                        player: *assistant,
                        kind: vizier_magic::SimulationActionKind::Pay(selection.clone()),
                    })
                }),
            }),
        cast_face: encode_cast_face(payment.subject),
        subject,
        subject_kind,
        combat_declaration: combat::encode(payment.combat_declaration.as_ref())?,
        command_player: payment.command_player.0,
        decision_player: payment.decision_player.0,
        announcement: Some(references(&payment.announcement)?),
        selected_sources: encode_selected_sources(&payment.selected_sources),
        source_rewards: payment
            .selected_mana_rewards
            .iter()
            .map(|(source, rewards)| {
                Ok(proto::PendingManaRewards {
                    source: source.0,
                    rewards: Some(encode_rewards(rewards)?),
                })
            })
            .collect::<Wired<_>>()?,
        selected_special_sources: payment
            .selected_special_sources
            .iter()
            .map(|handle| handle.0)
            .collect(),
        selected_floating: payment.selected_floating.clone(),
        offered_sources: encode_selected_sources(&payment.offered_sources),
        offered_special_sources: payment
            .offered_special_sources
            .iter()
            .map(|offer| proto::EffectManaOffer {
                effect: offer.effect.0,
                mana_kind: encode_mana_kind(offer.mana_kind),
            })
            .collect(),
        offered_sacrifices: payment
            .offered_sacrifices
            .iter()
            .map(|handle| handle.0)
            .collect(),
        offered_counters: payment
            .offered_counters
            .iter()
            .map(|offer| proto::OfferedCounter {
                object: offer.object.0,
                kind: Some(vizier_protocol::vizier::mtg::v2::CounterKindId {
                    value: offer.kind.0,
                }),
            })
            .collect(),
        choosable_floating: payment.choosable_floating.clone(),
        cancelable: payment.cancelable,
        remaining: payment
            .remaining
            .iter()
            .map(|requirement| {
                let encoded = encode_requirement(requirement);
                (encoded.amount >= 0).then_some(encoded).ok_or_else(|| {
                    WireError::new(
                        WireErrorKind::InvalidDomain,
                        "graph.pending_payment.remaining",
                    )
                })
            })
            .collect::<Wired<_>>()?,
        mana_ability: payment
            .mana_ability
            .as_ref()
            .map(encode_suspended_mana_ability)
            .transpose()?,
        ability_ordinal,
        drawn_card_life_queue: queue,
        instruction_payment: payment.instruction_payment,
        mode_position: payment.mode_position,
    })
}

pub(super) fn semantic_pending_payment(
    value: proto::PendingPayment,
) -> Wired<SemanticPendingPayment> {
    let subject = payment_subject(
        value.subject,
        value.subject_kind,
        value.ability_ordinal,
        value.cast_face,
    )?;
    check_combat_subject(subject, value.combat_declaration.is_some())?;
    check_mode_position(subject, value.mode_position, value.instruction_payment)?;
    let queue = drawn_card_queue(subject, &value.drawn_card_life_queue)?;
    check_payment_sizes(
        value.offered_sources.len(),
        value.offered_special_sources.len(),
        value.offered_sacrifices.len() + value.offered_counters.len(),
        value.choosable_floating.len(),
        value.remaining.len(),
    )?;
    if value.selected_special_sources.len() > MAX_SELECTED_SPECIAL_SOURCES {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_payment.selected_special_sources",
        ));
    }
    if value.selected_floating.len() > MAX_SELECTED_FLOATING {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_payment.selected_floating",
        ));
    }
    let assist_mana_windows = value
        .assist
        .as_ref()
        .and_then(|assist| assist.mana_windows.as_ref())
        .map(|windows| {
            let decode_window = |window: &proto::AssistManaWindow| {
                if window.sources.len() > 32 {
                    return Err(WireError::new(
                        WireErrorKind::OutOfRange,
                        "assist.mana_windows.sources",
                    ));
                }
                semantic_selected_sources(window.sources.clone(), "assist.mana_windows.source")
            };
            Ok::<_, WireError>(vizier_magic::SemanticAssistManaWindows {
                assistant: windows.assistant.as_ref().map(decode_window).transpose()?,
                caster: windows.caster.as_ref().map(decode_window).transpose()?,
            })
        })
        .transpose()?;
    let assist = value
        .assist
        .map(|a| {
            let contribution = a
                .contribution
                .map(crate::wire::analysis_action::decode)
                .transpose()?;
            let contribution = match contribution {
                None => None,
                Some(vizier_magic::SimulationAction {
                    player,
                    kind: vizier_magic::SimulationActionKind::Pay(selection),
                }) if player.0 == a.assistant
                    && selection.assist_player.is_none()
                    && selection.floating_assignments.is_empty()
                    && selection.assist_amount.is_some_and(|n| n >= 0) =>
                {
                    Some(selection)
                }
                Some(_) => {
                    return Err(WireError::new(
                        WireErrorKind::InvalidDomain,
                        "assist.contribution",
                    ));
                }
            };
            Ok::<_, WireError>((PlayerId(a.caster), PlayerId(a.assistant), contribution))
        })
        .transpose()?;
    Ok(SemanticPendingPayment {
        assist,
        assist_mana_windows,
        combat_declaration: combat::decode(value.combat_declaration)?,
        subject,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        announcement: semantic_references(required(
            value.announcement,
            "graph.pending_payment.announcement",
        )?)?,
        selected_sources: semantic_selected_sources(
            value.selected_sources,
            "graph.pending_payment.selected_sources.source",
        )?,
        selected_mana_rewards: decode_source_rewards(value.source_rewards)?,
        selected_special_sources: value
            .selected_special_sources
            .into_iter()
            .map(|handle| {
                Ok(SemanticEffectHandle(nonzero(
                    handle,
                    "graph.pending_payment.selected_special_sources",
                )?))
            })
            .collect::<Wired<_>>()?,
        selected_floating: value.selected_floating,
        offered_sources: semantic_selected_sources(
            value.offered_sources,
            "graph.pending_payment.offered_sources.source",
        )?,
        offered_special_sources: value
            .offered_special_sources
            .into_iter()
            .map(|offer| {
                Ok(SemanticEffectManaOffer {
                    effect: SemanticEffectHandle(nonzero(
                        offer.effect,
                        "graph.pending_payment.offered_special_sources.effect",
                    )?),
                    mana_kind: decode_mana_kind(offer.mana_kind)?,
                })
            })
            .collect::<Wired<_>>()?,
        offered_sacrifices: value
            .offered_sacrifices
            .into_iter()
            .map(|handle| {
                nonzero(handle, "graph.pending_payment.offered_sacrifices").map(AnalysisHandle)
            })
            .collect::<Wired<_>>()?,
        offered_counters: value
            .offered_counters
            .into_iter()
            .map(|offer| {
                Ok(SemanticCounterOffer {
                    object: AnalysisHandle(nonzero(
                        offer.object,
                        "graph.pending_payment.offered_counters",
                    )?),
                    kind: vizier_magic::state::CounterKindId(
                        offer
                            .kind
                            .ok_or_else(|| {
                                WireError::new(
                                    WireErrorKind::OutOfRange,
                                    "graph.pending_payment.offered_counters",
                                )
                            })?
                            .value,
                    ),
                })
            })
            .collect::<Wired<_>>()?,
        choosable_floating: value.choosable_floating,
        cancelable: value.cancelable,
        remaining: value
            .remaining
            .into_iter()
            .map(|requirement| {
                if requirement.amount < 0 {
                    return Err(WireError::new(
                        WireErrorKind::InvalidDomain,
                        "graph.pending_payment.remaining",
                    ));
                }
                decode_requirement(requirement)
            })
            .collect::<Wired<_>>()?,
        mana_ability: value
            .mana_ability
            .map(semantic_suspended_mana_ability)
            .transpose()?,
        drawn_card_life_queue: queue,
        instruction_payment: value.instruction_payment,
        mode_position: value.mode_position,
    })
}
