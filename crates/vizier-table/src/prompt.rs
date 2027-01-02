#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! Builds the wire prompt for each kind of open decision and action offer.

use std::collections::BTreeMap;

use magic_table_proto::{
    ActionCode, ActionOption, AttackTargetOption, AttackTargetRef, AttackerSpec, BlockerSpec,
    CandidateSemantic, CastMethodTag, ChoiceId, DecisionPrompt, DecisionPurpose, InteractionId,
    ObjHandle, ObjectOption, OrderConvention, OrderItem, PromptSlotKind, PromptSpec, SeatId,
    SelectionConstraint, TargetOption, TargetRef, TargetSlotSpec, ZoneKind,
};
use vizier_core::{DecisionId, ObjectId, PlayerId, StateRevision};
use vizier_magic::state::DefenderRef;
use vizier_magic::{
    AbilityActivation, ActionOffer, AttackerDefender, MagicCommand, MagicEngine, MagicView,
    ManaAbilityActivation, ManaPaymentChoice, ObjectGroupChoiceKind, Target, TargetSelection,
    VariableSelection, ViewerProjection, VisibleActionKind, VisibleDefender,
    VisibleManaPaymentDecision, VisibleTarget,
};

use crate::cards::card_ref;
use crate::handles::{ViewerStreamState, player_to_seat, seat_to_player};

/// An engine decision and the revision it belongs to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DecisionRef {
    pub id: DecisionId,
    pub revision: StateRevision,
}

/// The open prompt with the commands behind its choices.
#[derive(Clone, Debug)]
pub(crate) struct ActivePromptMapping {
    pub prompt: DecisionPrompt,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub cancel_command: Option<MagicCommand>,
    pub kind: MappingKind,
}

