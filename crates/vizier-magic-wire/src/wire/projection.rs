use vizier_core::{DecisionId, ObjectId, StateRevision};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::client_projection::{decode_client_state, encode_client_state};
use super::{
    MTG_WIRE_SCHEMA_VERSION, WireError, WireErrorKind, decode_basic_land_type, decode_card_id,
    decode_component_id, decode_mana_pick, decode_player, decode_text_word_substitution,
    decode_token_id, encode_basic_land_type, encode_card_id, encode_component_id, encode_player,
    encode_text_word_substitution, encode_token_id, required,
};
use crate::{
    ActionOffer, AttackBand, CombatDamageChoice, CombatDamageTarget, MagicCommand, MagicView,
    ManaPaymentChoice, Target, TargetSelection, VariableSelection, VisibleActionKind, VisibleCard,
    VisibleMagicPlayer, VisibleMana, VisiblePermanent, VisiblePermanentDefinition,
    VisibleStackObject, VisibleTarget, VisibleVariable,
};
use vizier_content_magic::ManaColor;

pub const PROJECTION_EPOCH_INITIAL: u64 = 1;

#[path = "projection_proliferate.rs"]
mod proliferate;
use crate::wire::client_venture::projection as venture;
pub use venture::{decode_venture_selection, encode_venture_selection};
#[path = "projection_floating_assignments.rs"]
mod floating_assignments;
#[path = "projection_mana_bonus.rs"]
pub(super) mod mana_bonus;
pub use floating_assignments::bind_payment_floating_assignments;
pub use mana_bonus::{
    bind_payment_counter_payments, bind_payment_triggered_mana, bind_prospective_mana_payment,
    encode_prospective_mana_pick,
};
#[path = "projection_visible.rs"]
mod visible;
pub use proliferate::{decode_proliferate_selection, encode_proliferate_selection};
pub(super) use visible::{
    decode_visible_permanent, decode_visible_player, decode_visible_stack, decode_visible_target,
    encode_visible_permanent, encode_visible_player, encode_visible_stack, encode_visible_target,
};

