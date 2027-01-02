#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! Projects a Vizier `MagicEngine` + `MagicView` into a strictly redacted
//! per-viewer `magic_table_proto::SeatObservation`.

use std::collections::{BTreeMap, BTreeSet};

use magic_table_catalog::CardCatalog;
use magic_table_proto::{
    AttackTargetRef, CastMethodTag, CharacteristicsView, DayNightState, InFlightAnnouncement,
    KeywordInstance, LkiObjectView, LossReasonTag, ManaPoolView, ObjHandle, PermanentView,
    PlayerStatus, PlayerView, SeatId, SeatObservation, StackItemKind, StackItemView, TargetBinding,
    TargetRef, TurnHistoryFacts, ZoneKind, ZoneObjectView,
};
use vizier_content_magic::ManaColor;
use vizier_core::{ObjectId, PlayerId};
use vizier_magic::state::{PhaseKind as VPhase, StepKind as VStep};
use vizier_magic::{
    CardPack, MagicEngine, MagicView, ViewerProjection, VisibleDefender, VisiblePermanent,
    VisiblePermanentDefinition, VisiblePermanentDetail, VisibleStackObjectKind, VisibleTarget,
};

use crate::events::{
    card_ref_for_def, card_ref_for_name, map_end_reason_loss, map_phase_step, map_zone_kind,
};
use crate::handles::{ObjKey, ViewerStreamState, player_to_seat, seat_to_player};

const fn color_symbol(color: ManaColor) -> Option<&'static str> {
    match color {
        ManaColor::White => Some("W"),
        ManaColor::Blue => Some("U"),
        ManaColor::Black => Some("B"),
        ManaColor::Red => Some("R"),
        ManaColor::Green => Some("G"),
        ManaColor::Colorless => None,
    }
}

/// Projects a Vizier `MagicEngine` for `viewer_state.viewer()` (`Some(seat)` or `None` for public).
#[must_use]
pub fn project_observation(
    engine: &MagicEngine,
    pack: &CardPack,
    catalog: &CardCatalog,
    starting_life: i32,
    viewer_state: &mut ViewerStreamState,
    in_flight: Option<InFlightAnnouncement>,
) -> SeatObservation {
    let viewer = viewer_state.viewer();
    let proj_pid = viewer.map_or(PlayerId(1), seat_to_player);
    let mut viz_proj = ViewerProjection::new(proj_pid, 1);
    let view = engine.project_with(&mut viz_proj);

    let in_pregame = is_pregame(&view);
    let (phase, step) = map_phase_step(view.turn.phase, view.turn.step, in_pregame);
    let turn = if in_pregame {
        0
    } else {
        u32::try_from(view.turn.ordinal).unwrap_or(0)
    };
    let active_seat = if in_pregame {
        SeatId(0)
    } else {
        view.turn.active_player.map_or(SeatId(0), player_to_seat)
    };
    let priority_seat = if in_pregame {
        None
    } else {
        view.priority.holder.map(player_to_seat)
    };

    // Map Vizier projection handles -> our viewer-scoped sequential ObjHandles in deterministic order.
    let mut viz_to_wire: BTreeMap<u64, ObjHandle> = BTreeMap::new();
    let mut obj_to_wire: BTreeMap<ObjectId, ObjHandle> = BTreeMap::new();

    for perm in &view.battlefield {
        if let Some(oid) = viz_proj.resolve(perm.handle) {
            let h = mint_obj(
                viewer_state,
                oid,
                ZoneKind::Battlefield,
                player_to_seat(perm.owner),
            );
            viz_to_wire.insert(perm.handle, h);
            obj_to_wire.insert(oid, h);
        }
    }
    for item in view.stack.iter().rev() {
        if let Some(oid) = viz_proj.resolve(item.handle) {
            let h = mint_obj(
                viewer_state,
                oid,
                ZoneKind::Stack,
                player_to_seat(item.owner),
            );
            viz_to_wire.insert(item.handle, h);
            obj_to_wire.insert(oid, h);
        }
    }
    for p in &view.players {
        let pseat = player_to_seat(p.id);
        if viewer == Some(pseat) {
            for card in &p.hand {
                if let Some(oid) = viz_proj.resolve(card.handle) {
                    let h = mint_obj(viewer_state, oid, ZoneKind::Hand, pseat);
                    viz_to_wire.insert(card.handle, h);
                    obj_to_wire.insert(oid, h);
                }
            }
        }
    }
    let shared = viewer
        .is_none()
        .then(|| cards_every_player_sees(engine, &view, &viz_proj));
    for zone in &view.zones {
        let z = map_zone_kind(zone.kind);
        if matches!(z, ZoneKind::Graveyard | ZoneKind::Exile | ZoneKind::Command) {
            for card in &zone.cards {
                if let Some(oid) = viz_proj.resolve(card.handle)
                    && shared.as_ref().is_none_or(|seen| seen.contains(&oid))
                {
                    let h = mint_obj(viewer_state, oid, z, player_to_seat(card.owner));
                    viz_to_wire.insert(card.handle, h);
                    obj_to_wire.insert(oid, h);
                }
            }
        }
    }

    let details_by_viz: BTreeMap<u64, &VisiblePermanentDetail> = view
        .permanent_details
        .iter()
        .map(|d| (d.handle, d))
        .collect();

    let (attacking_map, blocking_map) = build_combat_maps(&view, &viz_to_wire);
    let players = build_players(
        engine,
        &view,
        &viz_proj,
        &viz_to_wire,
        &details_by_viz,
        &attacking_map,
        &blocking_map,
        pack,
        catalog,
        starting_life,
        viewer,
    );

    let (stack, lki_objects) = build_stack(
        engine,
        &view,
        &viz_proj,
        &viz_to_wire,
        viewer_state,
        pack,
        catalog,
    );

    SeatObservation {
        viewer,
        turn,
        active_seat,
        priority_seat,
        phase,
        step,
        passed_priority_seats: Vec::new(),
        day_night: DayNightState::Neither,
        extra_turns_queued: Vec::new(),
        in_flight,
        players,
        stack,
        lki_objects,
        global_effects: Vec::new(),
        extensions: BTreeMap::new(),
    }
}