#[derive(Clone, Debug)]
pub(crate) enum MappingKind {
    Discrete(BTreeMap<ChoiceId, MagicCommand>),
    Targets {
        decision: DecisionRef,
        slots: Vec<TargetSlotMapping>,
    },
    Objects {
        decision: DecisionRef,
        by_choice: BTreeMap<ChoiceId, ObjectId>,
        min: usize,
        max: usize,
        mode: ObjectSelectionMode,
    },
    PayMana {
        decision: DecisionRef,
        auto_pay_available: bool,
    },
    Attackers {
        handle_to_obj: BTreeMap<ObjHandle, ObjectId>,
        default_defender: PlayerId,
    },
    Blockers {
        handle_to_obj: BTreeMap<ObjHandle, ObjectId>,
    },
    TriggerOrder {
        decision: DecisionRef,
        by_choice: BTreeMap<ChoiceId, u32>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ObjectSelectionMode {
    Group,
    SingleChoice { sentinel: Option<ObjectId> },
}

#[derive(Clone, Debug)]
pub(crate) struct TargetSlotMapping {
    pub group_id: u32,
    pub division_total: Option<i64>,
    pub by_choice: BTreeMap<ChoiceId, Target>,
    pub min: usize,
    pub max: usize,
}

/// Returns true iff `engine` currently has a suspendable in-flight CR 601.2
/// announcement or decision owned by `actor_seat`.
pub(crate) fn is_in_flight_announcement(engine: &MagicEngine, actor_seat: SeatId) -> bool {
    if engine.pending_command_id().is_none() {
        return false;
    }
    let Some(open) = engine.open_decision() else {
        return false;
    };
    match open {
        vizier_magic::OpenDecision::Payment(d) => player_to_seat(d.authority) == actor_seat,
        vizier_magic::OpenDecision::Targets(d) => player_to_seat(d.authority) == actor_seat,
        vizier_magic::OpenDecision::Modes(d) => player_to_seat(d.authority) == actor_seat,
        vizier_magic::OpenDecision::Variables(d) => player_to_seat(d.authority) == actor_seat,
        vizier_magic::OpenDecision::Value(_)
        | vizier_magic::OpenDecision::ObjectChoice(_)
        | vizier_magic::OpenDecision::ObjectGroup(_)
        | vizier_magic::OpenDecision::TapState(_)
        | vizier_magic::OpenDecision::BasicLandType(_)
        | vizier_magic::OpenDecision::TextWord(_)
        | vizier_magic::OpenDecision::ManaAbility(_)
        | vizier_magic::OpenDecision::DamageOrder(_)
        | vizier_magic::OpenDecision::Replacement(_)
        | vizier_magic::OpenDecision::Proliferate(_)
        | vizier_magic::OpenDecision::Venture(_)
        | vizier_magic::OpenDecision::Component(_)
        | vizier_magic::OpenDecision::DiscardPlacement(_)
        | vizier_magic::OpenDecision::TriggerOrder(_) => false,
    }
}

/// Finds the currently acting seat and constructs its `ActivePromptMapping`.
pub(crate) fn build_active_prompt(
    engine: &MagicEngine,
    num_seats: u8,
    viewer_states: &mut [ViewerStreamState],
    decision_seq: &mut u64,
) -> Option<ActivePromptMapping> {
    for seat_idx in 0..num_seats {
        let pid = seat_to_player(SeatId(seat_idx));
        let mut proj = ViewerProjection::new(pid, 1);
        let view = engine.project_with(&mut proj);
        if view.terminal.is_some() {
            return None;
        }
        if has_open_decision(&view) || !view.actions.is_empty() {
            let next_seq = decision_seq.saturating_add(1);
            let vs = &mut viewer_states[usize::from(seat_idx)];
            if let Some(mapping) = build_prompt_for_view(engine, &view, &proj, vs, next_seq) {
                *decision_seq = next_seq;
                return Some(mapping);
            }
        }
    }
    None
}

fn has_open_decision(view: &MagicView) -> bool {
    view.payment.is_some()
        || view.decision.is_some()
        || view.mode.is_some()
        || view.variable.is_some()
        || view.object_choice.is_some()
        || view.object_group.is_some()
        || view.trigger_order.is_some()
        || view.value_choice.is_some()
        || view.tap_state.is_some()
        || view.basic_land_type.is_some()
        || view.text_word.is_some()
        || view.mana_ability.is_some()
        || view.damage_order.is_some()
        || view.replacement.is_some()
        || view.venture.is_some()
        || view.proliferate.is_some()
        || view.component.is_some()
        || view.discard_placement.is_some()
}

fn wire_handle(
    engine: &MagicEngine,
    proj: &ViewerProjection,
    viz_handle: u64,
    vs: &mut ViewerStreamState,
) -> Option<(ObjectId, ObjHandle)> {
    let oid = proj.resolve(viz_handle)?;
    let (z, owner) = object_zone_owner(engine, oid);
    let key = vs.key_for(oid, z, owner);
    Some((oid, vs.handle_for(key)))
}

fn object_zone_owner(engine: &MagicEngine, oid: ObjectId) -> (ZoneKind, SeatId) {
    let owner = engine.object_owner(oid).map_or(SeatId(0), player_to_seat);
    let Some(obj) = engine.state().active_object(oid) else {
        return (ZoneKind::Battlefield, owner);
    };
    let (z, _) = crate::events::zone_for_location(engine, obj.location);
    (z, owner)
}

fn card_ref_for_viz_handle(
    engine: &MagicEngine,
    view: &MagicView,
    viz_handle: u64,
) -> Option<magic_table_proto::CardRef> {
    for p in &view.players {
        if let Some(c) = p.hand.iter().find(|c| c.handle == viz_handle) {
            return Some(card_ref(engine.card_pack(), c.definition));
        }
    }
    if let Some(perm) = view.battlefield.iter().find(|b| b.handle == viz_handle) {
        return match perm.definition {
            vizier_magic::VisiblePermanentDefinition::Card(def) => {
                Some(card_ref(engine.card_pack(), def))
            }
            vizier_magic::VisiblePermanentDefinition::Token(_)
            | vizier_magic::VisiblePermanentDefinition::FaceDown => None,
        };
    }
    if let Some(st) = view.stack.iter().find(|s| s.handle == viz_handle) {
        return st
            .definition
            .or(st.source_definition)
            .map(|def| card_ref(engine.card_pack(), def));
    }
    None
}

fn build_prompt_for_view(
    engine: &MagicEngine,
    view: &MagicView,
    proj: &ViewerProjection,
    vs: &mut ViewerStreamState,
    decision_seq: u64,
) -> Option<ActivePromptMapping> {
    if let Some(pay) = &view.payment {
        return Some(build_payment_prompt(pay, decision_seq));
    }
    if let Some(td) = &view.decision {
        return Some(build_target_prompt(engine, td, proj, vs, decision_seq));
    }
    if let Some(og) = &view.object_group {
        return Some(build_object_group_prompt(
            engine,
            view,
            og,
            proj,
            vs,
            decision_seq,
        ));
    }
    if let Some(oc) = &view.object_choice {
        return Some(build_object_choice_prompt(
            engine,
            view,
            oc,
            proj,
            vs,
            decision_seq,
        ));
    }
    if let Some(to) = &view.trigger_order {
        return Some(build_trigger_order_prompt(to, decision_seq));
    }
    if let Some(md) = &view.mode {
        return Some(build_mode_prompt(md, decision_seq));
    }
    if let Some(vd) = &view.variable {
        return Some(build_variable_prompt(vd, decision_seq));
    }
    if let Some(val) = &view.value_choice {
        return Some(build_value_prompt(val, decision_seq));
    }
    if let Some(other) = build_other_open_prompt(view, proj, decision_seq) {
        return Some(other);
    }
    build_action_offers_prompt(engine, view, proj, vs, decision_seq)
}

fn build_payment_prompt(
    pay: &VisibleManaPaymentDecision,
    decision_seq: u64,
) -> ActivePromptMapping {
    let cancel_cmd = pay.cancelable.then_some(MagicCommand::ChoosePayment {
        decision_id: pay.id,
        decision_revision: pay.revision,
        choice: ManaPaymentChoice::Cancel,
    });
    let prompt = DecisionPrompt {
        decision_seq,
        interaction_id: InteractionId(format!("vz-pay-d{decision_seq}-id{}", pay.id.0)),
        affected_seat: player_to_seat(pay.subject),
        controller_seat: player_to_seat(pay.authority),
        slot_kind: PromptSlotKind::Normal,
        purpose: DecisionPurpose::PayManaCost,
        source_handle: None,
        source_card: None,
        can_cancel: pay.cancelable,
        cancel_only: false,
        spec: PromptSpec::PayMana {
            cost_remaining: pay.prompt.clone(),
            suggested_plan: None,
            sources: Vec::new(),
            pool_units: Vec::new(),
            pip_options: Vec::new(),
            can_confirm_auto: pay.auto_pay_available,
        },
        extensions: BTreeMap::new(),
    };
    ActivePromptMapping {
        prompt,
        subject: pay.subject,
        authority: pay.authority,
        cancel_command: cancel_cmd,
        kind: MappingKind::PayMana {
            decision: DecisionRef {
                id: pay.id,
                revision: pay.revision,
            },
            auto_pay_available: pay.auto_pay_available,
        },
    }
}

fn build_target_prompt(
    engine: &MagicEngine,
    td: &vizier_magic::VisibleTargetDecision,
    proj: &ViewerProjection,
    vs: &mut ViewerStreamState,
    decision_seq: u64,
) -> ActivePromptMapping {
    let mut wire_slots = Vec::with_capacity(td.groups.len());
    let mut slot_mappings = Vec::with_capacity(td.groups.len());
    for (gidx, grp) in td.groups.iter().enumerate() {
        let mut cands = Vec::new();
        let mut by_choice = BTreeMap::new();
        for (cidx, &vt) in grp.candidates.iter().enumerate() {
            let (eng_t, wire_t) = match vt {
                VisibleTarget::Player(p) => (
                    Target::Player(p),
                    TargetRef::Player {
                        seat: player_to_seat(p),
                    },
                ),
                VisibleTarget::Handle(vh) => {
                    let Some((oid, h)) = wire_handle(engine, proj, vh, vs) else {
                        continue;
                    };
                    (Target::Object(oid), TargetRef::Object { handle: h })
                }
                VisibleTarget::Team(_) => continue,
            };
            let cid = ChoiceId(format!("t{gidx}_{cidx}"));
            by_choice.insert(cid.clone(), eng_t);
            cands.push(TargetOption {
                choice_id: cid,
                target: wire_t,
            });
        }
        let min = grp.minimum.min(u32::try_from(cands.len()).unwrap_or(0));
        let max = grp
            .maximum
            .max(min)
            .min(u32::try_from(cands.len()).unwrap_or(0));
        wire_slots.push(TargetSlotSpec {
            slot_id: u16::try_from(gidx).unwrap_or(0),
            intent: None,
            min,
            max,
            candidates: cands,
        });
        slot_mappings.push(TargetSlotMapping {
            group_id: grp.id,
            division_total: grp.division_total,
            by_choice,
            min: min as usize,
            max: max as usize,
        });
    }
    let cancel_cmd = td.cancelable.then_some(MagicCommand::DecisionCancellation {
        decision_id: td.id,
        decision_revision: td.revision,
    });
    let prompt = DecisionPrompt {
        decision_seq,
        interaction_id: InteractionId(format!("vz-tgt-d{decision_seq}-id{}", td.id.0)),
        affected_seat: player_to_seat(td.subject),
        controller_seat: player_to_seat(td.authority),
        slot_kind: PromptSlotKind::Normal,
        purpose: DecisionPurpose::AnnounceTargets,
        source_handle: None,
        source_card: None,
        can_cancel: td.cancelable,
        cancel_only: false,
        spec: PromptSpec::SelectTargets {
            slots: wire_slots,
            relations: Vec::new(),
        },
        extensions: BTreeMap::new(),
    };
    ActivePromptMapping {
        prompt,
        subject: td.subject,
        authority: td.authority,
        cancel_command: cancel_cmd,
        kind: MappingKind::Targets {
            decision: DecisionRef {
                id: td.id,
                revision: td.revision,
            },
            slots: slot_mappings,
        },
    }
}

/// What the seat selects the objects for. A bot acts on it, so a kind that
/// the protocol has no name for gets a tag and not the nearest purpose.
fn object_group_purpose(kind: ObjectGroupChoiceKind) -> DecisionPurpose {
    match kind {
        ObjectGroupChoiceKind::OpeningHandBottom => DecisionPurpose::OpeningHandBottom,
        ObjectGroupChoiceKind::CleanupDiscard => DecisionPurpose::CleanupDiscard,
        ObjectGroupChoiceKind::LibrarySelection => DecisionPurpose::SearchLibrary,
        ObjectGroupChoiceKind::SacrificePermanents => DecisionPurpose::Sacrifice,
        ObjectGroupChoiceKind::CostPayment => other_purpose("cost_payment"),
        ObjectGroupChoiceKind::MiracleReveal => other_purpose("miracle_reveal"),
        ObjectGroupChoiceKind::RevealHandCards => other_purpose("reveal_hand_cards"),
        ObjectGroupChoiceKind::CoordinatedLandSelection => {
            other_purpose("coordinated_land_selection")
        }
        ObjectGroupChoiceKind::PutPermanentFromHand => other_purpose("put_permanent_from_hand"),
        ObjectGroupChoiceKind::PhaseOutSubset => other_purpose("phase_out_subset"),
        ObjectGroupChoiceKind::CommanderReturn => other_purpose("commander_return"),
        ObjectGroupChoiceKind::FaceUpHost => other_purpose("face_up_host"),
        // One planeswalker, or nothing to let its controller take the damage.
        ObjectGroupChoiceKind::PlayerOrPlaneswalker => other_purpose("player_or_planeswalker"),
    }
}

fn other_purpose(tag: &str) -> DecisionPurpose {
    DecisionPurpose::Other {
        tag: tag.to_owned(),
    }
}

fn build_object_group_prompt(
    engine: &MagicEngine,
    view: &MagicView,
    og: &vizier_magic::VisibleObjectGroupDecision,
    proj: &ViewerProjection,
    vs: &mut ViewerStreamState,
    decision_seq: u64,
) -> ActivePromptMapping {
    let mut candidates = Vec::new();
    let mut by_choice = BTreeMap::new();
    for (idx, &vh) in og.candidates.iter().enumerate() {
        let Some((oid, h)) = wire_handle(engine, proj, vh, vs) else {
            continue;
        };
        let (z, _) = object_zone_owner(engine, oid);
        let cid = ChoiceId(format!("g{idx}"));
        by_choice.insert(cid.clone(), oid);
        candidates.push(ObjectOption {
            choice_id: cid,
            handle: Some(h),
            zone: z,
            card: card_ref_for_viz_handle(engine, view, vh),
            role: None,
        });
    }
    let len = u32::try_from(candidates.len()).unwrap_or(0);
    let min = og.minimum.min(len);
    let max = og.maximum.max(min).min(len);
    let cancel_cmd = og.cancelable.then_some(MagicCommand::DecisionCancellation {
        decision_id: og.id,
        decision_revision: og.revision,
    });
    let prompt = DecisionPrompt {
        decision_seq,
        interaction_id: InteractionId(format!("vz-grp-d{decision_seq}-id{}", og.id.0)),
        affected_seat: player_to_seat(og.subject),
        controller_seat: player_to_seat(og.authority),
        slot_kind: PromptSlotKind::Normal,
        purpose: object_group_purpose(og.kind),
        source_handle: None,
        source_card: None,
        can_cancel: og.cancelable,
        cancel_only: false,
        spec: PromptSpec::SelectObjects {
            candidates,
            constraint: SelectionConstraint::Count { min, max },
            fail_to_find_allowed: min == 0,
        },
        extensions: BTreeMap::new(),
    };
    ActivePromptMapping {
        prompt,
        subject: og.subject,
        authority: og.authority,
        cancel_command: cancel_cmd,
        kind: MappingKind::Objects {
            decision: DecisionRef {
                id: og.id,
                revision: og.revision,
            },
            by_choice,
            min: min as usize,
            max: max as usize,
            mode: ObjectSelectionMode::Group,
        },
    }
}

fn build_object_choice_prompt(
    engine: &MagicEngine,
    view: &MagicView,
    oc: &vizier_magic::VisibleObjectChoiceDecision,
    proj: &ViewerProjection,
    vs: &mut ViewerStreamState,
    decision_seq: u64,
) -> ActivePromptMapping {
    let stack_top_viz = view.stack.last().map(|s| s.handle);
    let mut sentinel_oid = None;
    let mut candidates = Vec::new();
    let mut by_choice = BTreeMap::new();
    for (idx, &vh) in oc.candidates.iter().enumerate() {
        let Some((oid, h)) = wire_handle(engine, proj, vh, vs) else {
            continue;
        };
        if stack_top_viz == Some(vh) && oc.cancelable {
            sentinel_oid = Some(oid);
            continue;
        }
        let (z, _) = object_zone_owner(engine, oid);
        let cid = ChoiceId(format!("o{idx}"));
        by_choice.insert(cid.clone(), oid);
        candidates.push(ObjectOption {
            choice_id: cid,
            handle: Some(h),
            zone: z,
            card: card_ref_for_viz_handle(engine, view, vh),
            role: None,
        });
    }
    let min = u32::from(!(sentinel_oid.is_some() || candidates.is_empty()));
    let max = u32::from(!candidates.is_empty());
    let cancel_cmd = oc.cancelable.then_some(MagicCommand::DecisionCancellation {
        decision_id: oc.id,
        decision_revision: oc.revision,
    });
    let prompt = DecisionPrompt {
        decision_seq,
        interaction_id: InteractionId(format!("vz-obj-d{decision_seq}-id{}", oc.id.0)),
        affected_seat: player_to_seat(oc.subject),
        controller_seat: player_to_seat(oc.authority),
        slot_kind: PromptSlotKind::Normal,
        purpose: other_purpose("choose_object"),
        source_handle: None,
        source_card: None,
        can_cancel: oc.cancelable,
        cancel_only: false,
        spec: PromptSpec::SelectObjects {
            candidates,
            constraint: SelectionConstraint::Count { min, max },
            fail_to_find_allowed: min == 0,
        },
        extensions: BTreeMap::new(),
    };
    ActivePromptMapping {
        prompt,
        subject: oc.subject,
        authority: oc.authority,
        cancel_command: cancel_cmd,
        kind: MappingKind::Objects {
            decision: DecisionRef {
                id: oc.id,
                revision: oc.revision,
            },
            by_choice,
            min: min as usize,
            max: max as usize,
            mode: ObjectSelectionMode::SingleChoice {
                sentinel: sentinel_oid,
            },
        },
    }
}

fn build_trigger_order_prompt(
    to: &vizier_magic::VisibleTriggerOrderDecision,
    decision_seq: u64,
) -> ActivePromptMapping {
    let mut items = Vec::with_capacity(to.candidates.len());
    let mut by_choice = BTreeMap::new();
    for (idx, cand) in to.candidates.iter().enumerate() {
        let cid = ChoiceId(format!("tr{idx}"));
        by_choice.insert(cid.clone(), cand.id);
        items.push(OrderItem {
            choice_id: cid,
            handle: None,
            source_handle: None,
            intents: Vec::new(),
            debug_label: Some(format!("trigger_{}", cand.id)),
        });
    }
    let prompt = DecisionPrompt {
        decision_seq,
        interaction_id: InteractionId(format!("vz-trig-d{decision_seq}-id{}", to.id.0)),
        affected_seat: player_to_seat(to.subject),
        controller_seat: player_to_seat(to.authority),
        slot_kind: PromptSlotKind::Normal,
        purpose: DecisionPurpose::OrderSimultaneousTriggers,
        source_handle: None,
        source_card: None,
        can_cancel: false,
        cancel_only: false,
        spec: PromptSpec::OrderObjects {
            convention: OrderConvention::FirstResolvesFirst,
            items,
        },
        extensions: BTreeMap::new(),
    };
    ActivePromptMapping {
        prompt,
        subject: to.subject,
        authority: to.authority,
        cancel_command: None,
        kind: MappingKind::TriggerOrder {
            decision: DecisionRef {
                id: to.id,
                revision: to.revision,
            },
            by_choice,
        },
    }
}

fn build_mode_prompt(
    md: &vizier_magic::VisibleModeDecision,
    decision_seq: u64,
) -> ActivePromptMapping {
    let mut options = Vec::new();
    let mut by_choice = BTreeMap::new();
    let pick_count = (md.minimum as usize).max(1).min(md.modes.len());
    let first_modes: Vec<_> = md.modes.iter().copied().take(pick_count).collect();
    let cid = ChoiceId("m0".to_owned());
    by_choice.insert(
        cid.clone(),
        MagicCommand::ChooseModes {
            decision_id: md.id,
            decision_revision: md.revision,
            modes: first_modes,
        },
    );
    options.push(ActionOption {
        choice_id: cid,
        semantic: CandidateSemantic {
            action: Some(ActionCode::Accept),
            debug_label: Some("modes_default".to_owned()),
            ..CandidateSemantic::default()
        },
    });
    let cancel_cmd = md.cancelable.then_some(MagicCommand::DecisionCancellation {
        decision_id: md.id,
        decision_revision: md.revision,
    });
    let prompt = DecisionPrompt {
        decision_seq,
        interaction_id: InteractionId(format!("vz-mode-d{decision_seq}-id{}", md.id.0)),
        affected_seat: player_to_seat(md.subject),
        controller_seat: player_to_seat(md.authority),
        slot_kind: PromptSlotKind::Normal,
        purpose: DecisionPurpose::AnnounceModes,
        source_handle: None,
        source_card: None,
        can_cancel: md.cancelable,
        cancel_only: false,
        spec: PromptSpec::SelectAction { options },
        extensions: BTreeMap::new(),
    };
    ActivePromptMapping {
        prompt,
        subject: md.subject,
        authority: md.authority,
        cancel_command: cancel_cmd,
        kind: MappingKind::Discrete(by_choice),
    }
}

fn build_variable_prompt(
    vd: &vizier_magic::VisibleVariableDecision,
    decision_seq: u64,
) -> ActivePromptMapping {
    let mut options = Vec::new();
    let mut by_choice = BTreeMap::new();
    let default_vars: Vec<VariableSelection> = vd
        .variables
        .iter()
        .map(|v| {
            let val = v.allowed_values.first().copied().unwrap_or(v.minimum);
            VariableSelection {
                variable: v.id,
                value: val,
            }
        })
        .collect();
    let cid = ChoiceId("v0".to_owned());
    by_choice.insert(
        cid.clone(),
        MagicCommand::ChooseVariables {
            decision_id: vd.id,
            decision_revision: vd.revision,
            variables: default_vars,
        },
    );
    options.push(ActionOption {
        choice_id: cid,
        semantic: CandidateSemantic {
            action: Some(ActionCode::Accept),
            debug_label: Some("var_default".to_owned()),
            ..CandidateSemantic::default()
        },
    });
    let cancel_cmd = vd.cancelable.then_some(MagicCommand::DecisionCancellation {
        decision_id: vd.id,
        decision_revision: vd.revision,
    });
    let prompt = DecisionPrompt {
        decision_seq,
        interaction_id: InteractionId(format!("vz-var-d{decision_seq}-id{}", vd.id.0)),
        affected_seat: player_to_seat(vd.subject),
        controller_seat: player_to_seat(vd.authority),
        slot_kind: PromptSlotKind::Normal,
        purpose: DecisionPurpose::ChooseValue,
        source_handle: None,
        source_card: None,
        can_cancel: vd.cancelable,
        cancel_only: false,
        spec: PromptSpec::SelectAction { options },
        extensions: BTreeMap::new(),
    };
    ActivePromptMapping {
        prompt,
        subject: vd.subject,
        authority: vd.authority,
        cancel_command: cancel_cmd,
        kind: MappingKind::Discrete(by_choice),
    }
}

fn build_value_prompt(
    val: &vizier_magic::VisibleValueDecision,
    decision_seq: u64,
) -> ActivePromptMapping {
    let mut options = Vec::new();
    let mut by_choice = BTreeMap::new();
    for (idx, &cand) in val.candidates.iter().take(16).enumerate() {
        let cid = ChoiceId(format!("val{idx}"));
        let label = val
            .labels
            .get(idx)
            .cloned()
            .unwrap_or_else(|| format!("{cand:?}"));
        by_choice.insert(
            cid.clone(),
            MagicCommand::ChooseValue {
                decision_id: val.id,
                decision_revision: val.revision,
                value: cand,
            },
        );
        options.push(ActionOption {
            choice_id: cid,
            semantic: CandidateSemantic {
                action: Some(ActionCode::Accept),
                debug_label: Some(label),
                ..CandidateSemantic::default()
            },
        });
    }
    let prompt = DecisionPrompt {
        decision_seq,
        interaction_id: InteractionId(format!("vz-val-d{decision_seq}-id{}", val.id.0)),
        affected_seat: player_to_seat(val.subject),
        controller_seat: player_to_seat(val.authority),
        slot_kind: PromptSlotKind::Normal,
        purpose: DecisionPurpose::ChooseValue,
        source_handle: None,
        source_card: None,
        can_cancel: false,
        cancel_only: false,
        spec: PromptSpec::SelectAction { options },
        extensions: BTreeMap::new(),
    };
    ActivePromptMapping {
        prompt,
        subject: val.subject,
        authority: val.authority,
        cancel_command: None,
        kind: MappingKind::Discrete(by_choice),
    }
}

fn build_other_open_prompt(
    view: &MagicView,
    proj: &ViewerProjection,
    decision_seq: u64,
) -> Option<ActivePromptMapping> {
    let make_discrete = |tag: &str,
                         purpose: DecisionPurpose,
                         subject: PlayerId,
                         authority: PlayerId,
                         cancel: Option<MagicCommand>,
                         pairs: Vec<(String, MagicCommand)>|
     -> ActivePromptMapping {
        let mut options = Vec::with_capacity(pairs.len());
        let mut by_choice = BTreeMap::new();
        for (idx, (label, cmd)) in pairs.into_iter().enumerate() {
            let cid = ChoiceId(format!("{tag}{idx}"));
            by_choice.insert(cid.clone(), cmd);
            options.push(ActionOption {
                choice_id: cid,
                semantic: CandidateSemantic {
                    action: Some(ActionCode::Accept),
                    debug_label: Some(label),
                    ..CandidateSemantic::default()
                },
            });
        }
        let prompt = DecisionPrompt {
            decision_seq,
            interaction_id: InteractionId(format!("vz-{tag}-d{decision_seq}")),
            affected_seat: player_to_seat(subject),
            controller_seat: player_to_seat(authority),
            slot_kind: PromptSlotKind::Normal,
            purpose,
            source_handle: None,
            source_card: None,
            can_cancel: cancel.is_some(),
            cancel_only: false,
            spec: PromptSpec::SelectAction { options },
            extensions: BTreeMap::new(),
        };
        ActivePromptMapping {
            prompt,
            subject,
            authority,
            cancel_command: cancel,
            kind: MappingKind::Discrete(by_choice),
        }
    };

    if let Some(ts) = &view.tap_state {
        let pairs = vec![
            (
                "untapped".to_owned(),
                MagicCommand::ChooseTappedState {
                    decision_id: ts.id,
                    decision_revision: ts.revision,
                    tapped: false,
                },
            ),
            (
                "tapped".to_owned(),
                MagicCommand::ChooseTappedState {
                    decision_id: ts.id,
                    decision_revision: ts.revision,
                    tapped: true,
                },
            ),
        ];
        return Some(make_discrete(
            "tap",
            DecisionPurpose::ChooseValue,
            ts.subject,
            ts.authority,
            None,
            pairs,
        ));
    }
    if let Some(blt) = &view.basic_land_type {
        let pairs = blt
            .options
            .iter()
            .map(|&lt| {
                (
                    format!("{lt:?}"),
                    MagicCommand::ChooseBasicLandType {
                        decision_id: blt.id,
                        decision_revision: blt.revision,
                        land_type: lt,
                    },
                )
            })
            .collect();
        return Some(make_discrete(
            "blt",
            DecisionPurpose::ChooseValue,
            blt.subject,
            blt.authority,
            None,
            pairs,
        ));
    }
    if let Some(rep) = &view.replacement {
        let pairs = rep
            .options
            .iter()
            .map(|o| {
                (
                    format!("replacement_{}", o.id),
                    MagicCommand::ChooseReplacement {
                        decision_id: rep.id,
                        decision_revision: rep.revision,
                        option: o.id,
                    },
                )
            })
            .collect();
        return Some(make_discrete(
            "rep",
            DecisionPurpose::ChooseReplacement,
            rep.subject,
            rep.authority,
            None,
            pairs,
        ));
    }
    if let Some(dm) = &view.damage_order {
        let pairs = dm
            .options
            .iter()
            .map(|o| {
                (
                    format!("damage_{}", o.id),
                    MagicCommand::ChooseDamageInterception {
                        decision_id: dm.id,
                        decision_revision: dm.revision,
                        option: o.id,
                    },
                )
            })
            .collect();
        return Some(make_discrete(
            "dmg",
            DecisionPurpose::ChooseReplacement,
            dm.subject,
            dm.authority,
            None,
            pairs,
        ));
    }
    if let Some(ve) = &view.venture {
        let pairs = ve
            .options
            .iter()
            .map(|&opt| {
                (
                    format!("{opt:?}"),
                    MagicCommand::ChooseVenture {
                        decision_id: ve.id,
                        decision_revision: ve.revision,
                        option: opt,
                    },
                )
            })
            .collect();
        return Some(make_discrete(
            "ven",
            DecisionPurpose::ChooseValue,
            ve.subject,
            ve.authority,
            None,
            pairs,
        ));
    }
    if let Some(pr) = &view.proliferate {
        let pairs = vec![(
            "proliferate_none".to_owned(),
            MagicCommand::ChooseProliferate {
                decision_id: pr.id,
                decision_revision: pr.revision,
                objects: Vec::new(),
                players: Vec::new(),
            },
        )];
        return Some(make_discrete(
            "prol",
            DecisionPurpose::Proliferate,
            pr.subject,
            pr.authority,
            None,
            pairs,
        ));
    }
    if let Some(dp) = &view.discard_placement {
        let pairs = vec![(
            "graveyard".to_owned(),
            MagicCommand::ChooseDiscardPlacement {
                decision_id: dp.id,
                decision_revision: dp.revision,
                library_top: Vec::new(),
            },
        )];
        return Some(make_discrete(
            "dp",
            other_purpose("discard_placement"),
            dp.subject,
            dp.authority,
            None,
            pairs,
        ));
    }
    if let Some(ma) = &view.mana_ability {
        let pairs = ma
            .sources
            .iter()
            .filter_map(|s| {
                let src_oid = proj.resolve(s.source?)?;
                Some((
                    s.ability.clone(),
                    MagicCommand::ChooseManaAbility {
                        decision_id: ma.id,
                        decision_revision: ma.revision,
                        activation: ManaAbilityActivation {
                            source: src_oid,
                            ability_ordinal: s.ability_ordinal,
                            mana_kind: s.mana_kind,
                            counters_removed: None,
                            sacrifice: s.sacrifice.and_then(|vh| proj.resolve(vh)),
                        },
                    },
                ))
            })
            .collect();
        return Some(make_discrete(
            "ma",
            other_purpose("mana_ability"),
            ma.subject,
            ma.authority,
            None,
            pairs,
        ));
    }
    if let Some(comp) = &view.component {
        let pairs = comp
            .candidates
            .iter()
            .filter_map(|c| match c.component {
                vizier_magic::VisibleComponentId::Host(cid) => Some((
                    format!("component_{}", cid.index()),
                    MagicCommand::ChooseComponent {
                        decision_id: comp.id,
                        decision_revision: comp.revision,
                        component: cid,
                    },
                )),
                vizier_magic::VisibleComponentId::Recipient(_) => None,
            })
            .collect();
        return Some(make_discrete(
            "comp",
            other_purpose("component"),
            comp.subject,
            comp.authority,
            None,
            pairs,
        ));
    }
    None
}

fn build_action_offers_prompt(
    engine: &MagicEngine,
    view: &MagicView,
    proj: &ViewerProjection,
    vs: &mut ViewerStreamState,
    decision_seq: u64,
) -> Option<ActivePromptMapping> {
    let viewer = view.viewer;
    let authority = viewer;

    if let Some(atk_offer) = view
        .actions
        .iter()
        .find(|a| a.kind == VisibleActionKind::DeclareAttackers)
    {
        return Some(build_attackers_prompt(
            engine,
            atk_offer,
            proj,
            vs,
            viewer,
            authority,
            decision_seq,
        ));
    }
    if let Some(blk_offer) = view
        .actions
        .iter()
        .find(|a| a.kind == VisibleActionKind::DeclareBlockers)
    {
        return Some(build_blockers_prompt(
            engine,
            blk_offer,
            proj,
            vs,
            viewer,
            authority,
            decision_seq,
        ));
    }
    if let Some(dmg_offer) = view
        .actions
        .iter()
        .find(|a| a.kind == VisibleActionKind::AssignCombatDamage)
    {
        return Some(build_combat_damage_prompt(
            dmg_offer,
            proj,
            viewer,
            authority,
            decision_seq,
        ));
    }

    let is_mull = view
        .actions
        .iter()
        .any(|a| a.kind == VisibleActionKind::KeepOpeningHand);
    let is_play_draw = view
        .actions
        .iter()
        .any(|a| a.kind == VisibleActionKind::PlayFirst);

    let mut options = Vec::new();
    let mut by_choice = BTreeMap::new();
    for (idx, offer) in view.actions.iter().enumerate() {
        let Some((cmd, semantic)) = map_action_offer(engine, view, offer, proj, vs) else {
            continue;
        };
        let cid = ChoiceId(format!("a{idx}"));
        by_choice.insert(cid.clone(), cmd);
        options.push(ActionOption {
            choice_id: cid,
            semantic,
        });
    }
    if options.is_empty() {
        return None;
    }

    let purpose = if is_mull {
        DecisionPurpose::MulliganKeepOrToss
    } else if is_play_draw {
        DecisionPurpose::PlayOrDraw
    } else {
        DecisionPurpose::Priority
    };
    let seat = player_to_seat(viewer);
    let prompt = DecisionPrompt {
        decision_seq,
        interaction_id: InteractionId(format!("vz-act-d{decision_seq}-s{}", seat.0)),
        affected_seat: seat,
        controller_seat: player_to_seat(authority),
        slot_kind: PromptSlotKind::Normal,
        purpose,
        source_handle: None,
        source_card: None,
        can_cancel: false,
        cancel_only: false,
        spec: PromptSpec::SelectAction { options },
        extensions: BTreeMap::new(),
    };
    Some(ActivePromptMapping {
        prompt,
        subject: viewer,
        authority,
        cancel_command: None,
        kind: MappingKind::Discrete(by_choice),
    })
}

fn map_action_offer(
    engine: &MagicEngine,
    view: &MagicView,
    offer: &ActionOffer,
    proj: &ViewerProjection,
    vs: &mut ViewerStreamState,
) -> Option<(MagicCommand, CandidateSemantic)> {
    let sh_and_oid = offer
        .source
        .and_then(|vh| wire_handle(engine, proj, vh, vs));
    let sh = sh_and_oid.map(|(_, h)| h);
    let cr = offer
        .source
        .and_then(|vh| card_ref_for_viz_handle(engine, view, vh));

    match offer.kind {
        VisibleActionKind::PlayFirst => Some((
            MagicCommand::ChooseStartingPlayer { on_play: true },
            CandidateSemantic {
                action: Some(ActionCode::PlayFirst),
                debug_label: Some("play_first".to_owned()),
                ..CandidateSemantic::default()
            },
        )),
        VisibleActionKind::DrawFirst => Some((
            MagicCommand::ChooseStartingPlayer { on_play: false },
            CandidateSemantic {
                action: Some(ActionCode::DrawFirst),
                debug_label: Some("draw_first".to_owned()),
                ..CandidateSemantic::default()
            },
        )),
        VisibleActionKind::KeepOpeningHand => Some((
            MagicCommand::KeepOpeningHand,
            CandidateSemantic {
                action: Some(ActionCode::Accept),
                boolean_value: Some(true),
                debug_label: Some("keep".to_owned()),
                ..CandidateSemantic::default()
            },
        )),
        VisibleActionKind::Mulligan => Some((
            MagicCommand::Mulligan,
            CandidateSemantic {
                action: Some(ActionCode::Decline),
                boolean_value: Some(false),
                debug_label: Some("mulligan".to_owned()),
                ..CandidateSemantic::default()
            },
        )),
        VisibleActionKind::PlayLand => Some((
            MagicCommand::PlayLand {
                object: sh_and_oid?.0,
            },
            CandidateSemantic {
                action: Some(ActionCode::PlayLand),
                source_handle: sh,
                card: cr,
                debug_label: Some(offer.label.clone()),
                ..CandidateSemantic::default()
            },
        )),
        VisibleActionKind::PlayBackFace => Some((
            MagicCommand::PlayBackFace {
                object: sh_and_oid?.0,
            },
            CandidateSemantic {
                action: Some(ActionCode::PlayLand),
                source_handle: sh,
                card: cr,
                debug_label: Some(offer.label.clone()),
                ..CandidateSemantic::default()
            },
        )),
        VisibleActionKind::CastSpell => Some((
            MagicCommand::CastSpell {
                object: sh_and_oid?.0,
            },
            CandidateSemantic {
                action: Some(ActionCode::CastSpell),
                cast_method: Some(CastMethodTag::Normal),
                source_handle: sh,
                card: cr,
                debug_label: Some(offer.label.clone()),
                ..CandidateSemantic::default()
            },
        )),
        VisibleActionKind::ActivateManaAbility => Some((
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: sh_and_oid?.0,
                    ability_ordinal: offer.ability_ordinal.unwrap_or(0),
                    mana_kind: offer.mana_kind,
                    counters_removed: None,
                    sacrifice: None,
                },
            },
            CandidateSemantic {
                action: Some(ActionCode::ActivateManaAbility),
                source_handle: sh,
                card: cr,
                ability_ordinal: offer.ability_ordinal,
                debug_label: Some(offer.label.clone()),
                ..CandidateSemantic::default()
            },
        )),
        VisibleActionKind::ActivateAbility => Some((
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: sh_and_oid?.0,
                    ability_ordinal: offer.ability_ordinal.unwrap_or(0),
                },
            },
            CandidateSemantic {
                action: Some(ActionCode::ActivateAbility),
                source_handle: sh,
                card: cr,
                ability_ordinal: offer.ability_ordinal,
                debug_label: Some(offer.label.clone()),
                ..CandidateSemantic::default()
            },
        )),
        VisibleActionKind::TakeSpecialAction => Some((
            MagicCommand::TakeSpecialAction {
                effect: offer.effect?,
            },
            CandidateSemantic {
                action: Some(ActionCode::TakeSpecialAction),
                source_handle: sh,
                card: cr,
                debug_label: Some(offer.label.clone()),
                ..CandidateSemantic::default()
            },
        )),
        VisibleActionKind::PassPriority => Some((
            MagicCommand::PassPriority,
            CandidateSemantic {
                action: Some(ActionCode::PassPriority),
                debug_label: Some("pass".to_owned()),
                ..CandidateSemantic::default()
            },
        )),
        VisibleActionKind::Concede
        | VisibleActionKind::DeclareAttackers
        | VisibleActionKind::DeclareBlockers
        | VisibleActionKind::AssignCombatDamage => None,
    }
}