/// Encodes a public action using handles already issued to this viewer.
///
/// # Errors
///
/// Returns an error for a private-only command or an object without an issued
/// handle in the current projection epoch.
pub fn encode_command(
    value: &MagicCommand,
    project: impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::MagicCommand, WireError> {
    use wire::magic_command::Kind;
    let kind = match value {
        MagicCommand::ChooseStartingPlayer { on_play } => Kind::ChooseStartingPlayer(*on_play),
        MagicCommand::KeepOpeningHand => Kind::KeepOpeningHand(wire::ClientEmpty {}),
        MagicCommand::Mulligan => Kind::Mulligan(wire::ClientEmpty {}),
        MagicCommand::Concede => Kind::Concede(wire::ClientEmpty {}),
        MagicCommand::PlayLand { object } => Kind::PlayLand(object_command(*object, &project)?),
        MagicCommand::PlayBackFace { object } => {
            Kind::PlayBackFace(object_command(*object, &project)?)
        }
        MagicCommand::ActivateManaAbility { activation } => {
            Kind::ActivateManaAbility(mana_bonus::encode_command(*activation, None, &project)?)
        }
        MagicCommand::ActivateManaAbilityWithTriggeredMana {
            activation,
            accepted,
        } => Kind::ActivateManaAbility(mana_bonus::encode_command(
            *activation,
            Some(accepted),
            &project,
        )?),
        MagicCommand::ActivateAbility { activation } => {
            Kind::ActivateAbility(wire::AbilityCommand {
                source: Some(project_view_handle(
                    activation.source,
                    &project,
                    "command.ability.source",
                )?),
                ability_ordinal: activation.ability_ordinal,
            })
        }
        MagicCommand::CastSpell { object } => Kind::CastSpell(object_command(*object, &project)?),
        MagicCommand::PassPriority => Kind::PassPriority(wire::ClientEmpty {}),
        MagicCommand::DeclareAttackers {
            attacker_defenders,
            attackers,
            defender,
            bands,
        } => Kind::DeclareAttackers(wire::DeclareAttackers {
            attacker_defenders: attacker_defenders
                .iter()
                .map(|choice| super::attack_defenders::encode(choice, &project))
                .collect::<Result<_, _>>()?,
            attackers: attackers
                .iter()
                .map(|object| project_view_handle(*object, &project, "attackers.object"))
                .collect::<Result<_, _>>()?,
            defender: Some(encode_player(*defender)),
            bands: bands
                .iter()
                .map(|band| encode_attack_band(band, &project))
                .collect::<Result<_, _>>()?,
        }),
        MagicCommand::DeclareBlockers { blocks } => Kind::DeclareBlockers(wire::DeclareBlockers {
            blocks: blocks
                .iter()
                .map(|block| encode_block(block, &project))
                .collect::<Result<_, _>>()?,
        }),
        MagicCommand::AssignCombatDamage { assignments } => {
            Kind::AssignCombatDamage(wire::AssignCombatDamage {
                assignments: assignments
                    .iter()
                    .map(|assignment| encode_combat_damage(assignment, &project))
                    .collect::<Result<_, _>>()?,
            })
        }
        MagicCommand::ChooseModes { .. }
        | MagicCommand::TakeSpecialAction { .. }
        | MagicCommand::ChooseVariables { .. }
        | MagicCommand::ChooseTargets { .. }
        | MagicCommand::ChooseValue { .. }
        | MagicCommand::ChooseObject { .. }
        | MagicCommand::ChooseTappedState { .. }
        | MagicCommand::ChooseBasicLandType { .. }
        | MagicCommand::ChooseTextWordSubstitution { .. }
        | MagicCommand::ChooseManaAbility { .. }
        | MagicCommand::ChooseDamageInterception { .. }
        | MagicCommand::ChooseReplacement { .. }
        | MagicCommand::ChooseObjectGroup { .. }
        | MagicCommand::ChooseProliferate { .. }
        | MagicCommand::ChooseVenture { .. }
        | MagicCommand::ChooseTriggerOrder { .. }
        | MagicCommand::ChooseComponent { .. }
        | MagicCommand::ChooseDiscardPlacement { .. }
        | MagicCommand::DecisionCancellation { .. }
        | MagicCommand::ChoosePayment { .. } => {
            return Err(WireError::new(
                super::WireErrorKind::PrivateCommand,
                "command.kind",
            ));
        }
    };
    Ok(wire::MagicCommand { kind: Some(kind) })
}

fn object_command(
    object: ObjectId,
    project: &impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::ObjectCommand, WireError> {
    Ok(wire::ObjectCommand {
        object: Some(project_view_handle(object, project, "command.object")?),
    })
}

fn project_view_handle(
    object: ObjectId,
    project: &impl Fn(ObjectId) -> Option<u64>,
    field: &'static str,
) -> Result<core::ViewHandle, WireError> {
    project(object)
        .map(|value| core::ViewHandle { value })
        .ok_or_else(|| WireError::new(super::WireErrorKind::UnissuedHandle, field))
}

fn encode_block(
    value: &crate::BlockAssignment,
    project: &impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::BlockAssignment, WireError> {
    Ok(wire::BlockAssignment {
        blocker: Some(project_view_handle(
            value.blocker,
            project,
            "block.blocker",
        )?),
        attacker: Some(project_view_handle(
            value.attacker,
            project,
            "block.attacker",
        )?),
    })
}

fn encode_combat_damage(
    value: &CombatDamageChoice,
    project: &impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::CombatDamageDivision, WireError> {
    use wire::combat_damage_division::Recipient;
    Ok(wire::CombatDamageDivision {
        source: Some(project_view_handle(
            value.source,
            project,
            "combat_damage.source",
        )?),
        recipient: Some(match value.recipient {
            CombatDamageTarget::Object(object) => Recipient::Object(project_view_handle(
                object,
                project,
                "combat_damage.object",
            )?),
            CombatDamageTarget::Player(player) => Recipient::Player(encode_player(player)),
        }),
        amount: value.amount,
    })
}

#[must_use]
pub fn encode_view(value: &MagicView, projection_epoch: u64) -> wire::MagicViewSnapshot {
    wire::MagicViewSnapshot {
        schema_version: MTG_WIRE_SCHEMA_VERSION,
        viewer: Some(encode_player(value.viewer)),
        revision: Some(core::StateRevision {
            value: value.revision.0,
        }),
        projection_epoch,
        client: Some(encode_client_state(value)),
    }
}

/// Validates and converts a player projection into its domain DTO.
///
/// # Errors
///
/// Returns an error for an unsupported version, invalid cursor, or missing
/// required field.
pub fn decode_view(value: wire::MagicViewSnapshot) -> Result<MagicView, WireError> {
    if value.schema_version != MTG_WIRE_SCHEMA_VERSION {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedVersion,
            "view.schema_version",
        ));
    }
    if value.projection_epoch == 0 {
        return Err(WireError::new(
            super::WireErrorKind::InvalidCursor,
            "view.projection_epoch",
        ));
    }
    let client = decode_client_state(required(value.client, "view.client")?)?;
    Ok(MagicView {
        decision_source: client.decision_source,
        viewer: decode_player(required(value.viewer, "view.viewer")?),
        revision: StateRevision(required(value.revision, "view.revision")?.value),
        players: client.players,
        battlefield: client.battlefield,
        stack: client.stack,
        variable: client.variable,
        mode: client.mode,
        decision: client.decision,
        object_choice: client.object_choice,
        value_choice: client.value_choice,
        tap_state: client.tap_state,
        basic_land_type: client.basic_land_type,
        text_word: client.text_word,
        mana_ability: client.mana_ability,
        damage_order: client.damage_order,
        replacement: client.replacement,
        object_group: client.object_group,
        venture: client.venture,
        proliferate: client.proliferate,
        component: client.component,
        trigger_order: client.trigger_order,
        discard_placement: client.discard_placement,
        turn: client.turn,
        priority: client.priority,
        zones: client.zones,
        permanent_details: client.permanent_details,
        combat: client.combat,
        actions: client.actions,
        terminal: client.terminal,
        payment: client.payment,
        projected_event: client.projected_event,
        history: client.history,
    })
}

/// Converts a viewer command after resolving connection-scoped handles.
///
/// # Errors
///
/// Returns an error for a missing command variant, required field, or unknown
/// viewer handle.
pub fn decode_command(
    value: wire::MagicCommand,
    resolve: impl Fn(u64) -> Option<ObjectId>,
    offers: &[ActionOffer],
) -> Result<MagicCommand, WireError> {
    use wire::magic_command::Kind;
    match required(value.kind, "command.kind")? {
        Kind::ChooseStartingPlayer(on_play) => Ok(MagicCommand::ChooseStartingPlayer { on_play }),
        Kind::KeepOpeningHand(_) => Ok(MagicCommand::KeepOpeningHand),
        Kind::Mulligan(_) => Ok(MagicCommand::Mulligan),
        Kind::Concede(_) => Ok(MagicCommand::Concede),
        Kind::PlayLand(value) => {
            resolve_object(value, &resolve).map(|object| MagicCommand::PlayLand { object })
        }
        Kind::PlayBackFace(value) => {
            resolve_object(value, &resolve).map(|object| MagicCommand::PlayBackFace { object })
        }
        Kind::ActivateManaAbility(value) => {
            let activation = crate::ManaAbilityActivation {
                source: resolve_handle(
                    required(value.source, "command.mana.source")?.value,
                    &resolve,
                    "command.mana.source",
                )?,
                ability_ordinal: value.ability_ordinal,
                mana_kind: decode_mana_pick(value.mana_kind, value.mana_combination)?,
                sacrifice: None,
                counters_removed: None,
            };
            match value.triggered_mana {
                Some(selections) => Ok(MagicCommand::ActivateManaAbilityWithTriggeredMana {
                    activation,
                    accepted: mana_bonus::decode(selections, &resolve, None)?,
                }),
                None => Ok(MagicCommand::ActivateManaAbility { activation }),
            }
        }
        Kind::ActivateAbility(value) => Ok(MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: resolve_handle(
                    required(value.source, "command.ability.source")?.value,
                    &resolve,
                    "command.ability.source",
                )?,
                ability_ordinal: value.ability_ordinal,
            },
        }),
        Kind::CastSpell(value) => {
            resolve_object(value, &resolve).map(|object| MagicCommand::CastSpell { object })
        }
        Kind::PassPriority(_) => Ok(MagicCommand::PassPriority),
        Kind::DeclareAttackers(value) => Ok(MagicCommand::DeclareAttackers {
            attacker_defenders: value
                .attacker_defenders
                .into_iter()
                .map(|choice| super::attack_defenders::decode(choice, &resolve))
                .collect::<Result<_, _>>()?,
            attackers: value
                .attackers
                .into_iter()
                .map(|handle| {
                    resolve(handle.value).ok_or_else(|| {
                        WireError::new(super::WireErrorKind::UnknownHandle, "attackers.object")
                    })
                })
                .collect::<Result<_, _>>()?,
            defender: decode_player(required(value.defender, "attackers.defender")?),
            bands: value
                .bands
                .into_iter()
                .map(|band| decode_attack_band(band, &resolve))
                .collect::<Result<_, _>>()?,
        }),
        Kind::DeclareBlockers(value) => Ok(MagicCommand::DeclareBlockers {
            blocks: decode_blocks(value.blocks, &resolve)?,
        }),
        Kind::AssignCombatDamage(value) => Ok(MagicCommand::AssignCombatDamage {
            assignments: value
                .assignments
                .into_iter()
                .map(|assignment| decode_combat_damage(assignment, &resolve))
                .collect::<Result<_, _>>()?,
        }),
        Kind::TakeAction(value) => decode_offered_action(value, &resolve, offers),
    }
}

