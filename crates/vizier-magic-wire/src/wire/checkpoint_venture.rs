//! Exhaustive typed venture checkpoint boundary; numeric identities are bounded.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    DecisionId, MagicCommand, StateRevision, WireError, core, decode_player, encode_player,
    private, required,
};
use crate::{PendingVentureDecision, VentureOption};
use vizier_content_magic::dungeon::DungeonRoomId;

pub(super) fn encode_option(value: VentureOption) -> private::VentureOption {
    private::VentureOption {
        kind: Some(match value {
            VentureOption::Dungeon(card) => {
                private::venture_option::Kind::Dungeon(super::super::encode_card_id(card))
            }
            VentureOption::Room(room) => private::venture_option::Kind::Room(u32::from(room.0)),
        }),
    }
}
fn decode_option(value: private::VentureOption) -> Result<VentureOption, WireError> {
    Ok(match required(value.kind, "venture.option")? {
        private::venture_option::Kind::Dungeon(card) => {
            VentureOption::Dungeon(super::super::decode_card_id(Some(card), "venture.dungeon")?)
        }
        private::venture_option::Kind::Room(room) => {
            VentureOption::Room(DungeonRoomId(u16::try_from(room).map_err(|_| {
                super::super::WireError::new(
                    super::super::WireErrorKind::InvalidDomain,
                    "venture.room",
                )
            })?))
        }
    })
}
pub(super) fn decode_options(
    values: Vec<private::VentureOption>,
) -> Result<Vec<VentureOption>, WireError> {
    super::super::bounded(values.len(), "venture.options")?;
    let options = values
        .into_iter()
        .map(decode_option)
        .collect::<Result<Vec<_>, _>>()?;
    if options.is_empty()
        || options
            .iter()
            .enumerate()
            .any(|(i, v)| options[..i].contains(v))
    {
        return Err(super::super::WireError::new(
            super::super::WireErrorKind::InvalidDomain,
            "venture.options",
        ));
    }
    Ok(options)
}
pub(super) fn encode_pending(value: &PendingVentureDecision) -> private::PendingVentureDecision {
    private::PendingVentureDecision {
        decision: Some(core::DecisionId { value: value.id.0 }),
        player: Some(encode_player(value.player)),
        authority: Some(encode_player(value.authority)),
        expected_revision: Some(core::StateRevision {
            value: value.expected_revision.0,
        }),
        options: value.options.iter().copied().map(encode_option).collect(),
    }
}
pub(super) fn decode_pending(
    value: private::PendingVentureDecision,
) -> Result<PendingVentureDecision, WireError> {
    Ok(PendingVentureDecision {
        id: DecisionId(required(value.decision, "venture.decision")?.value),
        player: decode_player(required(value.player, "venture.player")?),
        authority: decode_player(required(value.authority, "venture.authority")?),
        expected_revision: StateRevision(
            required(value.expected_revision, "venture.revision")?.value,
        ),
        options: decode_options(value.options)?,
    })
}
pub(super) fn encode_command(value: &MagicCommand) -> Option<private::StoredVentureDecision> {
    let MagicCommand::ChooseVenture {
        decision_id,
        decision_revision,
        option,
    } = value
    else {
        return None;
    };
    Some(private::StoredVentureDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: Some(core::StateRevision {
            value: decision_revision.0,
        }),
        option: Some(encode_option(*option)),
    })
}
pub(super) fn decode_command(
    value: private::StoredVentureDecision,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ChooseVenture {
        decision_id: DecisionId(required(value.decision, "venture.decision")?.value),
        decision_revision: StateRevision(
            required(value.decision_revision, "venture.revision")?.value,
        ),
        option: decode_option(required(value.option, "venture.option")?)?,
    })
}