fn build_attackers_prompt(
    engine: &MagicEngine,
    offer: &ActionOffer,
    proj: &ViewerProjection,
    vs: &mut ViewerStreamState,
    subject: PlayerId,
    authority: PlayerId,
    decision_seq: u64,
) -> ActivePromptMapping {
    let mut handle_to_obj = BTreeMap::new();
    let mut attackers: Vec<AttackerSpec> = Vec::new();
    let default_defender = offer.player_candidates.first().copied().unwrap_or_else(|| {
        if subject == PlayerId(1) {
            PlayerId(2)
        } else {
            PlayerId(1)
        }
    });

    if let Some(preview) = &offer.preview {
        for opt in &preview.attacks {
            let Some((oid, ah)) = wire_handle(engine, proj, opt.attacker, vs) else {
                continue;
            };
            handle_to_obj.insert(ah, oid);
            let mut targets = Vec::new();
            for &dc in &opt.defender_choices {
                match dc {
                    VisibleDefender::Player(p) => targets.push(AttackTargetOption {
                        target: AttackTargetRef::Player {
                            seat: player_to_seat(p),
                        },
                        must_attack_target: false,
                    }),
                    VisibleDefender::Planeswalker(pw) => {
                        if let Some((pw_oid, pwh)) = wire_handle(engine, proj, pw, vs) {
                            handle_to_obj.insert(pwh, pw_oid);
                            targets.push(AttackTargetOption {
                                target: AttackTargetRef::Planeswalker { handle: pwh },
                                must_attack_target: false,
                            });
                        }
                    }
                    VisibleDefender::Battle(battle) => {
                        if let Some((b_oid, bh)) = wire_handle(engine, proj, battle, vs) {
                            handle_to_obj.insert(bh, b_oid);
                            targets.push(AttackTargetOption {
                                target: AttackTargetRef::Battle { handle: bh },
                                must_attack_target: false,
                            });
                        }
                    }
                }
            }
            if targets.is_empty() {
                targets.push(AttackTargetOption {
                    target: AttackTargetRef::Player {
                        seat: player_to_seat(opt.defender),
                    },
                    must_attack_target: false,
                });
            }
            // The engine offers an attacker once for each defending player.
            if let Some(known) = attackers.iter_mut().find(|known| known.attacker == ah) {
                known.must_attack |= opt.required;
                for target in targets {
                    if !known.targets.contains(&target) {
                        known.targets.push(target);
                    }
                }
                continue;
            }
            attackers.push(AttackerSpec {
                attacker: ah,
                must_attack: opt.required,
                targets,
                has_banding: false,
            });
        }
    }

    let prompt = DecisionPrompt {
        decision_seq,
        interaction_id: InteractionId(format!("vz-atk-d{decision_seq}")),
        affected_seat: player_to_seat(subject),
        controller_seat: player_to_seat(authority),
        slot_kind: PromptSlotKind::Normal,
        purpose: DecisionPurpose::DeclareAttackers,
        source_handle: None,
        source_card: None,
        can_cancel: false,
        cancel_only: false,
        spec: PromptSpec::DeclareAttackers {
            attackers,
            allow_bands: false,
        },
        extensions: BTreeMap::new(),
    };
    ActivePromptMapping {
        prompt,
        subject,
        authority,
        cancel_command: None,
        kind: MappingKind::Attackers {
            handle_to_obj,
            default_defender,
        },
    }
}