fn decode_offered_action(
    value: wire::TakeOfferedAction,
    resolve: &impl Fn(u64) -> Option<ObjectId>,
    offers: &[ActionOffer],
) -> Result<MagicCommand, WireError> {
    let offer_id = required(value.offer_id, "action.offer_id")?.value;
    let offer = offers
        .iter()
        .find(|offer| offer.id == offer_id)
        .ok_or_else(|| WireError::new(super::WireErrorKind::StaleOffer, "action.offer_id"))?;
    let objects = value
        .objects
        .into_iter()
        .map(|handle| resolve_handle(handle.value, resolve, "action.object"))
        .collect::<Result<Vec<_>, _>>()?;
    let player = value.player.map(decode_player);
    let blocks = value
        .blocks
        .into_iter()
        .map(|block| decode_block(block, resolve))
        .collect::<Result<Vec<_>, _>>()?;
    let damage = value
        .damage_assignments
        .into_iter()
        .map(|assignment| decode_combat_damage(assignment, resolve))
        .collect::<Result<Vec<_>, _>>()?;
    let bands = value
        .bands
        .into_iter()
        .map(|band| decode_attack_band(band, resolve))
        .collect::<Result<Vec<_>, _>>()?;
    let source = offer.source.and_then(resolve);
    let mut command = command_for_offer(offer, source, &objects, player, &blocks, &damage, &bands)?;
    if let Some(selections) = value.triggered_mana {
        let MagicCommand::ActivateManaAbility { activation } = command else {
            return Err(WireError::new(
                WireErrorKind::InvalidOfferParameters,
                "action.mana.triggered",
            ));
        };
        command = MagicCommand::ActivateManaAbilityWithTriggeredMana {
            activation,
            accepted: mana_bonus::decode(selections, resolve, Some(&offer.triggered_mana_options))?,
        };
    }
    let choices = value
        .attacker_defenders
        .into_iter()
        .map(|choice| super::attack_defenders::decode(choice, resolve))
        .collect::<Result<Vec<_>, _>>()?;
    if let MagicCommand::DeclareAttackers {
        attacker_defenders, ..
    } = &mut command
    {
        *attacker_defenders = choices;
    } else if !choices.is_empty() {
        return Err(WireError::new(
            super::WireErrorKind::InvalidDomain,
            "action.attacker_defenders",
        ));
    }
    validate_offer_arguments(&command, &objects, player, &blocks, &damage, &bands)?;
    Ok(command)
}