/// The opening procedure runs inside the untap step of turn one, before any
/// player could have priority. Every viewer sees this alike, whoever decides.
fn is_pregame(view: &MagicView) -> bool {
    view.turn.ordinal == 1
        && view.turn.phase == VPhase::Beginning
        && view.turn.step == Some(VStep::Untap)
        && view.priority.holder.is_none()
}

/// The zone cards whose faces every player sees. A spectator borrows the view
/// of one player, and this keeps that player's private knowledge, such as a
/// card that only they may look at in exile, out of the public view.
fn cards_every_player_sees(
    engine: &MagicEngine,
    view: &MagicView,
    projection: &ViewerProjection,
) -> BTreeSet<ObjectId> {
    let mut shared = visible_zone_cards(view, projection);
    for player in &view.players {
        if player.id != view.viewer {
            let mut other = ViewerProjection::new(player.id, 1);
            let other_view = engine.project_with(&mut other);
            let seen = visible_zone_cards(&other_view, &other);
            shared.retain(|object| seen.contains(object));
        }
    }
    shared
}

fn visible_zone_cards(view: &MagicView, projection: &ViewerProjection) -> BTreeSet<ObjectId> {
    view.zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .filter_map(|card| projection.resolve(card.handle))
        .collect()
}

fn mint_obj(
    viewer_state: &mut ViewerStreamState,
    oid: ObjectId,
    zone: ZoneKind,
    owner: SeatId,
) -> ObjHandle {
    let key = viewer_state.key_for(oid, zone, owner);
    viewer_state.handle_for(key)
}