fn build_blockers_prompt(
    engine: &MagicEngine,
    offer: &ActionOffer,
    proj: &ViewerProjection,
    vs: &mut ViewerStreamState,
    subject: PlayerId,
    authority: PlayerId,
    decision_seq: u64,
) -> ActivePromptMapping {
    let mut handle_to_obj = BTreeMap::new();
    let mut blockers = Vec::new();
    if let Some(preview) = &offer.preview {
        for opt in &preview.blocks {
            let Some((boid, bh)) = wire_handle(engine, proj, opt.blocker, vs) else {
                continue;
            };
            handle_to_obj.insert(bh, boid);
            let mut legal_attackers = Vec::new();
            for grp in &opt.groups {
                if let Some((aoid, ah)) = wire_handle(engine, proj, grp.attacker, vs) {
                    handle_to_obj.insert(ah, aoid);
                    if !legal_attackers.contains(&ah) {
                        legal_attackers.push(ah);
                    }
                }
            }
            blockers.push(BlockerSpec {
                blocker: bh,
                max_attackers: opt.capacity,
                valid_attackers: legal_attackers,
                must_block: opt.required_count > 0,
            });
        }
    }
    let prompt = DecisionPrompt {
        decision_seq,
        interaction_id: InteractionId(format!("vz-blk-d{decision_seq}")),
        affected_seat: player_to_seat(subject),
        controller_seat: player_to_seat(authority),
        slot_kind: PromptSlotKind::Normal,
        purpose: DecisionPurpose::DeclareBlockers,
        source_handle: None,
        source_card: None,
        can_cancel: false,
        cancel_only: false,
        spec: PromptSpec::DeclareBlockers {
            blockers,
            attacker_constraints: Vec::new(),
        },
        extensions: BTreeMap::new(),
    };
    ActivePromptMapping {
        prompt,
        subject,
        authority,
        cancel_command: None,
        kind: MappingKind::Blockers { handle_to_obj },
    }
}