fn command_for_offer(
    offer: &ActionOffer,
    source: Option<ObjectId>,
    objects: &[ObjectId],
    player: Option<vizier_core::PlayerId>,
    blocks: &[crate::BlockAssignment],
    damage: &[CombatDamageChoice],
    bands: &[AttackBand],
) -> Result<MagicCommand, WireError> {
    let object = |field| {
        source.ok_or_else(|| WireError::new(super::WireErrorKind::MissingOfferSource, field))
    };
    match offer.kind {
        VisibleActionKind::PlayFirst => Ok(MagicCommand::ChooseStartingPlayer { on_play: true }),
        VisibleActionKind::DrawFirst => Ok(MagicCommand::ChooseStartingPlayer { on_play: false }),
        VisibleActionKind::KeepOpeningHand => Ok(MagicCommand::KeepOpeningHand),
        VisibleActionKind::Mulligan => Ok(MagicCommand::Mulligan),
        VisibleActionKind::PlayLand => {
            object("action.play_land").map(|object| MagicCommand::PlayLand { object })
        }
        VisibleActionKind::PlayBackFace => {
            object("action.play_back_face").map(|object| MagicCommand::PlayBackFace { object })
        }
        VisibleActionKind::ActivateManaAbility => Ok(MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source: object("action.mana")?,
                ability_ordinal: offer.ability_ordinal.ok_or_else(|| {
                    WireError::new(super::WireErrorKind::MissingField, "action.mana.ability")
                })?,
                mana_kind: offer.mana_kind,
                sacrifice: None,
                counters_removed: None,
            },
        }),
        VisibleActionKind::ActivateAbility => Ok(MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: object("action.ability")?,
                ability_ordinal: offer.ability_ordinal.ok_or_else(|| {
                    WireError::new(super::WireErrorKind::MissingField, "action.ability.ordinal")
                })?,
            },
        }),
        VisibleActionKind::TakeSpecialAction => Ok(MagicCommand::TakeSpecialAction {
            effect: offer.effect.ok_or_else(|| {
                WireError::new(super::WireErrorKind::MissingField, "action.special.effect")
            })?,
        }),
        VisibleActionKind::CastSpell => {
            object("action.cast").map(|object| MagicCommand::CastSpell { object })
        }
        VisibleActionKind::PassPriority => Ok(MagicCommand::PassPriority),
        VisibleActionKind::DeclareAttackers => Ok(MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: objects.to_vec(),
            defender: player.ok_or_else(|| {
                WireError::new(super::WireErrorKind::MissingField, "action.defender")
            })?,
            bands: bands.to_vec(),
        }),
        VisibleActionKind::DeclareBlockers => Ok(MagicCommand::DeclareBlockers {
            blocks: blocks.to_vec(),
        }),
        VisibleActionKind::AssignCombatDamage => Ok(MagicCommand::AssignCombatDamage {
            assignments: damage.to_vec(),
        }),
        VisibleActionKind::Concede => Ok(MagicCommand::Concede),
    }
}

fn validate_offer_arguments(
    command: &MagicCommand,
    objects: &[ObjectId],
    player: Option<vizier_core::PlayerId>,
    blocks: &[crate::BlockAssignment],
    damage: &[CombatDamageChoice],
    bands: &[AttackBand],
) -> Result<(), WireError> {
    let invalid = match command {
        MagicCommand::DeclareAttackers { .. } => !blocks.is_empty() || !damage.is_empty(),
        MagicCommand::DeclareBlockers { .. } => {
            !objects.is_empty() || player.is_some() || !damage.is_empty() || !bands.is_empty()
        }
        MagicCommand::AssignCombatDamage { .. } => {
            !objects.is_empty() || player.is_some() || !blocks.is_empty() || !bands.is_empty()
        }
        _ => {
            !objects.is_empty()
                || player.is_some()
                || !blocks.is_empty()
                || !damage.is_empty()
                || !bands.is_empty()
        }
    };
    if invalid {
        Err(WireError::new(
            super::WireErrorKind::InvalidOfferParameters,
            "action",
        ))
    } else {
        Ok(())
    }
}

