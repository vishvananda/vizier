//! Typed announcement and reference codec, including optional costs.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    LockedCost, PaymentRecord, PlayerId, SemanticActivatedAnnouncement, SemanticObjectReferences,
    SemanticPaidCost, SemanticTriggerCapture, SemanticTriggeredAnnouncement, WireError, Wired,
    decode_cost, decode_payment, decode_reference, decode_semantic_target, encode_cost,
    encode_payment, encode_reference, encode_semantic_target, hash, ids, invalid, mtg, proto,
    required,
};

#[path = "recipient_graph_choices.rs"]
mod choices;
#[path = "recipient_graph_color_words.rs"]
mod color_words;
#[cfg(test)]
#[path = "offspring_announcement_tests.rs"]
pub(super) mod offspring_tests;
#[cfg(test)]
#[path = "web_slinging_tests.rs"]
pub(in crate::wire) mod web_slinging_tests;

pub(super) fn references(value: &SemanticObjectReferences) -> Wired<proto::References> {
    if !value.valid_inherent_shape() {
        return Err(invalid("graph.inherent.shape"));
    }
    if !value.valid_spell_copy_shape() {
        return Err(invalid("graph.spell_copy.shape"));
    }
    if !value.valid_source_control_shape() {
        return Err(invalid("graph.source_control.shape"));
    }
    Ok(proto::References {
        spell_is_copy: value.spell_is_copy,
        source_control_epoch: value.source_control_epoch.map(|epoch| epoch.0),
        inherent: value.inherent.as_ref().map(encode_inherent).transpose()?,
        sneak_defender: value
            .sneak_defender
            .as_ref()
            .map(|(defender, player)| {
                Ok::<_, WireError>(proto::NinjutsuDefender {
                    defender: Some(encode_semantic_target(defender)?),
                    defending_player: player.0,
                })
            })
            .transpose()?,
        source: value
            .source
            .as_ref()
            .map(|source| ids::reference(source).map(|source| encode_reference(&source)))
            .transpose()?,
        choices: value.choices.as_ref().map(choices::encode).transpose()?,

        paid_cost: value
            .paid_cost
            .as_ref()
            .map(|paid| {
                Ok::<_, WireError>(proto::PaidCost {
                    locked: paid
                        .locked
                        .as_ref()
                        .map(|cost| {
                            cost.try_map_sources(ids::source)
                                .map(|cost| encode_cost(&cost))
                        })
                        .transpose()?,
                    payment: Some(encode_payment(
                        &paid
                            .payment
                            .try_map_references(ids::source, |event| Ok(ids::event(*event)))?,
                    )),
                })
            })
            .transpose()?,
        activated: value
            .activated
            .as_ref()
            .map(|activated| {
                let (color_word, color_words) = color_words::encode(&activated.color_words)?;
                Ok::<_, WireError>(proto::Activated {
                    is_copy: activated.is_copy,
                    cardpack_hash: activated.cardpack_hash.0.to_vec(),
                    definition: activated.definition.index(),
                    owner: activated.owner.0,
                    controller: activated.controller.0,
                    color_word,
                    color_words,
                    source_tap_epoch: activated.source_tap_epoch.map(|epoch| epoch.0),
                    link_origin: activated
                        .link_origin
                        .as_ref()
                        .map(|origin| {
                            ids::reference(origin).map(|origin| encode_reference(&origin))
                        })
                        .transpose()?,
                    ninjutsu: activated
                        .ninjutsu
                        .as_ref()
                        .map(|(defender, player)| {
                            Ok::<_, WireError>(proto::NinjutsuDefender {
                                defender: Some(encode_semantic_target(defender)?),
                                defending_player: player.0,
                            })
                        })
                        .transpose()?,
                })
            })
            .transpose()?,
        triggered: value
            .triggered
            .as_ref()
            .map(|triggered| {
                Ok::<_, WireError>(proto::Triggered {
                    is_copy: triggered.is_copy,
                    cardpack_hash: triggered.cardpack_hash.0.to_vec(),
                    definition: triggered.definition.index(),
                    owner: triggered.owner.0,
                    controller: triggered.controller.0,
                    captures: triggered
                        .captures
                        .iter()
                        .map(|capture| {
                            use proto::trigger_capture::Kind;
                            Ok(proto::TriggerCapture {
                                kind: Some(match capture {
                                    SemanticTriggerCapture::Object(reference) => {
                                        Kind::Object(encode_reference(&ids::reference(reference)?))
                                    }
                                    SemanticTriggerCapture::UnusedObject => {
                                        Kind::UnusedObject(proto::UnusedObjectCapture {})
                                    }
                                    SemanticTriggerCapture::Player(player) => {
                                        Kind::Player(player.0)
                                    }
                                    SemanticTriggerCapture::Integer(value) => {
                                        Kind::Integer(value.get())
                                    }
                                    SemanticTriggerCapture::Rule(rule) => Kind::Rule(rule.0),
                                    SemanticTriggerCapture::BasicLandType(value) => {
                                        Kind::BasicLandType(super::super::encode_basic_land_type(
                                            *value,
                                        ))
                                    }
                                }),
                            })
                        })
                        .collect::<Wired<_>>()?,
                    color_words: color_words::encode_list(&triggered.color_words)?,
                })
            })
            .transpose()?,
        target_groups: value
            .target_groups
            .iter()
            .map(|group| {
                Ok(proto::TargetGroup {
                    targets: group
                        .iter()
                        .map(encode_semantic_target)
                        .collect::<Wired<_>>()?,
                })
            })
            .collect::<Wired<_>>()?,
        ordered: value
            .ordered
            .iter()
            .map(encode_semantic_target)
            .collect::<Wired<_>>()?,
    })
}