pub(in crate::wire::checkpoint) mod extended_commands {
    #![forbid(clippy::wildcard_enum_match_arm)]
    #[allow(
        clippy::wildcard_imports,
        reason = "private checkpoint shard shares its parent boundary imports"
    )]
    use crate::wire::checkpoint::*;
    pub(in crate::wire::checkpoint) fn encode_extended_stored_command(
        value: &MagicCommand,
    ) -> Option<private::stored_magic_command::Kind> {
        use private::stored_magic_command::Kind;
        match value {
            MagicCommand::ChooseVenture { .. } => {
                venture::encode_command(value).map(Kind::ChooseVenture)
            }
            MagicCommand::ChooseProliferate { .. } => {
                proliferate::encode_command(value).map(Kind::ChooseProliferate)
            }
            MagicCommand::ChooseTriggerOrder {
                decision_id,
                decision_revision,
                order,
            } => Some(Kind::ChooseTriggerOrder(
                private::StoredTriggerOrderDecision {
                    decision: Some(core::DecisionId {
                        value: decision_id.0,
                    }),
                    decision_revision: Some(core::StateRevision {
                        value: decision_revision.0,
                    }),
                    order: order.clone(),
                },
            )),
            MagicCommand::ChooseDamageInterception {
                decision_id,
                decision_revision,
                option,
            } => Some(Kind::ChooseDamageInterception(
                encode_damage_interception_selection(*decision_id, *decision_revision, *option),
            )),
            MagicCommand::ChooseReplacement {
                decision_id,
                decision_revision,
                option,
            } => Some(Kind::ChooseReplacement(
                private::StoredReplacementSelectionDecision {
                    decision: Some(core::DecisionId {
                        value: decision_id.0,
                    }),
                    decision_revision: Some(core::StateRevision {
                        value: decision_revision.0,
                    }),
                    option_id: *option,
                },
            )),
            MagicCommand::ChooseObjectGroup {
                decision_id,
                decision_revision,
                objects,
            } => Some(Kind::ChooseObjectGroup(
                private::StoredObjectGroupSelectionDecision {
                    decision: Some(core::DecisionId {
                        value: decision_id.0,
                    }),
                    decision_revision: Some(core::StateRevision {
                        value: decision_revision.0,
                    }),
                    objects: objects.iter().copied().map(encode_object_id).collect(),
                },
            )),
            MagicCommand::ChooseComponent {
                decision_id,
                decision_revision,
                component,
            } => Some(Kind::ChooseComponent(encode_component_selection(
                *decision_id,
                *decision_revision,
                *component,
            ))),
            MagicCommand::ChooseDiscardPlacement {
                decision_id,
                decision_revision,
                library_top,
            } => Some(Kind::ChooseDiscardPlacement(
                private::StoredDiscardPlacementSelectionDecision {
                    decision: Some(core::DecisionId {
                        value: decision_id.0,
                    }),
                    decision_revision: Some(core::StateRevision {
                        value: decision_revision.0,
                    }),
                    library_top: library_top.iter().copied().map(encode_object_id).collect(),
                },
            )),
            MagicCommand::ChooseTextWordSubstitution {
                decision_id,
                decision_revision,
                substitution,
            } => Some(Kind::ChooseTextWordSubstitution(
                text_word::encode_selection(*decision_id, *decision_revision, *substitution),
            )),
            MagicCommand::ChooseValue { .. }
            | MagicCommand::ChooseStartingPlayer { .. }
            | MagicCommand::KeepOpeningHand
            | MagicCommand::Mulligan
            | MagicCommand::Concede
            | MagicCommand::PlayLand { .. }
            | MagicCommand::PlayBackFace { .. }
            | MagicCommand::ActivateManaAbility { .. }
            | MagicCommand::ActivateManaAbilityWithTriggeredMana { .. }
            | MagicCommand::ActivateAbility { .. }
            | MagicCommand::TakeSpecialAction { .. }
            | MagicCommand::CastSpell { .. }
            | MagicCommand::ChooseModes { .. }
            | MagicCommand::ChooseVariables { .. }
            | MagicCommand::ChooseTargets { .. }
            | MagicCommand::ChooseObject { .. }
            | MagicCommand::ChooseTappedState { .. }
            | MagicCommand::ChooseBasicLandType { .. }
            | MagicCommand::ChooseManaAbility { .. }
            | MagicCommand::DecisionCancellation { .. }
            | MagicCommand::ChoosePayment { .. }
            | MagicCommand::DeclareAttackers { .. }
            | MagicCommand::DeclareBlockers { .. }
            | MagicCommand::AssignCombatDamage { .. }
            | MagicCommand::PassPriority => None,
        }
    }
}