fn encode_attack_band(
    band: &AttackBand,
    project: &impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::AttackBand, WireError> {
    Ok(wire::AttackBand {
        attackers: band
            .attackers
            .iter()
            .map(|object| project_view_handle(*object, project, "attackers.band.object"))
            .collect::<Result<_, _>>()?,
    })
}

fn decode_attack_band(
    band: wire::AttackBand,
    resolve: &impl Fn(u64) -> Option<ObjectId>,
) -> Result<AttackBand, WireError> {
    Ok(AttackBand {
        attackers: band
            .attackers
            .into_iter()
            .map(|handle| resolve_handle(handle.value, resolve, "attackers.band.object"))
            .collect::<Result<_, _>>()?,
    })
}

/// Converts a grouped target answer after resolving viewer handles.
///
/// # Errors
///
/// Returns an error for missing fields, unsupported target kinds, or unknown
/// viewer handles.
pub fn decode_target_selection(
    value: wire::TargetSelectionDecision,
    resolve: impl Fn(u64) -> Option<ObjectId>,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ChooseTargets {
        decision_id: DecisionId(required(value.decision, "targets.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        groups: value
            .groups
            .into_iter()
            .map(|group| decode_target_group(group, &resolve))
            .collect::<Result<_, _>>()?,
    })
}

/// Converts a variable answer into its domain command.
///
/// # Errors
///
/// Returns an error for missing identifiers or negative chosen values.
pub fn decode_variable_selection(
    value: wire::VariableSelectionDecision,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ChooseVariables {
        decision_id: DecisionId(required(value.decision, "variables.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        variables: value
            .variables
            .into_iter()
            .map(|selection| {
                if selection.value < 0 {
                    return Err(WireError::new(
                        super::WireErrorKind::OutOfRange,
                        "variables.value",
                    ));
                }
                Ok(VariableSelection {
                    variable: crate::state::VariableId(
                        required(selection.variable, "variables.variable")?.value,
                    ),
                    value: crate::state::GameInt::new(selection.value),
                })
            })
            .collect::<Result<_, WireError>>()?,
    })
}

/// Converts a mode answer into its domain command.
///
/// # Errors
///
/// Returns an error for a missing decision identifier or an empty selection.
pub fn decode_mode_selection(
    value: wire::ModeSelectionDecision,
) -> Result<MagicCommand, WireError> {
    if value.modes.is_empty() {
        return Err(WireError::new(
            super::WireErrorKind::OutOfRange,
            "modes.selection",
        ));
    }
    Ok(MagicCommand::ChooseModes {
        decision_id: DecisionId(required(value.decision, "modes.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        modes: value.modes.into_iter().map(crate::state::ModeId).collect(),
    })
}

/// Converts an object-choice answer after resolving its viewer handle.
///
/// # Errors
///
/// Returns an error for missing identifiers or an unknown viewer handle.
pub fn decode_object_selection(
    value: wire::ObjectSelectionDecision,
    resolve: impl Fn(u64) -> Option<ObjectId>,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ChooseObject {
        decision_id: DecisionId(required(value.decision, "object_choice.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        object: resolve_handle(
            required(value.object, "object_choice.object")?.value,
            &resolve,
            "object_choice.object",
        )?,
    })
}

/// Converts a tap-state answer into its domain command.
///
/// # Errors
///
/// Returns an error for a missing identifier or unspecified tap state.
pub fn decode_tap_state_selection(
    value: wire::TapStateSelectionDecision,
) -> Result<MagicCommand, WireError> {
    let tapped = match wire::TapState::try_from(value.state)
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidEnum, "tap_state.state"))?
    {
        wire::TapState::Tapped => true,
        wire::TapState::Untapped => false,
        wire::TapState::Unspecified => {
            return Err(WireError::new(
                super::WireErrorKind::InvalidEnum,
                "tap_state.state",
            ));
        }
    };
    Ok(MagicCommand::ChooseTappedState {
        decision_id: DecisionId(required(value.decision, "tap_state.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        tapped,
    })
}

/// Encodes a tap-state answer.
///
/// # Errors
///
/// Returns an error when `value` is not a tap-state answer.
pub fn encode_tap_state_selection(
    value: &MagicCommand,
) -> Result<wire::TapStateSelectionDecision, WireError> {
    let MagicCommand::ChooseTappedState {
        decision_id,
        decision_revision,
        tapped,
    } = value
    else {
        return Err(WireError::new(
            super::WireErrorKind::InvalidDecision,
            "tap_state.kind",
        ));
    };
    Ok(wire::TapStateSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        state: if *tapped {
            wire::TapState::Tapped as i32
        } else {
            wire::TapState::Untapped as i32
        },
    })
}

/// Converts a basic-land-type answer into its domain command.
///
/// # Errors
///
/// Returns an error for a missing identifier or unspecified land type.
pub fn decode_basic_land_type_selection(
    value: wire::BasicLandTypeSelectionDecision,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ChooseBasicLandType {
        decision_id: DecisionId(required(value.decision, "basic_land_type.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        land_type: decode_basic_land_type(value.land_type, "basic_land_type.land_type")?,
    })
}

/// Encodes a basic-land-type answer.
///
/// # Errors
///
/// Returns an error when `value` is not a basic-land-type answer.
pub fn encode_basic_land_type_selection(
    value: &MagicCommand,
) -> Result<wire::BasicLandTypeSelectionDecision, WireError> {
    let MagicCommand::ChooseBasicLandType {
        decision_id,
        decision_revision,
        land_type,
    } = value
    else {
        return Err(WireError::new(
            super::WireErrorKind::InvalidDecision,
            "basic_land_type.kind",
        ));
    };
    Ok(wire::BasicLandTypeSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        land_type: encode_basic_land_type(*land_type),
    })
}

/// Converts a typed text-word answer into its domain command.
///
/// # Errors
///
/// Returns an error for a missing identifier, invalid domain, or equal words.
pub fn decode_text_word_substitution_selection(
    value: wire::TextWordSubstitutionDecision,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ChooseTextWordSubstitution {
        decision_id: DecisionId(required(value.decision, "text_word.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        substitution: decode_text_word_substitution(required(
            value.substitution,
            "text_word.substitution",
        )?)?,
    })
}

/// Encodes a typed text-word answer.
///
/// # Errors
///
/// Returns an error when `value` is not a text-word answer.
pub fn encode_text_word_substitution_selection(
    value: &MagicCommand,
) -> Result<wire::TextWordSubstitutionDecision, WireError> {
    let MagicCommand::ChooseTextWordSubstitution {
        decision_id,
        decision_revision,
        substitution,
    } = value
    else {
        return Err(WireError::new(
            super::WireErrorKind::InvalidDecision,
            "text_word.kind",
        ));
    };
    Ok(wire::TextWordSubstitutionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        substitution: Some(encode_text_word_substitution(*substitution)),
    })
}

/// Converts a damage-interception answer into its domain command.
///
/// # Errors
///
/// Returns an error for a missing identifier or zero option.
pub fn decode_damage_interception_selection(
    value: wire::DamageInterceptionSelectionDecision,
) -> Result<MagicCommand, WireError> {
    if value.option_id == 0 {
        return Err(WireError::new(
            WireErrorKind::InvalidDecision,
            "damage_interception.option_id",
        ));
    }
    Ok(MagicCommand::ChooseDamageInterception {
        decision_id: DecisionId(required(value.decision, "damage_interception.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        option: value.option_id,
    })
}

/// Encodes a damage-interception answer.
///
/// # Errors
///
/// Returns an error when `value` is not a damage-interception answer.
pub fn encode_damage_interception_selection(
    value: &MagicCommand,
) -> Result<wire::DamageInterceptionSelectionDecision, WireError> {
    let MagicCommand::ChooseDamageInterception {
        decision_id,
        decision_revision,
        option,
    } = value
    else {
        return Err(WireError::new(
            WireErrorKind::InvalidDecision,
            "damage_interception.kind",
        ));
    };
    Ok(wire::DamageInterceptionSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        option_id: *option,
    })
}

/// Converts an optional-replacement answer into its domain command.
///
/// Option zero declines every offered replacement.
///
/// # Errors
///
/// Returns an error when the decision identifier is absent.
pub fn decode_replacement_selection(
    value: wire::ReplacementSelectionDecision,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ChooseReplacement {
        decision_id: DecisionId(required(value.decision, "replacement.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        option: value.option_id,
    })
}

/// Encodes an optional-replacement answer.
///
/// # Errors
///
/// Returns an error when the command is not a replacement answer.
pub fn encode_replacement_selection(
    value: &MagicCommand,
) -> Result<wire::ReplacementSelectionDecision, WireError> {
    let MagicCommand::ChooseReplacement {
        decision_id,
        decision_revision,
        option,
    } = value
    else {
        return Err(WireError::new(
            WireErrorKind::InvalidDecision,
            "replacement.kind",
        ));
    };
    Ok(wire::ReplacementSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        option_id: *option,
    })
}

/// Converts a simultaneous object-group answer using viewer handles.
///
/// # Errors
///
/// Returns an error when the decision is incomplete or a handle cannot be resolved.
pub fn decode_object_group_selection(
    value: wire::ObjectGroupSelectionDecision,
    resolve: impl Fn(u64) -> Option<ObjectId>,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ChooseObjectGroup {
        decision_id: DecisionId(required(value.decision, "object_group.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        objects: value
            .objects
            .into_iter()
            .map(|handle| resolve_handle(handle.value, &resolve, "object_group.object"))
            .collect::<Result<_, _>>()?,
    })
}

/// Encodes a simultaneous object-group answer using viewer handles.
///
/// # Errors
///
/// Returns an error when the command kind is wrong or an object cannot be projected.
pub fn encode_object_group_selection(
    value: &MagicCommand,
    project: impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::ObjectGroupSelectionDecision, WireError> {
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        objects,
    } = value
    else {
        return Err(WireError::new(
            WireErrorKind::InvalidDecision,
            "object_group.kind",
        ));
    };
    Ok(wire::ObjectGroupSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        objects: objects
            .iter()
            .map(|object| project_view_handle(*object, &project, "object_group.object"))
            .collect::<Result<_, _>>()?,
    })
}

/// Converts a private outside-game component answer.
///
/// # Errors
///
/// Returns an error when the decision or selected component is absent or invalid.
pub fn decode_component_selection(
    value: wire::ComponentSelectionDecision,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ChooseComponent {
        decision_id: DecisionId(required(value.decision, "component.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        component: decode_component_id(value.component, "component.component")?,
    })
}

/// Encodes a private outside-game component answer.
///
/// # Errors
///
/// Returns an error when the command is not a component-selection answer.
pub fn encode_component_selection(
    value: &MagicCommand,
) -> Result<wire::ComponentSelectionDecision, WireError> {
    let MagicCommand::ChooseComponent {
        decision_id,
        decision_revision,
        component,
    } = value
    else {
        return Err(WireError::new(
            WireErrorKind::InvalidDecision,
            "component.kind",
        ));
    };
    Ok(wire::ComponentSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        component: Some(encode_component_id(*component)),
    })
}

/// Converts an ordered discard-placement answer using viewer handles.
///
/// # Errors
///
/// Returns an error when the decision is incomplete or a handle cannot be resolved.
pub fn decode_discard_placement_selection(
    value: wire::DiscardPlacementSelectionDecision,
    resolve: impl Fn(u64) -> Option<ObjectId>,
) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::ChooseDiscardPlacement {
        decision_id: DecisionId(required(value.decision, "discard_placement.decision")?.value),
        decision_revision: StateRevision(value.decision_revision),
        library_top: value
            .library_top
            .into_iter()
            .map(|handle| resolve_handle(handle.value, &resolve, "discard_placement.card"))
            .collect::<Result<_, _>>()?,
    })
}

/// Encodes an ordered discard-placement answer using viewer handles.
///
/// # Errors
///
/// Returns an error when the command kind is wrong or a card cannot be projected.
pub fn encode_discard_placement_selection(
    value: &MagicCommand,
    project: impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::DiscardPlacementSelectionDecision, WireError> {
    let MagicCommand::ChooseDiscardPlacement {
        decision_id,
        decision_revision,
        library_top,
    } = value
    else {
        return Err(WireError::new(
            WireErrorKind::InvalidDecision,
            "discard_placement.kind",
        ));
    };
    Ok(wire::DiscardPlacementSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        library_top: library_top
            .iter()
            .map(|card| project_view_handle(*card, &project, "discard_placement.card"))
            .collect::<Result<_, _>>()?,
    })
}

/// Encodes an object-choice answer using a handle issued to the viewer.
///
/// # Errors
///
/// Returns an error for another command kind or an unissued object handle.
pub fn encode_object_selection(
    value: &MagicCommand,
    project: impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::ObjectSelectionDecision, WireError> {
    let MagicCommand::ChooseObject {
        decision_id,
        decision_revision,
        object,
    } = value
    else {
        return Err(WireError::new(
            super::WireErrorKind::InvalidDecision,
            "object_choice.kind",
        ));
    };
    Ok(wire::ObjectSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        object: Some(project_view_handle(
            *object,
            &project,
            "object_choice.object",
        )?),
    })
}

/// Encodes a variable answer.
///
/// # Errors
///
/// Returns an error when `value` is not a variable-selection answer.
pub fn encode_variable_selection(
    value: &MagicCommand,
) -> Result<wire::VariableSelectionDecision, WireError> {
    let MagicCommand::ChooseVariables {
        decision_id,
        decision_revision,
        variables,
    } = value
    else {
        return Err(WireError::new(
            super::WireErrorKind::InvalidDecision,
            "variables.kind",
        ));
    };
    Ok(wire::VariableSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        variables: variables
            .iter()
            .map(|selection| wire::VariableSelection {
                variable: Some(wire::VariableId {
                    value: selection.variable.0,
                }),
                value: selection.value.get(),
            })
            .collect(),
    })
}