fn encode_inherent(value: &vizier_magic::SemanticInherentAnnouncement) -> Wired<proto::Inherent> {
    Ok(proto::Inherent {
        controller: value.controller.0,
        kind: super::super::speed::encode_kind(value.kind),
        recipient: super::super::speed::encode_kind_player(value.kind).map(|p| p.value),
        subject: value
            .subject
            .as_ref()
            .map(|subject| ids::reference(subject).map(|subject| encode_reference(&subject)))
            .transpose()?,
    })
}

fn decode_inherent(value: proto::Inherent) -> Wired<vizier_magic::SemanticInherentAnnouncement> {
    if value.controller == 0 {
        return Err(invalid("graph.inherent.controller"));
    }
    let kind = super::super::speed::decode_kind_player(
        value.kind,
        value
            .recipient
            .map(|value| vizier_protocol::vizier::core::v1::PlayerId { value }),
    )?;
    let subject = value
        .subject
        .map(decode_reference)
        .transpose()?
        .as_ref()
        .map(ids::semantic_reference)
        .transpose()?;
    if kind.requires_subject() != subject.is_some() {
        return Err(invalid("graph.inherent.subject"));
    }
    Ok(vizier_magic::SemanticInherentAnnouncement {
        controller: PlayerId(value.controller),
        kind,
        subject,
    })
}

fn decode_gift(value: Option<proto::choices::Gift>) -> Wired<vizier_magic::state::GiftPromise> {
    use proto::choices::Gift;
    use vizier_magic::state::GiftPromise;
    match value {
        None => Ok(GiftPromise::Unannounced),
        Some(Gift::GiftDeclined(true)) => Ok(GiftPromise::Declined),
        Some(Gift::GiftRecipient(player)) if player != 0 => {
            Ok(GiftPromise::Promised(PlayerId(player)))
        }
        Some(Gift::GiftDeclined(false) | Gift::GiftRecipient(_)) => {
            Err(invalid("graph.choices.gift"))
        }
    }
}

