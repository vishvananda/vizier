use std::collections::BTreeMap;

use vizier_protocol::vizier::{mtg::v2 as mtg, protocol::v1 as protocol};

use crate::model::{
    RenderAction, RenderCard, RenderCombat, RenderDecision, RenderDeckPreset, RenderLobby,
    RenderMana, RenderModel, RenderPayment, RenderPaymentSource, RenderPermanent, RenderPlayer,
    RenderPriority, RenderRulesTextBlock, RenderRulesTextToken, RenderSeat, RenderStackObject,
    RenderTarget, RenderTargetGroup, RenderTerminal, RenderTextWordDecision, RenderTurn,
    RenderVariableRange, RenderZone,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderError {
    MissingAttacker,
    MissingAuthority,
    MissingBlocker,
    MissingCardDefinition,
    MissingCardHandle,
    MissingClientProjection,
    MissingCombatId,
    MissingController,
    MissingCounterKind,
    MissingDecisionId,
    MissingDecisionRequest,
    MissingDefender,
    MissingMana,
    MissingManaRequirementKind,
    MissingOfferId,
    MissingOfferRevision,
    MissingOwner,
    MissingPaymentOfferId,
    MissingPaymentSource,
    MissingPermanentDefinition,
    MissingPermanentDetail,
    MissingPermanentHandle,
    MissingPlayer,
    MissingPriority,
    MissingPriorityGrant,
    MissingProjectedEvent,
    MissingRevision,
    MissingStackController,
    MissingStackHandle,
    MissingSubject,
    MissingTargetGroupId,
    MissingTargetKind,
    MissingTargetOccurrenceId,
    InvalidRulesTextProvenance,
    InvalidRulesTextTokenKind,
    InvalidStackObjectKind,
    MissingTurn,
    MissingTurnId,
    MissingViewer,
    UnknownManaRequirementKind,
    UnknownTerminalReason,
}

impl RenderError {
    const fn code(self) -> &'static str {
        match self {
            Self::InvalidRulesTextProvenance => "invalid_rules_text_provenance",
            Self::InvalidRulesTextTokenKind => "invalid_rules_text_token_kind",
            Self::InvalidStackObjectKind => "invalid_stack_object_kind",
            Self::MissingAttacker => "missing_attacker",
            Self::MissingAuthority => "missing_authority",
            Self::MissingBlocker => "missing_blocker",
            Self::MissingCardDefinition => "missing_card_definition",
            Self::MissingCardHandle => "missing_card_handle",
            Self::MissingClientProjection => "missing_client_projection",
            Self::MissingCombatId => "missing_combat_id",
            Self::MissingController => "missing_controller",
            Self::MissingCounterKind => "missing_counter_kind",
            Self::MissingDecisionId => "missing_decision_id",
            Self::MissingDecisionRequest => "missing_decision_request",
            Self::MissingDefender => "missing_defender",
            Self::MissingMana => "missing_mana",
            Self::MissingManaRequirementKind => "missing_mana_requirement_kind",
            Self::MissingOfferId => "missing_offer_id",
            Self::MissingOfferRevision => "missing_offer_revision",
            Self::MissingOwner => "missing_owner",
            Self::MissingPaymentOfferId => "missing_payment_offer_id",
            Self::MissingPaymentSource => "missing_payment_source",
            Self::MissingPermanentDefinition => "missing_permanent_definition",
            Self::MissingPermanentDetail => "missing_permanent_detail",
            Self::MissingPermanentHandle => "missing_permanent_handle",
            Self::MissingPlayer => "missing_player",
            Self::MissingPriority => "missing_priority",
            Self::MissingPriorityGrant => "missing_priority_grant",
            Self::MissingProjectedEvent => "missing_projected_event",
            Self::MissingRevision => "missing_revision",
            Self::MissingStackController => "missing_stack_controller",
            Self::MissingStackHandle => "missing_stack_handle",
            Self::MissingSubject => "missing_subject",
            Self::MissingTargetGroupId => "missing_target_group_id",
            Self::MissingTargetKind => "missing_target_kind",
            Self::MissingTargetOccurrenceId => "missing_target_occurrence_id",
            Self::MissingTurn => "missing_turn",
            Self::MissingTurnId => "missing_turn_id",
            Self::MissingViewer => "missing_viewer",
            Self::UnknownManaRequirementKind => "unknown_mana_requirement_kind",
            Self::UnknownTerminalReason => "unknown_terminal_reason",
        }
    }
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for RenderError {}

pub(crate) fn apply_lobby(model: &mut RenderModel, lobby: protocol::LocalLobbyView) {
    model.lobby = Some(RenderLobby {
        seats: lobby
            .seats
            .into_iter()
            .map(|seat| {
                let (deck_preset_id, custom_deck) = match seat.own_deck {
                    Some(protocol::local_seat_view::OwnDeck::OwnDeckPresetId(id)) => {
                        (Some(id), None)
                    }
                    Some(protocol::local_seat_view::OwnDeck::OwnCustomDeck(deck)) => (
                        None,
                        Some(
                            deck.cards
                                .into_iter()
                                .map(|definition| definition.value)
                                .collect(),
                        ),
                    ),
                    None => (None, None),
                };
                RenderSeat {
                    seat: enum_name(
                        protocol::LocalSeat::try_from(seat.seat)
                            .map_or("unknown", |value| value.as_str_name()),
                    ),
                    occupied: seat.occupied,
                    own_seat: seat.own_seat,
                    deck_preset_id,
                    custom_deck,
                }
            })
            .collect(),
        deck_presets: lobby
            .deck_presets
            .into_iter()
            .map(|preset| RenderDeckPreset {
                id: preset.preset_id,
                name: preset.display_name,
                summary: preset.summary,
            })
            .collect(),
        match_started: lobby.match_started,
    });
}

pub(crate) fn apply_snapshot(
    model: &mut RenderModel,
    snapshot: &mtg::MagicViewSnapshot,
) -> Result<(), RenderError> {
    let client = snapshot
        .client
        .as_ref()
        .ok_or(RenderError::MissingClientProjection)?;
    apply_client_state(
        model,
        client,
        snapshot
            .revision
            .as_ref()
            .ok_or(RenderError::MissingRevision)?
            .value,
        snapshot
            .viewer
            .as_ref()
            .ok_or(RenderError::MissingViewer)?
            .value,
        snapshot.projection_epoch,
    )
}

pub(crate) fn apply_client_state(
    model: &mut RenderModel,
    client: &mtg::MagicClientState,
    revision: u64,
    viewer: u32,
    projection_epoch: u64,
) -> Result<(), RenderError> {
    let turn = client.turn.as_ref().ok_or(RenderError::MissingTurn)?;
    let priority = client
        .priority
        .as_ref()
        .ok_or(RenderError::MissingPriority)?;
    model.revision = revision;
    model.viewer = Some(viewer);
    model.projection_epoch = projection_epoch;
    model.projected_event = client
        .projected_event
        .as_ref()
        .ok_or(RenderError::MissingProjectedEvent)?
        .value;
    model.lobby = None;
    model.turn = Some(render_turn(turn)?);
    model.priority = Some(render_priority(priority)?);
    model.players = client
        .players
        .iter()
        .map(render_player)
        .collect::<Result<_, _>>()?;
    model.zones = client
        .zones
        .iter()
        .map(render_zone)
        .collect::<Result<_, _>>()?;
    model.battlefield = render_battlefield(client)?;
    model.stack = client
        .stack
        .iter()
        .map(render_stack)
        .collect::<Result<_, _>>()?;
    model.combat = client.combat.as_ref().map(render_combat).transpose()?;
    model.actions = client
        .actions
        .iter()
        .map(render_action)
        .collect::<Result<_, _>>()?;
    model.decision = client.decision.as_ref().map(render_decision).transpose()?;
    model.decision_source =
        client
            .decision_source
            .as_ref()
            .map(|source| crate::model::RenderDecisionSource {
                definition: source.definition,
                ability_ordinal: source.ability_ordinal,
                is_ability: source.is_ability,
            });
    model.terminal = client.terminal.as_ref().map(render_terminal).transpose()?;
    Ok(())
}

fn render_turn(value: &mtg::VisibleTurn) -> Result<RenderTurn, RenderError> {
    Ok(RenderTurn {
        id: value
            .turn_id
            .as_ref()
            .ok_or(RenderError::MissingTurnId)?
            .value,
        ordinal: value.ordinal,
        active_player: value.active_player.as_ref().map(|player| player.value),
        phase: enum_name(
            mtg::MagicPhase::try_from(value.phase).map_or("unknown", |phase| phase.as_str_name()),
        ),
        step: value.step.map(|step| {
            enum_name(mtg::MagicStep::try_from(step).map_or("unknown", |step| step.as_str_name()))
        }),
        step_ordinal: value.step_ordinal,
        upcoming_players: value
            .upcoming_players
            .iter()
            .map(|player| player.value)
            .collect(),
    })
}

fn render_priority(value: &mtg::VisiblePriorityContext) -> Result<RenderPriority, RenderError> {
    Ok(RenderPriority {
        grant_id: value
            .grant_id
            .as_ref()
            .ok_or(RenderError::MissingPriorityGrant)?
            .value,
        holder: value.holder.as_ref().map(|player| player.value),
        cause: enum_name(
            mtg::PriorityGrantCause::try_from(value.cause)
                .map_or("unknown", |cause| cause.as_str_name()),
        ),
        stack_size: value.stack_size,
        has_useful_actions: value.has_useful_actions,
    })
}

fn render_player(value: &mtg::VisiblePlayer) -> Result<RenderPlayer, RenderError> {
    let mana = value.mana.as_ref().ok_or(RenderError::MissingMana)?;
    Ok(RenderPlayer {
        id: value
            .player
            .as_ref()
            .ok_or(RenderError::MissingPlayer)?
            .value,
        life: value.life,
        hand_size: value.hand_size,
        library_size: value.library_size,
        mana: RenderMana {
            white: mana.white,
            blue: mana.blue,
            black: mana.black,
            red: mana.red,
            green: mana.green,
            colorless: mana.colorless,
            unlimited: mana.unlimited,
        },
    })
}

fn render_zone(value: &mtg::VisibleZone) -> Result<RenderZone, RenderError> {
    Ok(RenderZone {
        kind: enum_name(
            mtg::VisibleZoneKind::try_from(value.kind).map_or("unknown", |kind| kind.as_str_name()),
        ),
        owner: value.owner.as_ref().map(|player| player.value),
        count: value.count,
        cards: value
            .cards
            .iter()
            .map(render_card)
            .collect::<Result<_, _>>()?,
    })
}

fn render_card(value: &mtg::VisibleCard) -> Result<RenderCard, RenderError> {
    Ok(RenderCard {
        lineage: value.lineage,
        handle: value
            .handle
            .as_ref()
            .ok_or(RenderError::MissingCardHandle)?
            .value,
        definition: value
            .definition
            .as_ref()
            .ok_or(RenderError::MissingCardDefinition)?
            .value,
        owner: value.owner.as_ref().ok_or(RenderError::MissingOwner)?.value,
        printing_id: value.printing_id.clone(),
        finish: value.finish_id.clone(),
    })
}

fn render_battlefield(client: &mtg::MagicClientState) -> Result<Vec<RenderPermanent>, RenderError> {
    let details = client
        .permanent_details
        .iter()
        .filter_map(|detail| Some((detail.handle.as_ref()?.value, detail)))
        .collect::<BTreeMap<_, _>>();
    client
        .battlefield
        .iter()
        .map(|permanent| {
            let handle = permanent
                .handle
                .as_ref()
                .ok_or(RenderError::MissingPermanentHandle)?
                .value;
            let detail = details
                .get(&handle)
                .ok_or(RenderError::MissingPermanentDetail)?;
            Ok(RenderPermanent {
                ability_identity: None,
                lineage: permanent.lineage,
                handle,
                definition: match (&permanent.definition, &permanent.token_definition) {
                    (Some(definition), None) => Some(i64::from(definition.value)),
                    (None, Some(definition)) => Some(-i64::from(definition.value) - 1),
                    (None, None) if permanent.face_down => None,
                    _ => return Err(RenderError::MissingPermanentDefinition),
                },
                face_down: permanent.face_down,
                owner: permanent
                    .owner
                    .as_ref()
                    .ok_or(RenderError::MissingOwner)?
                    .value,
                controller: permanent
                    .controller
                    .as_ref()
                    .ok_or(RenderError::MissingController)?
                    .value,
                tapped: permanent.tapped,
                phased_out: detail.phased_out,
                summoning_sick: detail.summoning_sick,
                cant_be_blocked: detail.cant_be_blocked,
                blocking_restrictions: detail.blocking_restrictions.clone(),
                damage: permanent.damage,
                power: permanent.power,
                toughness: permanent.toughness,
                counters: detail
                    .counters
                    .iter()
                    .map(|counter| {
                        Ok((
                            counter
                                .kind
                                .as_ref()
                                .ok_or(RenderError::MissingCounterKind)?
                                .value,
                            counter.amount,
                        ))
                    })
                    .collect::<Result<_, RenderError>>()?,
                attachments: detail
                    .attachments
                    .iter()
                    .map(|handle| handle.value)
                    .collect(),
                rules_text: detail
                    .rules_text
                    .iter()
                    .map(render_rules_text_block)
                    .collect::<Result<_, _>>()?,
                rules_text_complete: detail.rules_text_complete,
                colors: permanent.colors.clone(),
                printing_id: permanent.printing_id.clone(),
                finish: permanent.finish_id.clone(),
            })
        })
        .collect()
}

fn render_rules_text_block(
    value: &mtg::VisibleRulesTextBlock,
) -> Result<RenderRulesTextBlock, RenderError> {
    let provenance = mtg::VisibleRulesTextProvenance::try_from(value.provenance)
        .map_err(|_| RenderError::InvalidRulesTextProvenance)?;
    if provenance == mtg::VisibleRulesTextProvenance::Unspecified {
        return Err(RenderError::InvalidRulesTextProvenance);
    }
    Ok(RenderRulesTextBlock {
        tokens: value
            .tokens
            .iter()
            .map(|token| {
                let kind = mtg::VisibleRulesTextTokenKind::try_from(token.kind)
                    .map_err(|_| RenderError::InvalidRulesTextTokenKind)?;
                if kind == mtg::VisibleRulesTextTokenKind::Unspecified {
                    return Err(RenderError::InvalidRulesTextTokenKind);
                }
                Ok(RenderRulesTextToken {
                    kind: kind
                        .as_str_name()
                        .strip_prefix("VISIBLE_RULES_TEXT_TOKEN_KIND_")
                        .unwrap_or("UNKNOWN")
                        .to_ascii_lowercase(),
                    text: token.text.clone(),
                })
            })
            .collect::<Result<_, _>>()?,
        provenance: provenance
            .as_str_name()
            .strip_prefix("VISIBLE_RULES_TEXT_PROVENANCE_")
            .unwrap_or("UNKNOWN")
            .to_ascii_lowercase(),
        ability: value.ability.as_ref().map(|ability| ability.value),
    })
}

fn render_stack(value: &mtg::VisibleStackObject) -> Result<RenderStackObject, RenderError> {
    Ok(RenderStackObject {
        split_face_index: value.split_face_index,
        entered_at: value.entered_at,
        object_kind: value
            .object_kind
            .map(|value| {
                mtg::StackObjectKind::try_from(value)
                    .ok()
                    .filter(|kind| *kind != mtg::StackObjectKind::StackObjectUnspecified)
                    .map(|kind| kind.as_str_name().to_ascii_lowercase())
                    .ok_or(RenderError::InvalidStackObjectKind)
            })
            .transpose()?,
        source: value.source.as_ref().map(|source| source.value),
        source_definition: value
            .source_definition
            .as_ref()
            .map(|definition| definition.value),
        lineage: value.lineage,
        handle: value
            .handle
            .as_ref()
            .ok_or(RenderError::MissingStackHandle)?
            .value,
        owner: value.owner.as_ref().ok_or(RenderError::MissingOwner)?.value,
        controller: value
            .controller
            .as_ref()
            .ok_or(RenderError::MissingStackController)?
            .value,
        definition: value.definition.as_ref().map(|definition| definition.value),
        face_down: value.face_down,
        targets: value
            .targets
            .iter()
            .map(render_target)
            .collect::<Result<_, _>>()?,
        rules_text: value
            .rules_text
            .iter()
            .map(render_rules_text_block)
            .collect::<Result<_, _>>()?,
        rules_text_complete: value.rules_text_complete,
        colors: value.colors.clone(),
        printing_id: value.printing_id.clone(),
        finish: value.finish_id.clone(),
    })
}

fn render_target(value: &mtg::ViewerTarget) -> Result<RenderTarget, RenderError> {
    use mtg::viewer_target::Kind;
    match value.kind.as_ref().ok_or(RenderError::MissingTargetKind)? {
        Kind::Player(player) => Ok(RenderTarget {
            kind: "player".to_owned(),
            value: u64::from(player.value),
        }),
        Kind::Object(handle) => Ok(RenderTarget {
            kind: "object".to_owned(),
            value: handle.value,
        }),
        Kind::Team(team) => Ok(RenderTarget {
            kind: "team".to_owned(),
            value: u64::from(team.value),
        }),
    }
}

fn render_attack_defender(value: &mtg::AttackDefender) -> Result<RenderTarget, RenderError> {
    use mtg::attack_defender::Kind;
    match value.kind.as_ref().ok_or(RenderError::MissingTargetKind)? {
        Kind::Player(player) => Ok(RenderTarget {
            kind: "player".to_owned(),
            value: u64::from(player.value),
        }),
        Kind::Planeswalker(handle) | Kind::Battle(handle) => Ok(RenderTarget {
            kind: "object".to_owned(),
            value: handle.value,
        }),
    }
}

fn render_combat(value: &mtg::VisibleCombat) -> Result<RenderCombat, RenderError> {
    Ok(RenderCombat {
        id: value
            .combat_id
            .as_ref()
            .ok_or(RenderError::MissingCombatId)?
            .value,
        stage: enum_name(
            mtg::VisibleCombatStage::try_from(value.stage)
                .map_or("unknown", |stage| stage.as_str_name()),
        ),
        defenders: value.defenders.iter().map(|player| player.value).collect(),
        attackers: value
            .attackers
            .iter()
            .map(|attacker| {
                Ok((
                    attacker
                        .attacker
                        .as_ref()
                        .ok_or(RenderError::MissingAttacker)?
                        .value,
                    attacker
                        .defender
                        .as_ref()
                        .ok_or(RenderError::MissingDefender)?
                        .value,
                    attacker.band.as_ref().map(|band| band.value),
                ))
            })
            .collect::<Result<_, RenderError>>()?,
        blockers: value
            .blockers
            .iter()
            .map(|blocker| {
                Ok((
                    blocker
                        .blocker
                        .as_ref()
                        .ok_or(RenderError::MissingBlocker)?
                        .value,
                    blocker
                        .attackers
                        .iter()
                        .map(|handle| handle.value)
                        .collect(),
                ))
            })
            .collect::<Result<_, RenderError>>()?,
    })
}

fn render_action(value: &mtg::ActionOffer) -> Result<RenderAction, RenderError> {
    Ok(RenderAction {
        damage_defaults: value
            .damage_defaults
            .iter()
            .map(|default| {
                Ok(crate::model::RenderDamageDefault {
                    recipient: render_target(
                        default
                            .recipient
                            .as_ref()
                            .ok_or(RenderError::MissingTargetKind)?,
                    )?,
                    amount: default.amount,
                })
            })
            .collect::<Result<_, RenderError>>()?,
        id: value
            .offer_id
            .as_ref()
            .ok_or(RenderError::MissingOfferId)?
            .value,
        kind: enum_name(
            mtg::VisibleActionKind::try_from(value.kind)
                .map_or("unknown", |kind| kind.as_str_name()),
        ),
        source: value.source.as_ref().map(|handle| handle.value),
        mana_kind: value.mana_kind.map(mana_kind_name),
        effect_handle: value.effect_handle,
        ability_ordinal: value.ability_ordinal,
        preview: value.preview.as_ref().map(render_preview).transpose()?,
        label: value.label.clone(),
        object_candidates: value
            .object_candidates
            .iter()
            .map(|handle| handle.value)
            .collect(),
        player_candidates: value
            .player_candidates
            .iter()
            .map(|player| player.value)
            .collect(),
        banding_candidates: value
            .banding_candidates
            .iter()
            .map(|handle| handle.value)
            .collect(),
        auto_payment_sources: value
            .auto_payment_sources
            .iter()
            .map(|handle| handle.value)
            .collect(),
        priority_grant_id: value
            .priority_grant_id
            .as_ref()
            .ok_or(RenderError::MissingPriorityGrant)?
            .value,
        expiry_revision: value
            .expiry_revision
            .as_ref()
            .ok_or(RenderError::MissingOfferRevision)?
            .value,
    })
}

#[derive(Default)]
struct RenderDecisionBody {
    variables: Vec<RenderVariableRange>,
    modes: Vec<u32>,
    mode_labels: std::collections::BTreeMap<u32, String>,
    mode_minimum: Option<u32>,
    mode_allow_repetition: Option<bool>,
    mode_maximum: Option<u32>,
    groups: Vec<RenderTargetGroup>,
    object_candidates: Vec<u64>,
    value_candidates: Vec<crate::model::RenderValueCandidate>,
    tap_state_target: Option<u64>,
    basic_land_types: Vec<i32>,
    text_word: Option<RenderTextWordDecision>,
    mana_abilities: Vec<RenderPaymentSource>,
    damage_interceptions: Vec<crate::RenderDamageInterception>,
    replacements: Vec<crate::RenderReplacement>,
    object_group: Option<crate::RenderObjectGroup>,
    proliferate: Option<crate::RenderProliferate>,
    venture: Vec<crate::model::RenderVentureOption>,
    component_candidates: Vec<crate::RenderComponentCandidate>,
    trigger_order: Vec<crate::RenderTriggerOrderCandidate>,
    discard_placement: Vec<u64>,
    payment: Option<RenderPayment>,
}

pub(crate) fn render_decision(value: &mtg::TypedDecision) -> Result<RenderDecision, RenderError> {
    let body = render_decision_body(
        value
            .request
            .as_ref()
            .ok_or(RenderError::MissingDecisionRequest)?,
    )?;
    Ok(RenderDecision {
        id: value
            .decision
            .as_ref()
            .ok_or(RenderError::MissingDecisionId)?
            .value,
        revision: value.decision_revision,
        subject: value
            .subject
            .as_ref()
            .ok_or(RenderError::MissingSubject)?
            .value,
        authority: value
            .authority
            .as_ref()
            .ok_or(RenderError::MissingAuthority)?
            .value,
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        variables: body.variables,
        modes: body.modes,
        mode_labels: body.mode_labels,
        mode_minimum: body.mode_minimum,
        mode_allow_repetition: body.mode_allow_repetition,
        mode_maximum: body.mode_maximum,
        groups: body.groups,
        object_candidates: body.object_candidates,
        value_candidates: body.value_candidates,
        tap_state_target: body.tap_state_target,
        basic_land_types: body.basic_land_types,
        text_word: body.text_word,
        mana_abilities: body.mana_abilities,
        damage_interceptions: body.damage_interceptions,
        replacements: body.replacements,
        object_group: body.object_group,
        proliferate: body.proliferate,
        venture: body.venture,
        component_candidates: body.component_candidates,
        trigger_order: body.trigger_order,
        discard_placement: body.discard_placement,
        payment: body.payment,
    })
}

fn render_decision_body(
    request: &mtg::typed_decision::Request,
) -> Result<RenderDecisionBody, RenderError> {
    let mut body = RenderDecisionBody::default();
    match request {
        mtg::typed_decision::Request::Targets(targets) => {
            body.groups = targets
                .groups
                .iter()
                .map(render_target_group)
                .collect::<Result<_, _>>()?;
        }
        mtg::typed_decision::Request::ManaPayment(payment) => {
            body.payment = Some(render_payment(payment)?);
        }
        mtg::typed_decision::Request::Variables(request) => {
            body.variables = render_variable_ranges(request)?;
        }
        mtg::typed_decision::Request::ValueChoice(request) => {
            for (candidate, label) in request.candidates.iter().zip(&request.labels) {
                let (domain, value) = crate::decision_value::domain_value(*candidate)
                    .ok_or(RenderError::MissingDecisionRequest)?;
                body.value_candidates
                    .push(crate::model::RenderValueCandidate {
                        domain: domain.to_owned(),
                        value,
                        label: label.clone(),
                    });
            }
        }
        mtg::typed_decision::Request::ObjectChoice(request) => {
            body.object_candidates = request
                .candidates
                .iter()
                .map(|candidate| candidate.value)
                .collect();
        }
        mtg::typed_decision::Request::Modes(request) => {
            body.modes.clone_from(&request.modes);
            body.mode_labels = request
                .labels
                .iter()
                .map(|label| (label.mode, label.label.clone()))
                .collect();
            body.mode_minimum = Some(request.minimum);
            body.mode_allow_repetition = request.allow_repetition.then_some(true);
            body.mode_maximum = Some(request.maximum);
        }
        mtg::typed_decision::Request::TapState(request) => {
            body.tap_state_target = Some(
                request
                    .target
                    .as_ref()
                    .ok_or(RenderError::MissingDecisionRequest)?
                    .value,
            );
        }
        mtg::typed_decision::Request::BasicLandType(request) => {
            body.basic_land_types.clone_from(&request.options);
        }
        mtg::typed_decision::Request::TextWordSubstitution(request) => {
            body.text_word = Some(RenderTextWordDecision {
                target: request
                    .target
                    .as_ref()
                    .ok_or(RenderError::MissingDecisionRequest)?
                    .value,
                domain: request.domain,
                basic_land_types: request.basic_land_type_options.clone(),
                colors: request.color_options.clone(),
            });
        }
        mtg::typed_decision::Request::ManaAbility(request) => {
            body.mana_abilities = request
                .sources
                .iter()
                .map(render_mana_source)
                .collect::<Result<_, _>>()?;
        }
        mtg::typed_decision::Request::DamageInterception(request) => {
            body.damage_interceptions = render_damage_interceptions(request);
        }
        mtg::typed_decision::Request::Replacement(request) => {
            body.replacements = render_replacements(request);
        }
        mtg::typed_decision::Request::ObjectGroup(request) => {
            body.object_group = Some(render_object_group(request));
        }
        mtg::typed_decision::Request::Venture(request) => {
            body.venture = request
                .options
                .iter()
                .map(|option| {
                    match option
                        .kind
                        .as_ref()
                        .ok_or(RenderError::MissingDecisionRequest)?
                    {
                        mtg::venture_option::Kind::Dungeon(card) => {
                            Ok(crate::model::RenderVentureOption::Dungeon(card.value))
                        }
                        mtg::venture_option::Kind::Room(room) => u16::try_from(*room)
                            .map(crate::model::RenderVentureOption::Room)
                            .map_err(|_| RenderError::MissingDecisionRequest),
                    }
                })
                .collect::<Result<_, _>>()?;
        }
        mtg::typed_decision::Request::Proliferate(request) => {
            body.proliferate = Some(crate::RenderProliferate {
                permanents: request
                    .permanents
                    .iter()
                    .map(|handle| handle.value)
                    .collect(),
                players: request.players.iter().map(|player| player.value).collect(),
            });
        }
        mtg::typed_decision::Request::TriggerOrder(request) => {
            body.trigger_order = request
                .candidates
                .iter()
                .map(|candidate| {
                    Ok(crate::RenderTriggerOrderCandidate {
                        option_id: candidate.option_id,
                        source: candidate.source.as_ref().map(|source| source.value),
                        ability: candidate.ability.as_ref().map(|ability| ability.value),
                        rules_text: candidate
                            .rules_text
                            .iter()
                            .map(render_rules_text_block)
                            .collect::<Result<_, _>>()?,
                        rules_text_complete: candidate.rules_text_complete,
                    })
                })
                .collect::<Result<_, RenderError>>()?;
        }
        mtg::typed_decision::Request::Component(request) => {
            body.component_candidates = request
                .candidates
                .iter()
                .map(|candidate| {
                    Ok(crate::RenderComponentCandidate {
                        component: match (&candidate.component, candidate.choice_id) {
                            (Some(component), 0) => component.value,
                            (None, choice) if choice != 0 => choice,
                            _ => return Err(RenderError::MissingDecisionRequest),
                        },
                        definition: candidate
                            .definition
                            .as_ref()
                            .ok_or(RenderError::MissingDecisionRequest)?
                            .value,
                    })
                })
                .collect::<Result<_, _>>()?;
        }
        mtg::typed_decision::Request::DiscardPlacement(request) => {
            body.discard_placement = request.cards.iter().map(|card| card.value).collect();
        }
    }
    Ok(body)
}

fn render_variable_ranges(
    request: &mtg::VariableSelectionRequest,
) -> Result<Vec<RenderVariableRange>, RenderError> {
    request
        .variables
        .iter()
        .map(|variable| {
            Ok(RenderVariableRange {
                variable: variable
                    .variable
                    .as_ref()
                    .ok_or(RenderError::MissingDecisionRequest)?
                    .value,
                minimum: variable.minimum,
                maximum: variable.maximum,
                allowed_values: variable.allowed_values.clone(),
            })
        })
        .collect()
}

fn render_damage_interceptions(
    value: &mtg::DamageInterceptionSelectionRequest,
) -> Vec<crate::RenderDamageInterception> {
    value
        .options
        .iter()
        .map(|option| crate::RenderDamageInterception {
            id: option.option_id,
            kind: mtg::DamageInterceptionKind::try_from(option.kind)
                .map_or("unknown", |kind| kind.as_str_name())
                .strip_prefix("DAMAGE_INTERCEPTION_KIND_")
                .unwrap_or("unknown")
                .to_ascii_lowercase(),
            source: option.source.as_ref().map(|source| source.value),
        })
        .collect()
}

fn render_replacements(value: &mtg::ReplacementSelectionRequest) -> Vec<crate::RenderReplacement> {
    value
        .options
        .iter()
        .map(|option| crate::RenderReplacement {
            id: option.option_id,
            kind: mtg::ReplacementChoiceKind::try_from(option.kind)
                .map_or("unknown", |kind| kind.as_str_name())
                .strip_prefix("REPLACEMENT_CHOICE_KIND_")
                .unwrap_or("unknown")
                .to_ascii_lowercase(),
            source: option.source.as_ref().map(|source| source.value),
        })
        .collect()
}

fn render_object_group(value: &mtg::ObjectGroupSelectionRequest) -> crate::RenderObjectGroup {
    crate::RenderObjectGroup {
        kind: mtg::ObjectGroupChoiceKind::try_from(value.kind)
            .map_or("unknown", |kind| kind.as_str_name())
            .strip_prefix("OBJECT_GROUP_CHOICE_KIND_")
            .unwrap_or("unknown")
            .to_ascii_lowercase(),
        minimum: value.minimum,
        maximum: value.maximum,
        ordered: value.ordered,
        mulligan_again_available: value.mulligan_again_available,
        candidates: value
            .candidates
            .iter()
            .map(|candidate| candidate.value)
            .collect(),
        prior_selections: value
            .prior_selections
            .iter()
            .map(|selection| crate::RenderObjectGroupSelection {
                player: selection.player.as_ref().map_or(0, |player| player.value),
                objects: selection
                    .objects
                    .iter()
                    .map(|object| object.value)
                    .collect(),
            })
            .collect(),
    }
}

fn render_target_group(value: &mtg::TargetGroupRequest) -> Result<RenderTargetGroup, RenderError> {
    Ok(RenderTargetGroup {
        id: value
            .group_id
            .as_ref()
            .ok_or(RenderError::MissingTargetGroupId)?
            .value,
        occurrence_id: value
            .occurrence_id
            .as_ref()
            .ok_or(RenderError::MissingTargetOccurrenceId)?
            .value,
        minimum: value.minimum,
        maximum: value.maximum,
        ordered: value.ordered,
        allow_repeated: value.allow_repeated,
        candidates: value
            .candidates
            .iter()
            .map(render_target)
            .collect::<Result<_, _>>()?,
        prompt: value.prompt.clone(),
    })
}

fn render_payment(value: &mtg::ManaPaymentRequest) -> Result<RenderPayment, RenderError> {
    Ok(RenderPayment {
        assist_players: value.assist_players.iter().map(|p| p.value).collect(),
        assist_maximum: value.assist_maximum,
        phyrexian_life_available: value.phyrexian_life_available,
        kicker_available: value.kicker_available,
        second_kicker_available: value.second_kicker_available,
        replicate_available: value.replicate_available.clone(),
        bargain_available: value.bargain_available,
        teamwork_available: value.teamwork_available,
        buyback_available: value.buyback_available,
        remaining: value
            .remaining
            .iter()
            .map(|requirement| {
                decode_mana_requirement_kind(requirement.kind)
                    .map(|kind| (kind, requirement.amount))
            })
            .collect::<Result<_, _>>()?,
        sources: value
            .sources
            .iter()
            .map(render_mana_source)
            .collect::<Result<_, RenderError>>()?,
        sacrifices: value
            .sacrifices
            .iter()
            .map(|offer| {
                Ok(crate::model::RenderSacrificeOffer {
                    offer_id: offer
                        .offer_id
                        .as_ref()
                        .ok_or(RenderError::MissingPaymentOfferId)?
                        .value,
                    object: offer
                        .object
                        .as_ref()
                        .ok_or(RenderError::MissingPaymentSource)?
                        .value,
                    label: offer.label.clone(),
                })
            })
            .collect::<Result<_, RenderError>>()?,
        auto_pay_available: value.auto_pay_available,
        suggested_sources: value
            .suggested_sources
            .iter()
            .map(|handle| handle.value)
            .collect(),
        floating: value
            .floating
            .iter()
            .map(|offer| {
                Ok(crate::model::RenderFloatingMana {
                    offer_id: offer
                        .offer_id
                        .as_ref()
                        .ok_or(RenderError::MissingPaymentOfferId)?
                        .value,
                    unit: offer.unit,
                    mana_kind: mana_kind_name(offer.mana_kind),
                    snow: offer.snow,
                    restriction: offer.restriction.clone(),
                    source: offer.source.as_ref().map(|value| value.value),
                })
            })
            .collect::<Result<_, RenderError>>()?,
    })
}

fn render_mana_source(source: &mtg::ManaSourceOffer) -> Result<RenderPaymentSource, RenderError> {
    Ok(RenderPaymentSource {
        offer_id: source
            .offer_id
            .as_ref()
            .ok_or(RenderError::MissingPaymentOfferId)?
            .value,
        source: source.source.as_ref().map(|value| value.value),
        sacrifice: source.sacrifice.as_ref().map(|value| value.value),
        effect_handle: source.effect_handle,
        mana_kind: source.mana_kind.map(mana_kind_name),
        ability: source.ability.clone(),
        output: source.output.clone(),
        restriction: source.restriction.clone(),
        cost: source.cost.clone(),
        counter_payment_limit: source.counter_payment_limit,
        counter_payment_base: source
            .counter_payment_limit
            .map(|_| source.counter_payment_base),
    })
}

fn decode_mana_requirement_kind(value: i32) -> Result<u32, RenderError> {
    match mtg::ManaRequirementKind::try_from(value)
        .map_err(|_| RenderError::UnknownManaRequirementKind)?
    {
        mtg::ManaRequirementKind::Generic => Ok(0),
        mtg::ManaRequirementKind::White => Ok(1),
        mtg::ManaRequirementKind::Blue => Ok(2),
        mtg::ManaRequirementKind::Black => Ok(3),
        mtg::ManaRequirementKind::Red => Ok(4),
        mtg::ManaRequirementKind::Green => Ok(5),
        mtg::ManaRequirementKind::Colorless => Ok(6),
        mtg::ManaRequirementKind::Snow => Ok(7),
        mtg::ManaRequirementKind::HybridWhiteBlue => Ok(8),
        mtg::ManaRequirementKind::HybridWhiteBlack => Ok(9),
        mtg::ManaRequirementKind::HybridWhiteRed => Ok(10),
        mtg::ManaRequirementKind::HybridWhiteGreen => Ok(11),
        mtg::ManaRequirementKind::HybridBlueBlack => Ok(12),
        mtg::ManaRequirementKind::HybridBlueRed => Ok(13),
        mtg::ManaRequirementKind::HybridBlueGreen => Ok(14),
        mtg::ManaRequirementKind::HybridBlackRed => Ok(15),
        mtg::ManaRequirementKind::HybridBlackGreen => Ok(16),
        mtg::ManaRequirementKind::HybridRedGreen => Ok(17),
        mtg::ManaRequirementKind::Unspecified => Err(RenderError::MissingManaRequirementKind),
    }
}

fn render_terminal(value: &mtg::VisibleTerminal) -> Result<RenderTerminal, RenderError> {
    let reason = mtg::MagicEndReason::try_from(value.reason)
        .map_err(|_| RenderError::UnknownTerminalReason)?
        .as_str_name();
    Ok(RenderTerminal {
        winners: value.winners.iter().map(|player| player.value).collect(),
        reason: enum_name(reason),
    })
}

fn enum_name(value: &str) -> String {
    value
        .split_once('_')
        .map_or(value, |(_, suffix)| suffix)
        .to_ascii_lowercase()
}

fn mana_kind_name(value: i32) -> String {
    mtg::ManaKind::try_from(value)
        .map_or("unknown", |kind| kind.as_str_name())
        .strip_prefix("MANA_KIND_")
        .unwrap_or("unknown")
        .to_ascii_lowercase()
}

fn render_preview(
    value: &mtg::ActionPreview,
) -> Result<crate::model::RenderActionPreview, RenderError> {
    use crate::model::{
        RenderActionPreview, RenderAttackDemand, RenderAttackLimit, RenderAttackOption,
        RenderBlockGroup, RenderBlockOption,
    };
    Ok(RenderActionPreview {
        variables: render_variable_ranges(&mtg::VariableSelectionRequest {
            variables: value.variables.clone(),
        })?,
        targets: value
            .targets
            .iter()
            .map(render_target_group)
            .collect::<Result<_, _>>()?,
        attacks: value
            .attacks
            .iter()
            .map(|a| RenderAttackOption {
                attacker: a.attacker,
                defender: a.defender,
                required: a.required,
                blockers: a.blockers.clone(),
                requirement_count: a.requirement_count,
                other_requirement_count: a.other_requirement_count,
            })
            .collect(),
        attack_limits: value
            .attack_limits
            .iter()
            .map(|limit| {
                Ok(RenderAttackLimit {
                    defender: limit
                        .defender
                        .as_ref()
                        .map(render_attack_defender)
                        .transpose()?,
                    most: limit.most,
                })
            })
            .collect::<Result<_, RenderError>>()?,
        block_limit: value.block_limit,
        attack_requirement_count: value.attack_requirement_count,
        attack_demands: value
            .attack_demands
            .iter()
            .map(|demand| RenderAttackDemand {
                defender: demand.defender.as_ref().map(|player| player.value),
                count: demand.count,
            })
            .collect(),
        blocks: value
            .blocks
            .iter()
            .map(|b| RenderBlockOption {
                blocker: b.blocker,
                capacity: b.capacity,
                required_count: b.required_count,
                groups: b
                    .groups
                    .iter()
                    .map(|g| RenderBlockGroup {
                        attacker: g.attacker,
                        members: g.members.clone(),
                        requirement_count: g.requirement_count,
                    })
                    .collect(),
            })
            .collect(),
    })
}