/// Encodes a mode answer.
///
/// # Errors
///
/// Returns an error when `value` is not a mode-selection answer.
pub fn encode_mode_selection(
    value: &MagicCommand,
) -> Result<wire::ModeSelectionDecision, WireError> {
    let MagicCommand::ChooseModes {
        decision_id,
        decision_revision,
        modes,
    } = value
    else {
        return Err(WireError::new(
            super::WireErrorKind::InvalidDecision,
            "modes.kind",
        ));
    };
    Ok(wire::ModeSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        modes: modes.iter().map(|mode| mode.0).collect(),
    })
}

/// Encodes a grouped target answer using handles already issued to the viewer.
///
/// # Errors
///
/// Returns an error when `value` is not a target answer or refers to an object
/// without an issued handle in the current projection epoch.
pub fn encode_target_selection(
    value: &MagicCommand,
    project: impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::TargetSelectionDecision, WireError> {
    let MagicCommand::ChooseTargets {
        decision_id,
        decision_revision,
        groups,
    } = value
    else {
        return Err(WireError::new(
            super::WireErrorKind::InvalidDecision,
            "targets.kind",
        ));
    };
    Ok(wire::TargetSelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: decision_revision.0,
        groups: groups
            .iter()
            .map(|group| encode_target_group(group, &project))
            .collect::<Result<_, _>>()?,
    })
}