pub(super) fn semantic_references(value: proto::References) -> Wired<SemanticObjectReferences> {
    let reference =
        |value: mtg::ObjectReference| ids::semantic_reference(&decode_reference(value)?);
    if value.inherent.is_some()
        && (value.source.is_some()
            || value.spell_is_copy
            || value.choices.is_some()
            || value.paid_cost.is_some()
            || value.activated.is_some()
            || value.triggered.is_some()
            || value.sneak_defender.is_some()
            || !value.target_groups.is_empty()
            || !value.ordered.is_empty())
    {
        return Err(invalid("graph.inherent.shape"));
    }
    if value.spell_is_copy
        && (value.source.is_some()
            || value.choices.is_none()
            || value.paid_cost.is_none()
            || value.activated.is_some()
            || value.triggered.is_some())
    {
        return Err(invalid("graph.spell_copy.shape"));
    }
    if value.source_control_epoch.is_some()
        && (value.source.is_none() || value.activated.is_some() == value.triggered.is_some())
    {
        return Err(invalid("graph.source_control.shape"));
    }
    Ok(SemanticObjectReferences {
        spell_is_copy: value.spell_is_copy,
        source_control_epoch: value
            .source_control_epoch
            .map(vizier_magic::SemanticTimestamp),
        inherent: value.inherent.map(decode_inherent).transpose()?,
        sneak_defender: value
            .sneak_defender
            .map(|value| {
                if value.defending_player == 0 {
                    return Err(invalid("graph.sneak.defending_player"));
                }
                let defender = decode_semantic_target(
                    required(value.defender, "graph.sneak.defender")?,
                    &reference,
                )?;
                match &defender {
                    vizier_magic::SemanticReferenceTarget::Player(player)
                        if player.0 == value.defending_player => {}
                    vizier_magic::SemanticReferenceTarget::Object(_) => {}
                    vizier_magic::SemanticReferenceTarget::Player(_)
                    | vizier_magic::SemanticReferenceTarget::Team(_)
                    | vizier_magic::SemanticReferenceTarget::DepartedAbility => {
                        return Err(invalid("graph.sneak.defender"));
                    }
                }
                Ok((defender, PlayerId(value.defending_player)))
            })
            .transpose()?,
        source: value.source.map(reference).transpose()?,
        choices: value
            .choices
            .map(|choices| choices::decode(choices, &reference))
            .transpose()?,
        paid_cost: value.paid_cost.map(semantic_paid_cost).transpose()?,
        activated: value
            .activated
            .map(|activated| {
                Ok::<_, WireError>(SemanticActivatedAnnouncement {
                    is_copy: activated.is_copy,
                    cardpack_hash: hash(activated.cardpack_hash, "graph.activated")?,
                    definition: vizier_content_magic::AbilityDefId::from_index(
                        activated.definition,
                    ),
                    owner: PlayerId(activated.owner),
                    controller: PlayerId(activated.controller),
                    color_words: color_words::decode(activated.color_word, &activated.color_words)?,
                    source_tap_epoch: activated
                        .source_tap_epoch
                        .map(vizier_magic::SemanticTimestamp),
                    link_origin: activated.link_origin.map(reference).transpose()?,
                    ninjutsu: activated
                        .ninjutsu
                        .map(|value| {
                            if value.defending_player == 0 {
                                return Err(invalid("graph.activated.defending_player"));
                            }
                            let defender = decode_semantic_target(
                                required(value.defender, "graph.activated.defender")?,
                                &reference,
                            )?;
                            match &defender {
                                vizier_magic::SemanticReferenceTarget::Player(player)
                                    if player.0 == value.defending_player => {}
                                vizier_magic::SemanticReferenceTarget::Object(_) => {}
                                vizier_magic::SemanticReferenceTarget::Player(_)
                                | vizier_magic::SemanticReferenceTarget::Team(_)
                                | vizier_magic::SemanticReferenceTarget::DepartedAbility => {
                                    return Err(invalid("graph.activated.defender"));
                                }
                            }
                            Ok((defender, PlayerId(value.defending_player)))
                        })
                        .transpose()?,
                })
            })
            .transpose()?,
        triggered: value
            .triggered
            .map(|triggered| {
                Ok::<_, WireError>(SemanticTriggeredAnnouncement {
                    is_copy: triggered.is_copy,
                    cardpack_hash: hash(triggered.cardpack_hash, "graph.triggered")?,
                    definition: vizier_content_magic::AbilityDefId::from_index(
                        triggered.definition,
                    ),
                    owner: PlayerId(triggered.owner),
                    controller: PlayerId(triggered.controller),
                    captures: triggered
                        .captures
                        .into_iter()
                        .map(|capture| {
                            use proto::trigger_capture::Kind;
                            Ok(match required(capture.kind, "graph.capture")? {
                                Kind::Object(value) => {
                                    SemanticTriggerCapture::Object(reference(value)?)
                                }
                                Kind::UnusedObject(_) => SemanticTriggerCapture::UnusedObject,
                                Kind::Player(player) => {
                                    SemanticTriggerCapture::Player(PlayerId(player))
                                }
                                Kind::Integer(value) => {
                                    SemanticTriggerCapture::Integer(value.into())
                                }
                                Kind::Rule(rule) => {
                                    SemanticTriggerCapture::Rule(vizier_magic::state::RuleTag(rule))
                                }
                                Kind::BasicLandType(value) => {
                                    SemanticTriggerCapture::BasicLandType(
                                        super::super::decode_basic_land_type(
                                            value,
                                            "graph.capture.basic_land_type",
                                        )?,
                                    )
                                }
                            })
                        })
                        .collect::<Wired<_>>()?,
                    color_words: color_words::decode_list(&triggered.color_words)?,
                })
            })
            .transpose()?,
        target_groups: value
            .target_groups
            .into_iter()
            .map(|group| {
                group
                    .targets
                    .into_iter()
                    .map(|target| decode_semantic_target(target, &reference))
                    .collect::<Wired<_>>()
            })
            .collect::<Wired<_>>()?,
        ordered: value
            .ordered
            .into_iter()
            .map(|target| decode_semantic_target(target, &reference))
            .collect::<Wired<_>>()?,
    })
}