fn build_combat_maps(
    view: &MagicView,
    viz_to_wire: &BTreeMap<u64, ObjHandle>,
) -> (
    BTreeMap<ObjHandle, AttackTargetRef>,
    BTreeMap<ObjHandle, Vec<ObjHandle>>,
) {
    let mut attacking = BTreeMap::new();
    let mut blocking: BTreeMap<ObjHandle, Vec<ObjHandle>> = BTreeMap::new();
    if let Some(combat) = &view.combat {
        for atk in &combat.attackers {
            let Some(&ah) = viz_to_wire.get(&atk.attacker) else {
                continue;
            };
            let target = match atk.attack_defender {
                Some(VisibleDefender::Player(p)) => AttackTargetRef::Player {
                    seat: player_to_seat(p),
                },
                Some(VisibleDefender::Planeswalker(pw)) => {
                    if let Some(&pwh) = viz_to_wire.get(&pw) {
                        AttackTargetRef::Planeswalker { handle: pwh }
                    } else {
                        AttackTargetRef::Player {
                            seat: player_to_seat(atk.defender),
                        }
                    }
                }
                Some(VisibleDefender::Battle(battle)) => {
                    if let Some(&bh) = viz_to_wire.get(&battle) {
                        AttackTargetRef::Battle { handle: bh }
                    } else {
                        AttackTargetRef::Player {
                            seat: player_to_seat(atk.defender),
                        }
                    }
                }
                None => AttackTargetRef::Player {
                    seat: player_to_seat(atk.defender),
                },
            };
            attacking.insert(ah, target);
        }
        for blk in &combat.blockers {
            let Some(&bh) = viz_to_wire.get(&blk.blocker) else {
                continue;
            };
            let atks: Vec<ObjHandle> = blk
                .attackers
                .iter()
                .filter_map(|a| viz_to_wire.get(a).copied())
                .collect();
            if !atks.is_empty() {
                blocking.insert(bh, atks);
            }
        }
    }
    (attacking, blocking)
}

#[expect(
    clippy::too_many_arguments,
    reason = "gathers projected maps for player view construction"
)]
fn build_players(
    engine: &MagicEngine,
    view: &MagicView,
    viz_proj: &ViewerProjection,
    viz_to_wire: &BTreeMap<u64, ObjHandle>,
    details_by_viz: &BTreeMap<u64, &VisiblePermanentDetail>,
    attacking_map: &BTreeMap<ObjHandle, AttackTargetRef>,
    blocking_map: &BTreeMap<ObjHandle, Vec<ObjHandle>>,
    pack: &CardPack,
    catalog: &CardCatalog,
    starting_life: i32,
    viewer: Option<SeatId>,
) -> Vec<PlayerView> {
    let mut out = Vec::with_capacity(view.players.len());
    for p in &view.players {
        let seat = player_to_seat(p.id);
        let status = player_status(engine, p.id);
        let controlled_by = engine
            .decision_authority_for(p.id)
            .map_or(seat, player_to_seat);
        let mana_pool = ManaPoolView {
            white: u32::try_from(p.mana.white.max(0)).unwrap_or(0),
            blue: u32::try_from(p.mana.blue.max(0)).unwrap_or(0),
            black: u32::try_from(p.mana.black.max(0)).unwrap_or(0),
            red: u32::try_from(p.mana.red.max(0)).unwrap_or(0),
            green: u32::try_from(p.mana.green.max(0)).unwrap_or(0),
            colorless: u32::try_from(p.mana.colorless.max(0)).unwrap_or(0),
            restricted_units: Vec::new(),
        };

        let hand = if viewer == Some(seat) {
            let mut cards = Vec::with_capacity(p.hand.len());
            for c in &p.hand {
                if let Some(&h) = viz_to_wire.get(&c.handle) {
                    cards.push(ZoneObjectView {
                        handle: h,
                        owner: player_to_seat(c.owner),
                        card: Some(card_ref_for_def(pack, catalog, c.definition)),
                        face_down: false,
                        counters: BTreeMap::new(),
                        play_permissions: Vec::new(),
                        commander_cast_count: None,
                    });
                }
            }
            Some(cards)
        } else {
            None
        };

        let mut battlefield = Vec::new();
        for perm in &view.battlefield {
            if perm.controller != p.id {
                continue;
            }
            let Some(&h) = viz_to_wire.get(&perm.handle) else {
                continue;
            };
            battlefield.push(build_permanent(
                engine,
                perm,
                h,
                viz_proj.resolve(perm.handle),
                details_by_viz.get(&perm.handle).copied(),
                viz_to_wire,
                attacking_map,
                blocking_map,
                pack,
                catalog,
                viewer,
            ));
        }

        let graveyard =
            collect_zone_cards(view, ZoneKind::Graveyard, p.id, viz_to_wire, pack, catalog);
        let exile = collect_zone_cards(view, ZoneKind::Exile, p.id, viz_to_wire, pack, catalog);
        let command = collect_zone_cards(view, ZoneKind::Command, p.id, viz_to_wire, pack, catalog);

        let lands_played = engine
            .state()
            .active_instance()
            .players
            .get(&p.id)
            .map_or(0, |ps| {
                u32::try_from(ps.turn_usage.lands_played.get().max(0)).unwrap_or(0)
            });

        out.push(PlayerView {
            seat,
            status,
            controlled_by,
            life: i32::try_from(p.life).unwrap_or(0),
            starting_life,
            counters: BTreeMap::new(),
            designations: Vec::new(),
            mana_pool,
            hand_count: p.hand_size,
            library_count: p.library_size,
            sideboard_count: 0,
            hand,
            known_hand_cards: Vec::new(),
            known_library: Vec::new(),
            battlefield,
            graveyard,
            exile,
            command,
            commander_damage_taken: BTreeMap::new(),
            turn_history: TurnHistoryFacts {
                lands_played,
                land_play_limit: 1,
                cards_drawn: 0,
                spells_cast: 0,
                noncreature_spells_cast: 0,
                creatures_died: 0,
                nonland_permanents_entered: 0,
                life_gained: 0,
                life_lost: 0,
                combat_damage_taken: 0,
                total_damage_taken: 0,
                attackers_declared_count: 0,
                descended: false,
                committed_crime: false,
            },
        });
    }
    out
}

