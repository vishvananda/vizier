use std::sync::OnceLock;

use serde_json::{Value, json};
use vizier_core::PlayerId;
use vizier_magic::{
    CardPack, PlayerView, SemanticObjectReference, SemanticPendingSubject, SemanticReferenceTarget,
    VisibleActionKind, VisibleTarget, state::ZoneKind,
};

use super::{Scenario, permanent_name};

static ENABLED: OnceLock<bool> = OnceLock::new();

fn enabled() -> bool {
    *ENABLED.get_or_init(|| std::env::var_os("VIZIER_SCENARIO_TRANSCRIPT").is_some())
}

pub(super) fn begin(path: &std::path::Path) {
    if enabled() {
        eprintln!("DECISION_SCENARIO {}", json!(path));
    }
}

pub(super) fn record(scenario: &mut Scenario, at: &str) {
    if !enabled() {
        return;
    }
    let pack = scenario.engine.card_pack().clone();
    let mut seats = serde_json::Map::new();
    for &seat in scenario.seats {
        let value = scenario
            .read_recipient(seat, |recipient| observation(recipient, &pack))
            .unwrap_or_else(|error| json!({"exportError": error.to_string()}));
        seats.insert(seat_id(seat), value);
    }
    eprintln!("DECISION_TRACE {}", json!({"at": at, "seats": seats}));
}

fn seat_id(player: PlayerId) -> String {
    char::from(b'A' + u8::try_from(player.0.saturating_sub(1)).unwrap_or(0)).to_string()
}

fn target(value: &VisibleTarget) -> Value {
    match value {
        VisibleTarget::Player(player) => json!({"player": seat_id(*player)}),
        VisibleTarget::Handle(handle) => json!({"object": handle.to_string()}),
        VisibleTarget::Team(team) => json!({"team": team}),
    }
}