pub(in crate::wire) mod dungeon {
    //! Typed dungeon snapshot and replay boundary; no effect or identity dispatch.
    #![forbid(clippy::wildcard_enum_match_arm)]
    use crate::wire::{WireError, WireErrorKind, required};
    use std::collections::BTreeMap;
    use vizier_content_magic::dungeon::DungeonRoomId;
    use vizier_core::PlayerId;
    use vizier_magic::state::dungeon::DungeonVisit;
    use vizier_magic::state::{DungeonProgress, GameInstanceId, MagicEventKind};
    use vizier_protocol::vizier::mtg::v2 as wire;

    pub(in crate::wire) fn encode(value: &DungeonProgress) -> wire::DungeonProgress {
        wire::DungeonProgress {
            visit: value.visit.map(|visit| wire::DungeonVisitState {
                source: Some(crate::wire::encode_object_id(visit.source())),
                definition: Some(crate::wire::encode_card_id(visit.definition())),
                owner: Some(crate::wire::encode_player(visit.owner())),
                room: u32::from(visit.room().0),
            }),
            completed: value
                .completed
                .iter()
                .copied()
                .map(crate::wire::encode_card_id)
                .collect(),
        }
    }

    pub(in crate::wire) fn decode(
        value: wire::DungeonProgress,
    ) -> Result<DungeonProgress, WireError> {
        crate::wire::bounded(value.completed.len(), "dungeon.completed")?;
        Ok(DungeonProgress {
            visit: value
                .visit
                .map(|visit| {
                    let room = u16::try_from(visit.room).map_err(|_| {
                        WireError::new(WireErrorKind::InvalidDomain, "dungeon.room")
                    })?;
                    Ok(DungeonVisit::from_record(
                        crate::wire::decode_object_id(required(visit.source, "dungeon.source")?)?,
                        crate::wire::decode_card_id(visit.definition, "dungeon.definition")?,
                        crate::wire::decode_player(required(visit.owner, "dungeon.owner")?),
                        DungeonRoomId(room),
                    ))
                })
                .transpose()?,
            completed: value
                .completed
                .into_iter()
                .map(|id| crate::wire::decode_card_id(Some(id), "dungeon.completed.definition"))
                .collect::<Result<_, _>>()?,
        })
    }

    pub(in crate::wire) fn encode_entries(
        values: &BTreeMap<PlayerId, DungeonProgress>,
    ) -> Vec<wire::DungeonProgressEntry> {
        values
            .iter()
            .map(|(player, progress)| wire::DungeonProgressEntry {
                player: Some(crate::wire::encode_player(*player)),
                progress: Some(encode(progress)),
            })
            .collect()
    }