fn player_status(engine: &MagicEngine, player: PlayerId) -> PlayerStatus {
    let Some(ps) = engine.state().active_instance().players.get(&player) else {
        return PlayerStatus::Active;
    };
    match ps.participation {
        vizier_magic::state::PlayerParticipation::Playing => PlayerStatus::Active,
        vizier_magic::state::PlayerParticipation::Lost { reason, .. } => PlayerStatus::Lost {
            reason: map_end_reason_loss(reason),
        },
        vizier_magic::state::PlayerParticipation::Conceded { .. }
        | vizier_magic::state::PlayerParticipation::Left { .. } => PlayerStatus::Lost {
            reason: LossReasonTag::Conceded,
        },
    }
}

fn collect_zone_cards(
    view: &MagicView,
    target_zone: ZoneKind,
    player: PlayerId,
    viz_to_wire: &BTreeMap<u64, ObjHandle>,
    pack: &CardPack,
    catalog: &CardCatalog,
) -> Vec<ZoneObjectView> {
    let mut out = Vec::new();
    for z in &view.zones {
        if map_zone_kind(z.kind) != target_zone {
            continue;
        }
        if let Some(owner) = z.owner
            && owner != player
        {
            continue;
        }
        for c in &z.cards {
            if c.owner != player {
                continue;
            }
            if let Some(&h) = viz_to_wire.get(&c.handle) {
                out.push(ZoneObjectView {
                    handle: h,
                    owner: player_to_seat(c.owner),
                    card: Some(card_ref_for_def(pack, catalog, c.definition)),
                    face_down: false,
                    counters: BTreeMap::new(),
                    play_permissions: Vec::new(),
                    commander_cast_count: None,
                });
            }
        }
    }
    out
}