fn build_combat_damage_prompt(
    offer: &ActionOffer,
    proj: &ViewerProjection,
    subject: PlayerId,
    authority: PlayerId,
    decision_seq: u64,
) -> ActivePromptMapping {
    let source = offer
        .source
        .and_then(|vh| proj.resolve(vh))
        .unwrap_or_else(|| ObjectId::from_parts(0, 0));
    let assignments: Vec<vizier_magic::CombatDamageChoice> = offer
        .damage_defaults
        .iter()
        .filter_map(|d| {
            let recipient = match d.recipient {
                VisibleTarget::Player(p) => vizier_magic::CombatDamageTarget::Player(p),
                VisibleTarget::Handle(vh) => {
                    vizier_magic::CombatDamageTarget::Object(proj.resolve(vh)?)
                }
                VisibleTarget::Team(_) => return None,
            };
            Some(vizier_magic::CombatDamageChoice {
                source,
                recipient,
                amount: d.amount,
            })
        })
        .collect();
    let cid = ChoiceId("dmg_default".to_owned());
    let mut by_choice = BTreeMap::new();
    by_choice.insert(
        cid.clone(),
        MagicCommand::AssignCombatDamage { assignments },
    );
    let options = vec![ActionOption {
        choice_id: cid,
        semantic: CandidateSemantic {
            action: Some(ActionCode::Accept),
            debug_label: Some("default_combat_damage".to_owned()),
            ..CandidateSemantic::default()
        },
    }];
    let prompt = DecisionPrompt {
        decision_seq,
        interaction_id: InteractionId(format!("vz-cdmg-d{decision_seq}")),
        affected_seat: player_to_seat(subject),
        controller_seat: player_to_seat(authority),
        slot_kind: PromptSlotKind::Normal,
        purpose: DecisionPurpose::AssignCombatDamage,
        source_handle: None,
        source_card: None,
        can_cancel: false,
        cancel_only: false,
        spec: PromptSpec::SelectAction { options },
        extensions: BTreeMap::new(),
    };
    ActivePromptMapping {
        prompt,
        subject,
        authority,
        cancel_command: None,
        kind: MappingKind::Discrete(by_choice),
    }
}