    pub(in crate::wire) fn decode_entries(
        values: Vec<wire::DungeonProgressEntry>,
    ) -> Result<BTreeMap<PlayerId, DungeonProgress>, WireError> {
        crate::wire::bounded(values.len(), "dungeons")?;
        let mut entries = BTreeMap::new();
        for value in values {
            let player = crate::wire::decode_player(required(value.player, "dungeon.player")?);
            let progress = decode(required(value.progress, "dungeon.progress")?)?;
            if progress.visit.is_some_and(|visit| visit.owner() != player)
                || progress == DungeonProgress::default()
            {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "dungeon.owner",
                ));
            }
            if entries.insert(player, progress).is_some() {
                return Err(WireError::new(WireErrorKind::DuplicateKey, "dungeons"));
            }
        }
        Ok(entries)
    }

    pub(in crate::wire) fn encode_event(
        game: GameInstanceId,
        player: PlayerId,
        before: &DungeonProgress,
        after: &DungeonProgress,
    ) -> wire::DungeonProgressChanged {
        wire::DungeonProgressChanged {
            game: Some(crate::wire::encode_game_id(game)),
            player: Some(crate::wire::encode_player(player)),
            before: Some(encode(before)),
            after: Some(encode(after)),
        }
    }

    pub(in crate::wire) fn decode_event(
        value: wire::DungeonProgressChanged,
    ) -> Result<MagicEventKind, WireError> {
        Ok(MagicEventKind::DungeonProgressChanged {
            game: crate::wire::decode_game_id(value.game, "dungeon.game")?,
            player: crate::wire::decode_player(required(value.player, "dungeon.player")?),
            before: decode(required(value.before, "dungeon.before")?)?,
            after: decode(required(value.after, "dungeon.after")?)?,
        })
    }

    #[cfg(test)]
    pub(crate) mod tests {
        use super::*;
        use vizier_content_magic::CardDefId;
        use vizier_core::{DeterministicRng, MatchId, ObjectId};
        use vizier_magic::state::MagicState;

        pub(crate) fn assert_roundtrip() {
            let player = PlayerId(1);
            let visit = DungeonVisit::from_record(
                ObjectId::from_parts(7, 2),
                CardDefId::from_index(3),
                player,
                DungeonRoomId(65535),
            );
            let progress = DungeonProgress {
                visit: Some(visit),
                completed: vec![CardDefId::from_index(3), CardDefId::from_index(8)],
            };
            assert_eq!(decode(encode(&progress)).unwrap(), progress);
            let mut invalid = encode(&progress);
            invalid.visit.as_mut().unwrap().room = 65536;
            assert!(decode(invalid).is_err());
            let values = BTreeMap::from([(player, progress.clone())]);
            assert_eq!(decode_entries(encode_entries(&values)).unwrap(), values);
            let mut repeated = encode_entries(&values);
            repeated.push(repeated[0].clone());
            assert!(decode_entries(repeated).is_err());
            let mut wrong_owner = encode_entries(&values);
            wrong_owner[0]
                .progress
                .as_mut()
                .unwrap()
                .visit
                .as_mut()
                .unwrap()
                .owner = Some(crate::wire::encode_player(PlayerId(2)));
            assert!(decode_entries(wrong_owner).is_err());
            let match_id = MatchId([51; 16]);
            let state = MagicState::new_two_player(
                match_id,
                [player, PlayerId(2)],
                DeterministicRng::new(match_id, [2; 32], 0).snapshot(),
            )
            .unwrap();
            let mut record = state.serialization_record();
            record.instances.get_mut(record.root_game).unwrap().dungeons = values.into();
            let state = MagicState::from_serialization_record(record);
            // Unchecked decoding tests the codec alone. Public admission independently
            // requires a real command-zone source and a matching pinned diagram.
            let bytes = crate::wire::encode_snapshot_bytes(&state);
            assert!(
                crate::wire::state::decode_snapshot_bytes_unchecked(&bytes).is_err(),
                "snapshot admission refuses a missing dungeon source"
            );
            let mut record = state.serialization_record();
            record
                .instances
                .get_mut(record.root_game)
                .unwrap()
                .dungeons
                .get_mut(&player)
                .unwrap()
                .visit = None;
            let state = MagicState::from_serialization_record(record);
            let bytes = crate::wire::encode_snapshot_bytes(&state);
            let restored = crate::wire::state::decode_snapshot_bytes_unchecked(&bytes).unwrap();
            assert_eq!(
                restored.serialization_record(),
                state.serialization_record()
            );
            assert_eq!(restored.canonical_hash(), state.canonical_hash());
            let event = MagicEventKind::DungeonProgressChanged {
                game: state.active_game_id(),
                player,
                before: DungeonProgress::default(),
                after: progress,
            };
            let wire = crate::wire::event::encode_event_kind(&event);
            assert_eq!(
                crate::wire::event::decode_event_kind(wire, match_id).unwrap(),
                event
            );
        }
    }
}

