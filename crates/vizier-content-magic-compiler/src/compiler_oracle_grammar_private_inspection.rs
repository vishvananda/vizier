//! Lower a private observation as an independent operation.
use oracle_ir_grammar::model::ir::{
    self, EventZone, ObjectFilter, ObjectKind, ObjectSet, Operation, PlayerRef, PlayerSet,
    TargetKind, ZoneScope,
};
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

use crate::ability_spec::{TargetSpec, one, spell_effects};
use crate::{AbilityAst, EffectPlayer, EffectSpec, InspectionSubject, TargetSpecPredicate};

use super::super::{
    Lowered, activation, face_down_creature_target, first_target, is_source_entry,
    single_announced_target, single_operation, single_target, unannounced,
};
use super::{Library, top};

pub(in super::super) fn effect(
    announcement: &ir::Announcement,
    operation: &Operation,
) -> Option<(Vec<TargetSpec>, InspectionSubject)> {
    let Operation::LookAt {
        player: PlayerRef::AbilityController,
        objects,
    } = operation
    else {
        return None;
    };
    if let Some((owner, count)) = top(objects) {
        let count = u16::try_from(count).ok()?;
        if !(1..=MAXIMUM_BOUNDED_ITEMS).contains(&count) {
            return None;
        }
        let (owner, targets) = match owner {
            Library::Controller if unannounced(announcement) => {
                (EffectPlayer::AbilityController, Vec::new())
            }
            Library::Target => (EffectPlayer::Target, vec![player_target(announcement)?]),
            Library::Controller => return None,
        };
        return Some((targets, InspectionSubject::LibraryTop { owner, count }));
    }
    if first_target(objects) && face_down_creature_target(single_target(announcement)?) {
        return Some((
            vec![one(TargetSpecPredicate::FaceDownCreature)],
            InspectionSubject::TargetObject,
        ));
    }
    let ObjectSet::Zone {
        scope:
            ZoneScope::Players {
                players:
                    PlayerSet::One(PlayerRef::Target {
                        slot: ir::TargetSlot(0),
                        index: 0,
                    }),
                zone: EventZone::Hand,
            },
        kind: ObjectKind::Card,
        filter: ObjectFilter::Any,
    } = objects
    else {
        return None;
    };
    Some((
        vec![player_target(announcement)?],
        InspectionSubject::TargetHand { random_card: false },
    ))
}

pub(super) fn player_target(announcement: &ir::Announcement) -> Option<TargetSpec> {
    let target = single_announced_target(announcement)?;
    if target.kind != TargetKind::Player || !matches!(target.filter, ObjectFilter::Any) {
        return None;
    }
    Some(one(match target.players.as_ref()? {
        PlayerSet::All => TargetSpecPredicate::Player,
        PlayerSet::OpponentsOf(PlayerRef::AbilityController) => TargetSpecPredicate::OpponentPlayer,
        _ => return None,
    }))
}

fn mechanic(subject: InspectionSubject) -> &'static str {
    match subject {
        InspectionSubject::TargetHand { .. } => "knowledge.inspect_hand",
        InspectionSubject::TargetObject => "knowledge.inspect_target_object",
        InspectionSubject::LibraryTop { .. } => "zone.library_top_look",
    }
}

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    let (targets, subject) = effect(announcement, single_operation(body)?)?;
    let syntax = match subject {
        InspectionSubject::TargetHand { .. } => "spell.look_at_target_hand",
        InspectionSubject::TargetObject => "spell.look_at_target_object",
        InspectionSubject::LibraryTop { .. } => "spell.look_at_library_top",
    };
    let mechanic = mechanic(subject);
    Some((
        spell_effects(targets, vec![EffectSpec::Inspect(subject)], None),
        syntax,
        mechanic,
    ))
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let (targets, subject) = effect(announcement, single_operation(body)?)?;
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    let syntax = match subject {
        InspectionSubject::TargetHand { .. } => "activated.look_at_target_hand",
        InspectionSubject::TargetObject => "activated.look_at_target_object",
        InspectionSubject::LibraryTop {
            owner: EffectPlayer::Target,
            count: 3,
        } => "activated.look_top_three",
        InspectionSubject::LibraryTop { .. } => "activated.look_at_library_top",
    };
    let mechanic = mechanic(subject);
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets,
            mode_choice: None,
            effects: vec![EffectSpec::Inspect(subject)],
            duration: None,
        },
        syntax,
        mechanic,
    ))
}

pub(in super::super) fn source_entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let (inspection_targets, subject) = effect(announcement, single_operation(body)?)?;
    let mechanic = mechanic(subject);
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(
        None,
        None,
        vec![EffectSpec::Inspect(subject)],
    );
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    *targets = inspection_targets;
    Some((ast, "trigger.source_entry_private_inspection", mechanic))
}