/// Converts a `TargetSlotMapping` pick list into a Vizier `TargetSelection`.
pub(crate) fn build_target_selection(
    slot: &TargetSlotMapping,
    targets: Vec<Target>,
) -> TargetSelection {
    let divisions = match slot.division_total {
        Some(total) if !targets.is_empty() => {
            let n = i64::try_from(targets.len()).unwrap_or(1);
            let mut divs = vec![1_i64; targets.len()];
            divs[0] = (total - (n - 1)).max(1);
            divs
        }
        Some(_) | None => Vec::new(),
    };
    TargetSelection {
        group_id: slot.group_id,
        targets,
        divisions,
    }
}

/// Builds an `AttackerDefender` binding from an `AttackTargetRef`.
pub(crate) fn build_attacker_defender(
    attacker: ObjectId,
    target: AttackTargetRef,
    handle_to_obj: &BTreeMap<ObjHandle, ObjectId>,
) -> Option<AttackerDefender> {
    let defender = match target {
        AttackTargetRef::Player { seat } => DefenderRef::Player(seat_to_player(seat)),
        AttackTargetRef::Planeswalker { handle } => {
            let oid = *handle_to_obj.get(&handle)?;
            DefenderRef::Planeswalker(vizier_magic::state::ObjectReference::Live(oid))
        }
        AttackTargetRef::Battle { handle } => {
            let oid = *handle_to_obj.get(&handle)?;
            DefenderRef::Battle(vizier_magic::state::ObjectReference::Live(oid))
        }
    };
    Some(AttackerDefender { attacker, defender })
}