pub(in crate::wire) mod client {
    //! Typed public diagram options, with no private object or room dispatch.
    #![forbid(clippy::wildcard_enum_match_arm)]
    use crate::wire::{
        WireError, WireErrorKind, decode_card_id, decode_player, encode_card_id, encode_player,
        required,
    };
    use crate::{
        VentureOption, VisibleDungeonProgress, VisibleDungeonVisit, VisibleVentureDecision,
    };
    use vizier_content_magic::dungeon::DungeonRoomId;
    use vizier_core::{DecisionId, StateRevision};
    use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};
    pub(in crate::wire) fn encode_option(option: VentureOption) -> wire::VentureOption {
        wire::VentureOption {
            kind: Some(match option {
                VentureOption::Dungeon(card) => {
                    wire::venture_option::Kind::Dungeon(encode_card_id(card))
                }
                VentureOption::Room(room) => wire::venture_option::Kind::Room(u32::from(room.0)),
            }),
        }
    }
    pub(in crate::wire) fn decode_option(
        option: wire::VentureOption,
    ) -> Result<VentureOption, WireError> {
        Ok(match required(option.kind, "venture.option")? {
            wire::venture_option::Kind::Dungeon(card) => {
                VentureOption::Dungeon(decode_card_id(Some(card), "venture.dungeon")?)
            }
            wire::venture_option::Kind::Room(room) => VentureOption::Room(decode_room(room)?),
        })
    }
    pub(in crate::wire) fn decode_room(room: u32) -> Result<DungeonRoomId, WireError> {
        u16::try_from(room)
            .map(DungeonRoomId)
            .map_err(|_| WireError::new(WireErrorKind::InvalidDomain, "venture.room"))
    }
    pub(in crate::wire) fn decode_options(
        options: Vec<wire::VentureOption>,
    ) -> Result<Vec<VentureOption>, WireError> {
        crate::wire::bounded(options.len(), "venture.options")?;
        let values = options
            .into_iter()
            .map(decode_option)
            .collect::<Result<Vec<_>, _>>()?;
        if values.is_empty()
            || values
                .iter()
                .enumerate()
                .any(|(i, v)| values[..i].contains(v))
        {
            return Err(WireError::new(
                WireErrorKind::InvalidDomain,
                "venture.options",
            ));
        }
        Ok(values)
    }
    pub(in crate::wire) fn encode(value: &VisibleVentureDecision) -> wire::TypedDecision {
        wire::TypedDecision {
            decision_revision: value.revision.0,
            subject: Some(encode_player(value.subject)),
            authority: Some(encode_player(value.authority)),
            cancelable: false,
            prompt: "Choose a dungeon or the next room".into(),
            decision: Some(core::DecisionId { value: value.id.0 }),
            request: Some(wire::typed_decision::Request::Venture(
                wire::VentureSelectionRequest {
                    options: value.options.iter().copied().map(encode_option).collect(),
                },
            )),
        }
    }
    pub(in crate::wire) fn decode(
        mut value: wire::TypedDecision,
    ) -> Result<VisibleVentureDecision, WireError> {
        let wire::typed_decision::Request::Venture(request) =
            required(value.request.take(), "venture.request")?
        else {
            return Err(WireError::new(
                WireErrorKind::UnsupportedDecision,
                "venture.request",
            ));
        };
        Ok(VisibleVentureDecision {
            id: DecisionId(required(value.decision, "venture.decision")?.value),
            revision: StateRevision(value.decision_revision),
            subject: decode_player(required(value.subject, "venture.subject")?),
            authority: decode_player(required(value.authority, "venture.authority")?),
            options: decode_options(request.options)?,
        })
    }
    pub(in crate::wire) fn encode_progress(
        value: &VisibleDungeonProgress,
    ) -> wire::VisibleDungeonProgress {
        wire::VisibleDungeonProgress {
            visit: value.visit.map(|visit| wire::VisibleDungeonVisit {
                source: visit.source,
                definition: Some(encode_card_id(visit.definition)),
                room: u32::from(visit.room.0),
            }),
            completed: value
                .completed
                .iter()
                .copied()
                .map(encode_card_id)
                .collect(),
        }
    }
    pub(in crate::wire) fn decode_progress(
        value: wire::VisibleDungeonProgress,
    ) -> Result<VisibleDungeonProgress, WireError> {
        crate::wire::bounded(value.completed.len(), "dungeon.completed")?;
        let visit = value
            .visit
            .map(|visit| {
                if visit.source == 0 {
                    return Err(WireError::new(WireErrorKind::InvalidId, "dungeon.source"));
                }
                Ok(VisibleDungeonVisit {
                    source: visit.source,
                    definition: decode_card_id(visit.definition, "dungeon.definition")?,
                    room: decode_room(visit.room)?,
                })
            })
            .transpose()?;
        Ok(VisibleDungeonProgress {
            visit,
            completed: value
                .completed
                .into_iter()
                .map(|card| decode_card_id(Some(card), "dungeon.completed"))
                .collect::<Result<_, _>>()?,
        })
    }

    pub(in crate::wire) mod projection {
        //! Public venture answers retain the issued decision fence and typed option.

        use crate::MagicCommand;
        use crate::wire::{WireError, WireErrorKind, required};
        #[cfg(test)]
        pub(in crate::wire) use tests::assert_public_venture_answers;
        use vizier_core::{DecisionId, StateRevision};
        use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

        /// Decode one diagram choice; the engine checks it against its issued options.
        /// # Errors
        /// Rejects a missing decision, option or an out-of-range room identity.
        pub fn decode_venture_selection(
            value: wire::VentureSelectionDecision,
        ) -> Result<MagicCommand, WireError> {
            Ok(MagicCommand::ChooseVenture {
                decision_id: DecisionId(required(value.decision, "venture.decision")?.value),
                decision_revision: StateRevision(value.decision_revision),
                option: crate::wire::client_venture::decode_option(required(
                    value.option,
                    "venture.option",
                )?)?,
            })
        }

        /// Encode one typed diagram choice without private object identities.
        /// # Errors
        /// Rejects a command that does not answer a venture decision.
        pub fn encode_venture_selection(
            value: &MagicCommand,
        ) -> Result<wire::VentureSelectionDecision, WireError> {
            let MagicCommand::ChooseVenture {
                decision_id,
                decision_revision,
                option,
            } = value
            else {
                return Err(WireError::new(
                    WireErrorKind::InvalidDecision,
                    "venture.kind",
                ));
            };
            Ok(wire::VentureSelectionDecision {
                decision: Some(core::DecisionId {
                    value: decision_id.0,
                }),
                decision_revision: decision_revision.0,
                option: Some(crate::wire::client_venture::encode_option(*option)),
            })
        }

        #[cfg(test)]
        mod tests {
            //! Public answers preserve both diagram identities and the issued decision fence.
            use super::*;
            pub(crate) fn assert_public_venture_answers() {
                for option in [
                    crate::VentureOption::Dungeon(vizier_content_magic::CardDefId::from_index(4)),
                    crate::VentureOption::Room(vizier_content_magic::dungeon::DungeonRoomId(65535)),
                ] {
                    let command = MagicCommand::ChooseVenture {
                        decision_id: DecisionId(91),
                        decision_revision: StateRevision(42),
                        option,
                    };
                    let encoded = encode_venture_selection(&command).unwrap();
                    assert_eq!(decode_venture_selection(encoded).unwrap(), command);
                }
                for option in [
                    None,
                    Some(wire::VentureOption { kind: None }),
                    Some(wire::VentureOption {
                        kind: Some(wire::venture_option::Kind::Room(65536)),
                    }),
                ] {
                    assert!(
                        decode_venture_selection(wire::VentureSelectionDecision {
                            decision: Some(core::DecisionId { value: 91 }),
                            decision_revision: 42,
                            option
                        })
                        .is_err()
                    );
                }
                assert!(
                    decode_venture_selection(wire::VentureSelectionDecision {
                        decision: None,
                        decision_revision: 42,
                        option: Some(wire::VentureOption {
                            kind: Some(wire::venture_option::Kind::Room(1))
                        })
                    })
                    .is_err()
                );
                assert!(encode_venture_selection(&MagicCommand::PassPriority).is_err());
            }
        }
    }
}