fn semantic_paid_cost(paid: proto::PaidCost) -> Wired<SemanticPaidCost> {
    let locked: Option<LockedCost> = paid.locked.map(decode_cost).transpose()?;
    let payment: PaymentRecord =
        decode_payment(required(paid.payment, "graph.paid_cost.payment")?)?;
    Ok(SemanticPaidCost {
        locked: locked
            .map(|cost| cost.try_map_sources(ids::semantic_source))
            .transpose()?,
        payment: payment.try_map_references(ids::semantic_source, |event| {
            Ok(ids::semantic_event(*event))
        })?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_magic::SemanticAnnouncementChoices;

    fn linked_exiler_origin_round_trips() {
        use vizier_magic::state::Color;
        use vizier_magic::{AnalysisHandle, SemanticObjectReference};
        let origin = SemanticObjectReference::Present(AnalysisHandle(7));
        let value = SemanticObjectReferences {
            source_control_epoch: None,
            spell_is_copy: false,
            sneak_defender: None,
            source: Some(SemanticObjectReference::Present(AnalysisHandle(8))),
            choices: None,
            paid_cost: None,
            triggered: None,
            inherent: None,
            target_groups: Vec::new(),
            ordered: Vec::new(),
            activated: Some(SemanticActivatedAnnouncement {
                is_copy: false,
                color_words: Vec::new(),
                source_tap_epoch: None,
                cardpack_hash: vizier_core::Hash256([37; 32]),
                definition: vizier_content_magic::AbilityDefId::from_index(1),
                owner: PlayerId(1),
                controller: PlayerId(1),
                ninjutsu: None,
                link_origin: Some(origin),
            }),
        };
        let mut colored = value.clone();
        colored.activated.as_mut().unwrap().color_words = vec![Color::Blue];
        let mut wire = references(&colored).unwrap();
        assert_eq!(wire.activated.as_ref().unwrap().color_word, Some(2));
        assert!(wire.activated.as_ref().unwrap().color_words.is_empty());
        assert_eq!(semantic_references(wire.clone()).unwrap(), colored);
        for bad in [0, 999] {
            wire.activated.as_mut().unwrap().color_word = Some(bad);
            assert!(semantic_references(wire.clone()).is_err());
        }
        colored.activated.as_mut().unwrap().color_words = vec![Color::Blue, Color::Green];
        let wire = references(&colored).unwrap();
        assert_eq!(wire.activated.as_ref().unwrap().color_word, None);
        assert_eq!(wire.activated.as_ref().unwrap().color_words, vec![2, 5]);
        assert_eq!(semantic_references(wire.clone()).unwrap(), colored);
        // Unknown numbers, repeats, a wrong order, a single word in the list,
        // all five words and both fields at once are refused.
        for (word, words) in [
            (None, vec![2, 999]),
            (None, vec![0, 2]),
            (None, vec![2, 2]),
            (None, vec![5, 2]),
            (None, vec![2]),
            (None, vec![1, 2, 3, 4, 5]),
            (Some(2), vec![2, 5]),
        ] {
            let mut wrong = wire.clone();
            let activated = wrong.activated.as_mut().unwrap();
            activated.color_word = word;
            activated.color_words = words;
            assert!(semantic_references(wrong).is_err());
        }
        for words in [
            vec![Color::Green, Color::Blue],
            vec![Color::Blue, Color::Blue],
            Color::ALL.to_vec(),
        ] {
            colored.activated.as_mut().unwrap().color_words = words;
            assert!(references(&colored).is_err());
        }
        let encoded = references(&value).unwrap();
        assert!(encoded.activated.as_ref().unwrap().link_origin.is_some());
        assert_eq!(semantic_references(encoded).unwrap(), value);
    }

    #[test]
    fn unused_trigger_object_slot_round_trips_without_identity() {
        crate::wire::cast_timing::tests::casting_timing_roundtrips_and_refuses_unknown_tags();
        super::choices::flash_cleanup_tests::cleanup_casting_fact_roundtrips_and_refuses_unknown_tags();
        super::choices::addendum_tests::cast_timing_survives_authoritative_and_recipient_choice_codecs();
        super::bargain_tests::bargain_graph_refuses_unknown_payment_tags();
        let value = SemanticObjectReferences {
            source_control_epoch: None,
            spell_is_copy: false,
            sneak_defender: None,
            source: None,
            choices: None,
            paid_cost: None,
            activated: None,
            triggered: Some(SemanticTriggeredAnnouncement {
                is_copy: false,
                cardpack_hash: vizier_core::Hash256([35; 32]),
                definition: vizier_content_magic::AbilityDefId::from_index(1),
                owner: PlayerId(1),
                controller: PlayerId(1),
                color_words: Vec::new(),
                captures: vec![SemanticTriggerCapture::UnusedObject],
            }),
            inherent: None,
            target_groups: Vec::new(),
            ordered: Vec::new(),
        };
        let mut encoded = references(&value).unwrap();
        assert!(matches!(
            encoded.triggered.as_ref().unwrap().captures[0].kind,
            Some(proto::trigger_capture::Kind::UnusedObject(_))
        ));
        assert_eq!(semantic_references(encoded.clone()).unwrap(), value);
        encoded.triggered.as_mut().unwrap().captures[0].kind = None;
        assert!(semantic_references(encoded).is_err());
    }

    #[test]
    fn public_trigger_rule_capture_round_trips_without_integer_aliasing() {
        let value = SemanticObjectReferences {
            source_control_epoch: None,
            spell_is_copy: false,
            sneak_defender: None,
            source: None,
            choices: None,
            paid_cost: None,
            activated: None,
            triggered: Some(SemanticTriggeredAnnouncement {
                is_copy: false,
                cardpack_hash: vizier_core::Hash256([34; 32]),
                definition: vizier_content_magic::AbilityDefId::from_index(1),
                owner: PlayerId(1),
                controller: PlayerId(1),
                color_words: Vec::new(),
                captures: vec![SemanticTriggerCapture::Rule(vizier_magic::state::RuleTag(
                    70_263,
                ))],
            }),
            inherent: None,
            target_groups: Vec::new(),
            ordered: Vec::new(),
        };
        let encoded = references(&value).unwrap();
        assert!(matches!(
            encoded.triggered.as_ref().unwrap().captures[0].kind,
            Some(proto::trigger_capture::Kind::Rule(70_263))
        ));
        assert_eq!(semantic_references(encoded.clone()).unwrap(), value);
        let mut unknown = encoded;
        unknown.triggered.as_mut().unwrap().captures[0].kind = None;
        assert!(semantic_references(unknown).is_err());
    }
    #[test]
    fn source_less_inherent_payload_round_trips_and_rejects_card_fields() {
        let value = SemanticObjectReferences {
            source_control_epoch: None,
            spell_is_copy: false,
            sneak_defender: None,
            source: None,
            choices: None,
            paid_cost: None,
            activated: None,
            triggered: None,
            inherent: Some(vizier_magic::SemanticInherentAnnouncement {
                controller: PlayerId(1),
                kind: vizier_magic::state::InherentAbilityKind::IncreaseSpeed,
                subject: None,
            }),
            target_groups: Vec::new(),
            ordered: Vec::new(),
        };
        let encoded = references(&value).unwrap();
        assert_eq!(semantic_references(encoded.clone()).unwrap(), value);
        let mut invalid_kind = encoded.clone();
        invalid_kind.inherent.as_mut().unwrap().kind = 99;
        assert!(semantic_references(invalid_kind).is_err());
        let mut invalid_player = encoded.clone();
        invalid_player.inherent.as_mut().unwrap().controller = 0;
        assert!(semantic_references(invalid_player).is_err());
        let mut with_sneak = encoded.clone();
        with_sneak.sneak_defender = Some(proto::NinjutsuDefender {
            defender: Some(
                encode_semantic_target(&vizier_magic::SemanticReferenceTarget::Player(PlayerId(2)))
                    .unwrap(),
            ),
            defending_player: 2,
        });
        assert!(semantic_references(with_sneak).is_err());
        let mut mixed_sneak = value.clone();
        mixed_sneak.sneak_defender = Some((
            vizier_magic::SemanticReferenceTarget::Player(PlayerId(2)),
            PlayerId(2),
        ));
        assert!(references(&mixed_sneak).is_err());
        let mut with_cost = encoded;
        with_cost.choices = Some(proto::Choices::default());
        assert!(semantic_references(with_cost).is_err());
        let mut mixed = value;
        mixed.choices = Some(SemanticAnnouncementChoices {
            collect_evidence: None,
            splices: Vec::new(),
            sneak: None,
            gift: vizier_magic::state::GiftPromise::Unannounced,
            mode_chooser: None,
            target_chooser: None,
            cost_recipient: None,
            main_phase_caster: None,
            held_as_cast: false,
            cast_outside_sorcery_timing: vizier_magic::state::CastTiming::Sorcery,
            times_kicked: 0,
            second_kicker: vizier_magic::state::SecondKickerPayment::Unpaid,
            replicate_payments: std::collections::BTreeMap::new(),
            bargained: false.into(),
            teamwork_paid: false.into(),
            casualty_paid: false.into(),
            waiver_declined: false,
            buyback_paid: false,
            offspring: vizier_magic::state::OffspringCost::Unpaid,
            evoked: false,
            web_slinging: false,
            surged: false.into(),
            offered: None,
            emerged: false.into(),
            warped: vizier_magic::state::WarpCost::Unpaid,
            blitzed: vizier_magic::state::BlitzCost::Unpaid,
            dashed: vizier_magic::state::DashCost::Unpaid,
            freerunning: vizier_magic::state::FreerunningCost::Unpaid,
            prowl: vizier_magic::state::ProwlCost::Unpaid,
            spectacle: vizier_magic::state::SpectacleCost::Unpaid,
            modes: Vec::new(),
            empty_modes_selected: false,
            variables: Vec::new(),
            restrictions: Vec::new(),
            divisions: Vec::new(),
        });
        assert!(references(&mixed).is_err());
    }

    #[test]
    fn ninjutsu_defender_round_trips_and_rejects_invalid_shapes() {
        linked_exiler_origin_round_trips();
        let value = SemanticObjectReferences {
            source_control_epoch: None,
            spell_is_copy: false,
            sneak_defender: None,
            source: None,
            choices: None,
            paid_cost: None,
            triggered: None,
            inherent: None,
            target_groups: Vec::new(),
            ordered: Vec::new(),
            activated: Some(SemanticActivatedAnnouncement {
                is_copy: false,
                color_words: Vec::new(),
                source_tap_epoch: None,
                cardpack_hash: vizier_core::Hash256([36; 32]),
                definition: vizier_content_magic::AbilityDefId::from_index(1),
                owner: PlayerId(1),
                controller: PlayerId(1),
                link_origin: None,
                ninjutsu: Some((
                    vizier_magic::SemanticReferenceTarget::Player(PlayerId(2)),
                    PlayerId(2),
                )),
            }),
        };
        let encoded = references(&value).unwrap();
        assert_eq!(semantic_references(encoded.clone()).unwrap(), value);
        let mut missing = encoded.clone();
        missing
            .activated
            .as_mut()
            .unwrap()
            .ninjutsu
            .as_mut()
            .unwrap()
            .defender = None;
        assert!(semantic_references(missing).is_err());
        let mut zero = encoded.clone();
        zero.activated
            .as_mut()
            .unwrap()
            .ninjutsu
            .as_mut()
            .unwrap()
            .defending_player = 0;
        assert!(semantic_references(zero).is_err());
        let mut wrong_player = encoded;
        wrong_player
            .activated
            .as_mut()
            .unwrap()
            .ninjutsu
            .as_mut()
            .unwrap()
            .defending_player = 1;
        assert!(semantic_references(wrong_player).is_err());
        let mut team = value;
        team.activated.as_mut().unwrap().ninjutsu = Some((
            vizier_magic::SemanticReferenceTarget::Team(vizier_magic::state::TeamId(1)),
            PlayerId(2),
        ));
        assert!(semantic_references(references(&team).unwrap()).is_err());
    }
}

#[cfg(test)]
#[path = "recipient_graph_bargain_tests.rs"]
mod bargain_tests;

fn encode_evidence(
    value: Option<&(u16, Vec<vizier_magic::SemanticObjectReference>)>,
) -> Wired<Option<proto::EvidenceSelection>> {
    value
        .map(|(minimum, selected)| {
            Ok(proto::EvidenceSelection {
                minimum: u32::from(*minimum),
                selected: selected
                    .iter()
                    .map(|value| ids::reference(value).map(|value| encode_reference(&value)))
                    .collect::<Wired<_>>()?,
            })
        })
        .transpose()
}

#[cfg(test)]
#[path = "recipient_graph_blitz_choices_tests.rs"]
pub(crate) mod blitz_choices_tests;
#[cfg(test)]
#[path = "recipient_graph_dash_choices_tests.rs"]
mod dash_choices_tests;
#[cfg(test)]
#[path = "surge_choices_tests.rs"]
pub(in crate::wire) mod surge_choices_tests;