fn observation(recipient: &PlayerView, pack: &CardPack) -> Value {
    let view = recipient.view();
    let graph = recipient.recipient().graph();
    let name = |handle| {
        view.zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .find(|card| card.handle == handle)
            .and_then(|card| pack.name_for_definition(card.definition))
            .map(std::borrow::Cow::Borrowed)
            .or_else(|| {
                view.battlefield
                    .iter()
                    .find(|row| row.handle == handle)
                    .and_then(|row| permanent_name(recipient, pack, row))
            })
    };
    let seat = seat_id(view.viewer);
    let decision = if let Some(d) = &view.mode {
        json!({"kind": "modes", "seat": seat, "id": d.id.0, "min": d.minimum, "max": d.maximum,
            "options": d.modes.iter().map(|mode| json!({"mode": mode.0, "label": d.labels.get(&mode.0)})).collect::<Vec<_>>(),
            "repeat": d.allow_repetition, "cancellable": d.cancelable})
    } else if let Some(d) = &view.decision {
        json!({"kind": "targets", "seat": seat, "id": d.id.0,
            "groups": d.groups.iter().map(|group| json!({
                "min": group.minimum, "max": group.maximum,
                "options": group.candidates.iter().map(target).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(), "cancellable": d.cancelable})
    } else if let Some(d) = &view.payment {
        json!({"kind":"payment", "seat":seat, "id":d.id.0, "cancellable":d.cancelable,
            "options":d.sources.iter().map(|source| json!({
                "id":source.id, "source":source.source.and_then(name), "output":source.output
            })).collect::<Vec<_>>()})
    } else if let Some(d) = &view.object_group {
        let kind = if d.kind == vizier_magic::ObjectGroupChoiceKind::OpeningHandBottom {
            "putBack"
        } else {
            "cards"
        };
        json!({"kind":kind,"seat":seat,"id":d.id.0,"min":d.minimum,"max":d.maximum,
            "ordered":d.ordered,"options":d.candidates.iter().map(|handle| name(*handle)).collect::<Vec<_>>()})
    } else if let Some(d) = &view.variable {
        json!({"kind":"number","seat":seat,"id":d.id.0})
    } else if view
        .actions
        .iter()
        .any(|action| action.kind == VisibleActionKind::KeepOpeningHand)
    {
        json!({"kind":"mulligan","seat":seat})
    } else if view
        .actions
        .iter()
        .any(|action| action.kind == VisibleActionKind::PlayFirst)
    {
        json!({"kind":"playDraw","seat":seat})
    } else if view.priority.holder == Some(view.viewer)
        && view
            .actions
            .iter()
            .any(|action| action.kind == VisibleActionKind::PassPriority)
    {
        json!({"kind":"priority","seat":seat,"options":view.actions.iter().filter(|action| action.kind != VisibleActionKind::Concede).map(|action| {
            let kind = match action.kind {
                VisibleActionKind::PassPriority => "pass",
                VisibleActionKind::PlayLand => "playLand",
                VisibleActionKind::CastSpell => "cast",
                VisibleActionKind::ActivateManaAbility => "activateMana",
                _ => "other",
            };
            json!({"kind":kind,"id":action.id,"source":action.source.and_then(name)})
        }).collect::<Vec<_>>()})
    } else if let Some(authority) = graph
        .decision_control
        .filter(|_| graph.pending)
        .map(|control| control.authority)
        .or(view.priority.holder)
        .filter(|player| *player != view.viewer)
    {
        json!({"kind":"waiting","seat":seat_id(authority)})
    } else {
        Value::Null
    };
    let pending = graph
        .pending_modes
        .as_ref()
        .map(|row| (row.subject, None))
        .or_else(|| {
            graph
                .pending_targets
                .as_ref()
                .map(|row| (row.subject, Some(&row.announcement)))
        })
        .or_else(|| {
            graph
                .pending_payment
                .as_ref()
                .map(|row| (row.subject, Some(&row.announcement)))
        });
    let proposal = pending.and_then(|(subject, announcement)| {
        let handle = match subject {
            SemanticPendingSubject::Cast(handle)
            | SemanticPendingSubject::CastBack(handle)
            | SemanticPendingSubject::CastFace { source: handle, .. } => handle,
            _ => return None,
        };
        let card = name(handle.0)?;
        let choices = announcement.and_then(|row| row.choices.as_ref());
        let modes = choices.map(|row| row.modes.iter().map(|mode| mode.0).collect::<Vec<_>>());
        let targets = announcement
            .into_iter()
            .flat_map(|row| row.target_groups.iter().flatten())
            .map(|item| match item {
                SemanticReferenceTarget::Player(player) => json!({"player":seat_id(*player)}),
                SemanticReferenceTarget::Object(SemanticObjectReference::Present(handle)) => {
                    json!({"object":handle.0.to_string()})
                }
                SemanticReferenceTarget::Object(SemanticObjectReference::Snapshot(handle)) => {
                    json!({"snapshot":format!("{handle:?}")})
                }
                SemanticReferenceTarget::Team(team) => json!({"team":team.0}),
            })
            .collect::<Vec<_>>();
        Some(json!({"card":card,"modes":modes,"targets":targets}))
    });
    let facts = view.players.iter().map(|player| {
        let id = seat_id(player.id);
        let battlefield = view.battlefield.iter().filter(|row| row.controller == player.id)
            .filter_map(|row| permanent_name(recipient, pack, row)).collect::<Vec<_>>();
        let graveyard = view.zones.iter()
            .filter(|zone| zone.kind == ZoneKind::Graveyard && zone.owner == Some(player.id))
            .flat_map(|zone| &zone.cards)
            .filter_map(|card| pack.name_for_definition(card.definition)).collect::<Vec<_>>();
        (id, json!({"handCount":player.hand_size,"libraryCount":player.library_size,"life":player.life,
            "hand":player.hand.iter().filter_map(|card| pack.name_for_definition(card.definition)).collect::<Vec<_>>(),
            "battlefield":battlefield,"graveyard":graveyard}))
    }).collect::<serde_json::Map<_, _>>();
    let stack = view
        .stack
        .iter()
        .rev()
        .map(|row| {
            let modes = graph
                .stack
                .iter()
                .find(|entry| entry.object.0 == row.handle)
                .and_then(|entry| entry.references.choices.as_ref())
                .map(|choices| choices.modes.iter().map(|mode| mode.0).collect::<Vec<_>>());
            json!({
                "card": row.definition.and_then(|card| pack.name_for_definition(card)),
                "targets": row.targets.iter().map(target).collect::<Vec<_>>(),
                "modes": modes,
            })
        })
        .collect::<Vec<_>>();
    let wire = vizier_magic_wire::encode_player_view(recipient)
        .map(|bytes| json!([{"playerView":bytes}]))
        .unwrap_or_else(|error| json!({"exportError":format!("{error:?}")}));
    let can_concede = view
        .actions
        .iter()
        .any(|action| action.kind == VisibleActionKind::Concede);
    let mut facts = json!({"players":facts,"stack":stack,"canConcede":can_concede,
        "winners":view.terminal.as_ref().map(|terminal|terminal.winners.iter().map(|&seat|seat_id(seat)).collect::<Vec<_>>())});
    if let Some(proposal) = proposal {
        facts["proposal"] = proposal;
    }
    json!({"decision":decision, "facts":facts, "nativeWire":wire})
}