#[expect(
    clippy::too_many_arguments,
    reason = "maps all projected permanent fields into wire PermanentView"
)]
fn build_permanent(
    engine: &MagicEngine,
    perm: &VisiblePermanent,
    handle: ObjHandle,
    oid: Option<ObjectId>,
    detail: Option<&VisiblePermanentDetail>,
    viz_to_wire: &BTreeMap<u64, ObjHandle>,
    attacking_map: &BTreeMap<ObjHandle, AttackTargetRef>,
    blocking_map: &BTreeMap<ObjHandle, Vec<ObjHandle>>,
    pack: &CardPack,
    catalog: &CardCatalog,
    viewer: Option<SeatId>,
) -> PermanentView {
    let controller = player_to_seat(perm.controller);
    let owner = player_to_seat(perm.owner);
    let is_token = matches!(perm.definition, VisiblePermanentDefinition::Token(_));
    let sees_face = !perm.face_down || viewer == Some(controller);
    let card = if sees_face {
        match perm.definition {
            VisiblePermanentDefinition::Card(def) => Some(card_ref_for_def(pack, catalog, def)),
            VisiblePermanentDefinition::Token(tdef) => {
                let name = pack
                    .catalog()
                    .tokens
                    .get(tdef.index() as usize)
                    .and_then(|t| pack.catalog().registries.card_names.get(t.name))
                    .map_or("Token", |e| e.external_id.as_str());
                Some(card_ref_for_name(catalog, name))
            }
            VisiblePermanentDefinition::FaceDown => None,
        }
    } else {
        None
    };

    let mut counters = BTreeMap::new();
    let mut summoning_sick = false;
    let mut phased_out = false;
    if let Some(d) = detail {
        summoning_sick = d.summoning_sick;
        phased_out = d.phased_out;
        for c in &d.counters {
            let n = u32::try_from(c.amount.max(0)).unwrap_or(0);
            if n > 0 {
                counters.insert(format!("counter_{}", c.kind), n);
            }
        }
    }
    let _ = viz_to_wire;

    let derived = build_characteristics(engine, oid, perm, pack);

    PermanentView {
        handle,
        owner,
        controller,
        controlled_since_turn: 0,
        card,
        copiable_card: None,
        derived,
        counters,
        modifiers_summary: Vec::new(),
        attached_to: None,
        paired_with: None,
        linked_objects: Vec::new(),
        chosen_values: Vec::new(),
        attacking: attacking_map.get(&handle).copied(),
        became_blocked: false,
        blocked_by: Vec::new(),
        blocking: blocking_map.get(&handle).cloned().unwrap_or_default(),
        dealt_first_strike_damage: false,
        band_id: None,
        tapped: perm.tapped,
        summoning_sick,
        face_down: perm.face_down,
        is_token,
        is_copy: false,
        phased_out,
        transformed: false,
        flipped: false,
        damage_marked: u32::try_from(perm.damage.max(0)).unwrap_or(0),
        deathtouch_damage_marked: false,
    }
}

fn build_characteristics(
    engine: &MagicEngine,
    oid: Option<ObjectId>,
    perm: &VisiblePermanent,
    pack: &CardPack,
) -> CharacteristicsView {
    let mut supertypes = Vec::new();
    let mut types = Vec::new();
    let mut subtypes = Vec::new();
    let mut keywords = Vec::new();
    let mut loyalty = None;
    let mut defense = None;

    if let Some(id) = oid
        && let Ok(ch) = engine.current_characteristics(id)
    {
        let reg = &pack.catalog().registries;
        for &st in ch.type_line.supertypes.as_slice() {
            if let Some(e) = reg.supertypes.get(st) {
                supertypes.push(e.external_id.clone());
            }
        }
        for &ct in ch.type_line.card_types.as_slice() {
            if let Some(e) = reg.card_types.get(ct) {
                types.push(e.external_id.clone());
            }
        }
        for &sub in ch.type_line.subtypes.as_slice() {
            if let Some(e) = reg.subtypes.get(sub) {
                subtypes.push(e.external_id.clone());
            }
        }
        for &kw in ch.keywords.as_slice() {
            if let Some(e) = reg.keywords.get(kw) {
                keywords.push(KeywordInstance::Simple {
                    name: e.external_id.to_ascii_lowercase().replace(' ', "_"),
                });
            }
        }
        loyalty = ch.loyalty.map(|v| i32::try_from(v.get()).unwrap_or(0));
        defense = ch.defense.map(|v| i32::try_from(v.get()).unwrap_or(0));
    }

    let colors = perm
        .colors
        .iter()
        .filter_map(|&c| color_symbol(c).map(str::to_owned))
        .collect();

    CharacteristicsView {
        supertypes,
        types,
        subtypes,
        colors,
        mana_cost: None,
        mana_value: 0,
        power: perm.power.map(|v| i32::try_from(v).unwrap_or(0)),
        toughness: perm.toughness.map(|v| i32::try_from(v).unwrap_or(0)),
        loyalty,
        defense,
        keywords,
    }
}