fn encode_target_group(
    value: &TargetSelection,
    project: &impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::TargetGroupSelection, WireError> {
    Ok(wire::TargetGroupSelection {
        group_id: Some(wire::TargetGroupId {
            value: value.group_id,
        }),
        targets: value
            .targets
            .iter()
            .copied()
            .map(|target| encode_domain_target(target, project))
            .collect::<Result<_, _>>()?,
        divisions: value.divisions.clone(),
    })
}

#[cfg(test)]
#[path = "projection_tests.rs"]
mod tests;

fn encode_domain_target(
    value: Target,
    project: &impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::ViewerTarget, WireError> {
    Ok(wire::ViewerTarget {
        kind: Some(match value {
            Target::Player(player) => wire::viewer_target::Kind::Player(encode_player(player)),
            Target::Object(object) => wire::viewer_target::Kind::Object(project_view_handle(
                object,
                project,
                "targets.target.object",
            )?),
        }),
    })
}

fn decode_target_group(
    value: wire::TargetGroupSelection,
    resolve: &impl Fn(u64) -> Option<ObjectId>,
) -> Result<TargetSelection, WireError> {
    Ok(TargetSelection {
        group_id: required(value.group_id, "targets.group_id")?.value,
        targets: value
            .targets
            .into_iter()
            .map(|target| decode_domain_target(target, resolve))
            .collect::<Result<_, _>>()?,
        divisions: value.divisions,
    })
}

fn decode_domain_target(
    value: wire::ViewerTarget,
    resolve: &impl Fn(u64) -> Option<ObjectId>,
) -> Result<Target, WireError> {
    match required(value.kind, "targets.target.kind")? {
        wire::viewer_target::Kind::Player(player) => Ok(Target::Player(decode_player(player))),
        wire::viewer_target::Kind::Object(handle) => {
            resolve_handle(handle.value, resolve, "targets.target.object").map(Target::Object)
        }
        wire::viewer_target::Kind::Team(_) => Err(WireError::new(
            super::WireErrorKind::UnsupportedTarget,
            "targets.target.team",
        )),
    }
}

pub(super) const fn encode_payment_choice(value: &ManaPaymentChoice) -> wire::PaymentChoiceKind {
    match value {
        ManaPaymentChoice::Assist { .. } => wire::PaymentChoiceKind::Assist,
        ManaPaymentChoice::Contribute { .. } => wire::PaymentChoiceKind::Contribute,
        ManaPaymentChoice::Splice { .. } => wire::PaymentChoiceKind::Splice,
        ManaPaymentChoice::Teamwork => wire::PaymentChoiceKind::Teamwork,
        ManaPaymentChoice::Bargain => wire::PaymentChoiceKind::Bargain,
        ManaPaymentChoice::Kick => wire::PaymentChoiceKind::Kick,
        ManaPaymentChoice::KickSecond => wire::PaymentChoiceKind::KickSecond,
        ManaPaymentChoice::Replicate { .. } => wire::PaymentChoiceKind::Replicate,
        ManaPaymentChoice::Buyback => wire::PaymentChoiceKind::Buyback,
        ManaPaymentChoice::Pay(selection) if selection.phyrexian_life > 0 => {
            wire::PaymentChoiceKind::PayPhyrexianLife
        }
        ManaPaymentChoice::Pay(_) => wire::PaymentChoiceKind::Pay,
        // The private checkpoint format predates the explicit life branch,
        // which it stores as a commit marked as paying life.
        ManaPaymentChoice::PayLife => wire::PaymentChoiceKind::Commit,
        ManaPaymentChoice::AutoPay { .. } => wire::PaymentChoiceKind::AutoPay,
        ManaPaymentChoice::Cancel => wire::PaymentChoiceKind::Cancel,
    }
}

fn decode_block(
    value: wire::BlockAssignment,
    resolve: &impl Fn(u64) -> Option<ObjectId>,
) -> Result<crate::BlockAssignment, WireError> {
    Ok(crate::BlockAssignment {
        blocker: resolve_handle(
            required(value.blocker, "block.blocker")?.value,
            resolve,
            "block.blocker",
        )?,
        attacker: resolve_handle(
            required(value.attacker, "block.attacker")?.value,
            resolve,
            "block.attacker",
        )?,
    })
}

fn decode_blocks(
    values: Vec<wire::BlockAssignment>,
    resolve: &impl Fn(u64) -> Option<ObjectId>,
) -> Result<Vec<crate::BlockAssignment>, WireError> {
    values
        .into_iter()
        .map(|block| decode_block(block, resolve))
        .collect()
}

fn decode_combat_damage(
    value: wire::CombatDamageDivision,
    resolve: &impl Fn(u64) -> Option<ObjectId>,
) -> Result<CombatDamageChoice, WireError> {
    use wire::combat_damage_division::Recipient;
    let recipient = match required(value.recipient, "combat_damage.recipient")? {
        Recipient::Object(object) => CombatDamageTarget::Object(resolve_handle(
            object.value,
            resolve,
            "combat_damage.object",
        )?),
        Recipient::Player(player) => CombatDamageTarget::Player(decode_player(player)),
    };
    Ok(CombatDamageChoice {
        source: resolve_handle(
            required(value.source, "combat_damage.source")?.value,
            resolve,
            "combat_damage.source",
        )?,
        recipient,
        amount: value.amount,
    })
}

fn resolve_handle(
    handle: u64,
    resolve: &impl Fn(u64) -> Option<ObjectId>,
    field: &'static str,
) -> Result<ObjectId, WireError> {
    resolve(handle).ok_or_else(|| WireError::new(super::WireErrorKind::UnknownHandle, field))
}

fn resolve_object(
    value: wire::ObjectCommand,
    resolve: &impl Fn(u64) -> Option<ObjectId>,
) -> Result<ObjectId, WireError> {
    let handle = required(value.object, "command.object")?;
    resolve(handle.value)
        .ok_or_else(|| WireError::new(super::WireErrorKind::UnknownHandle, "command.object"))
}
