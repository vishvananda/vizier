//! A spell whose announced shape depends on how it is cast (rule 601.2b).
//!
//! Each form keeps its own targets, program, token definitions, contributions
//! and object choice, as a mode does. Every other fact of the spell is the
//! same in both forms.
use super::frame::{CastingForm, NodeAbility, NodeBody, NodeMode, NodeModes};

/// Give `normal` the two forms. Return nothing if a fact outside the forms
/// differs. The work is linear in the two bodies.
pub(super) fn two_forms(
    mut normal: NodeBody,
    mut other: NodeBody,
    form: CastingForm,
) -> Option<NodeBody> {
    let branch = matches!(form, CastingForm::Branch(_));
    // All facts outside the modes are shared by both spell forms.
    let ordinary = NodeMode {
        targets: normal.targets.clone(),
        object_choice: normal.object_choice.take(),
        land_return: normal.land_return.take(),
        tokens: std::mem::take(&mut normal.tokens),
        program: normal.program.clone(),
        continuous: normal.continuous.clone(),
        reads_event_object: false,
        event_player: None,
    };
    let changed = NodeMode {
        targets: std::mem::replace(&mut other.targets, normal.targets.clone()),
        object_choice: other.object_choice.take(),
        land_return: other.land_return.take(),
        tokens: std::mem::take(&mut other.tokens),
        program: std::mem::replace(&mut other.program, normal.program.clone()),
        continuous: std::mem::replace(&mut other.continuous, normal.continuous.clone()),
        reads_event_object: false,
        event_player: None,
    };
    // Revelation is checked and emitted inside an instruction-bound search.
    // It can differ across the forms (e.g. a hidden unrestricted search).
    if normal.instruction_library_search && other.instruction_library_search {
        normal.revealed_hand_library = false;
        other.revealed_hand_library = false;
    }
    // Each form owns its continuous programs. The keyword table indexes
    // grants from either form, including a grant removed by cleave.
    if branch || matches!(form, CastingForm::Cleave(_)) {
        let mut seen = std::collections::HashSet::new();
        normal.keywords.append(&mut other.keywords);
        normal.keywords.retain(|keyword| seen.insert(*keyword));
        other.keywords.clone_from(&normal.keywords);
    }
    if branch {
        normal.keyword_actions.append(&mut other.keyword_actions);
        other.keyword_actions.clone_from(&normal.keyword_actions);
        normal.uses_attached_object |= other.uses_attached_object;
        other.uses_attached_object = normal.uses_attached_object;
        // A search belongs to the form that makes it, as to a mode.
        for body in [&mut normal, &mut other] {
            body.instruction_library_search = false;
            body.preselected_library = false;
            body.single_library_search = false;
            body.revealed_hand_library = false;
        }
    }
    // The engine links one created trigger to the whole ability. One form is
    // chosen, so the other cannot create a second one beside it.
    let watcher = if branch {
        let first = normal.scheduled.take_if(|part| part.is_created_watch());
        let second = other.scheduled.take_if(|part| part.is_created_watch());
        if first.is_some() && second.is_some() && first != second {
            return None;
        }
        first.or(second)
    } else {
        None
    };
    if normal != other {
        return None;
    }
    if watcher.is_some() {
        normal.scheduled = watcher;
    }
    // As for modes, the engine finds the contributions of a form by the
    // program of the form.
    if branch {
        normal.continuous.clear();
    }
    // A staged inspection belongs exclusively to the chosen form.
    if ordinary.object_choice.is_some() || changed.object_choice.is_some() {
        normal.targets = Vec::new();
        normal.program = super::emit::Emitter::default().finish(normal.program.kind);
    }
    normal.modes = Some(NodeModes {
        decision: super::frame::NodeModeDecision::default(),
        unchosen: None,
        commander_both: false,
        distinct_players: false,
        maximum_condition: None,
        minimum: 1,
        maximum: 1,
        allow_repetition: false,
        entwine: None,
        escalate: None,
        casting_form: Some(form),
        spree_costs: Vec::new(),
        weights: Vec::new(),
        modes: vec![ordinary, changed],
    });
    Some(normal)
}

/// Whether the two bodies of a casting branch can be one program. They cannot
/// if the announcement or a fact beside the program differs.
pub(super) fn differ_beside_program(unpaid: &NodeBody, paid: &NodeBody) -> bool {
    unpaid.targets != paid.targets
        || unpaid.object_choice.is_some()
        || paid.object_choice.is_some()
        || unpaid.land_return != paid.land_return
        || unpaid.scheduled != paid.scheduled
        || unpaid.instruction_library_search
        || paid.instruction_library_search
        || (!unpaid.continuous.is_empty()
            && !paid.continuous.is_empty()
            && unpaid.continuous != paid.continuous)
}

/// The engine holds these for the whole spell, so no form can own one.
pub(super) fn has_shared_procedure(body: &NodeBody) -> bool {
    body.modes.is_some()
        || body.number_choice.is_some()
        || body.payment.is_some()
        || body.payment_preparation.is_some()
        || body.payment_branches.is_some()
        || body.payment_alternate.is_some()
        || body
            .scheduled
            .as_ref()
            .is_some_and(|part| {
                // Each form may supply a different count to the same
                // scheduled ability. two_forms checks equality of the child.
                !part.is_created_watch()
                    && vizier_content_magic::scheduled_count::schedule(&body.program).is_none()
            })
        || !body.continuous_grants.is_empty()
        || body.controller_sacrifice.is_some()
        // The found cards of a library search are the choice of that form.
        || body.preselected_library
            && !body
                .object_choice
                .as_ref()
                .is_some_and(|choice| super::cast_branch::searches_library(choice))
        || body.optional_resolution
        || body.subgame.is_some()
        || !body.additional_costs.is_empty()
        || !body.resolution_objects.is_empty()
        || !body.emblem.is_empty()
        || body.effect_body.is_some()
}

/// The body of a spell, or nothing for another ability.
pub(super) fn body(ability: NodeAbility) -> Option<NodeBody> {
    if let NodeAbility::Spell(body) = ability {
        Some(body)
    } else {
        None
    }
}