fn build_stack(
    engine: &MagicEngine,
    view: &MagicView,
    viz_proj: &ViewerProjection,
    viz_to_wire: &BTreeMap<u64, ObjHandle>,
    viewer_state: &mut ViewerStreamState,
    pack: &CardPack,
    catalog: &CardCatalog,
) -> (Vec<StackItemView>, Vec<LkiObjectView>) {
    let viewer = viewer_state.viewer();
    let mut stack = Vec::with_capacity(view.stack.len());
    let mut lki_objects = Vec::new();
    let stack_len = view.stack.len();

    for (idx, item) in view.stack.iter().rev().enumerate() {
        let Some(&handle) = viz_to_wire.get(&item.handle) else {
            continue;
        };
        let kind = match item.object_kind {
            Some(VisibleStackObjectKind::Spell) | None => StackItemKind::Spell,
            Some(VisibleStackObjectKind::ActivatedAbility) => StackItemKind::ActivatedAbility,
            Some(
                VisibleStackObjectKind::TriggeredAbility
                | VisibleStackObjectKind::ReflexiveTriggeredAbility,
            ) => StackItemKind::TriggeredAbility,
        };
        let controller = player_to_seat(item.controller);
        let owner = player_to_seat(item.owner);
        let sees_card = !item.face_down || viewer == Some(controller);
        let card = if sees_card {
            item.definition
                .or(item.source_definition)
                .map(|def| card_ref_for_def(pack, catalog, def))
        } else {
            None
        };

        let mut source_handle = if kind == StackItemKind::Spell {
            None
        } else {
            item.source.and_then(|sh| viz_to_wire.get(&sh).copied())
        };
        if kind != StackItemKind::Spell
            && source_handle.is_none()
            && let Some(src_viz) = item.source
        {
            let src_oid = viz_proj
                .resolve(src_viz)
                .unwrap_or_else(|| ObjectId::from_parts(u32::try_from(src_viz).unwrap_or(0), 0));
            let lki_h = viewer_state.handle_for(ObjKey {
                slot: src_oid.slot,
                generation: src_oid.generation,
                zone_group: 99,
                shuffle_epoch: 0,
            });
            source_handle = Some(lki_h);
            lki_objects.push(LkiObjectView {
                handle: lki_h,
                last_zone: ZoneKind::Battlefield,
                owner,
                controller,
                card: item
                    .source_definition
                    .map(|def| card_ref_for_def(pack, catalog, def)),
                derived: CharacteristicsView::default(),
                counters: BTreeMap::new(),
            });
        }

        let targets: Vec<TargetBinding> = item
            .targets
            .iter()
            .enumerate()
            .filter_map(|(tidx, &vt)| {
                let tref = match vt {
                    VisibleTarget::Player(p) => TargetRef::Player {
                        seat: player_to_seat(p),
                    },
                    VisibleTarget::Handle(vh) => TargetRef::Object {
                        handle: *viz_to_wire.get(&vh)?,
                    },
                    VisibleTarget::Team(_) => return None,
                };
                Some(TargetBinding {
                    slot_id: u16::try_from(tidx).unwrap_or(0),
                    target: tref,
                })
            })
            .collect();

        let _ = engine;
        stack.push(StackItemView {
            handle,
            position_from_top: u32::try_from(idx).unwrap_or(0),
            position_from_bottom: u32::try_from(stack_len.saturating_sub(1 + idx)).unwrap_or(0),
            kind,
            controller,
            owner,
            card,
            source_handle,
            ability_ordinal: None,
            ability_text: None,
            cast_method: if kind == StackItemKind::Spell {
                Some(CastMethodTag::Normal)
            } else {
                None
            },
            modes_chosen: Vec::new(),
            x_value: item
                .variables
                .first()
                .map(|v| u32::try_from(v.value.get().max(0)).unwrap_or(0)),
            targets,
            divisions: Vec::new(),
            paid_choices: Vec::new(),
        });
    }

    (stack, lki_objects)
}
