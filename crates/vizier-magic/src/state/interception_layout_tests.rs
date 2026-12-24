use vizier_content_magic::ProgramId;
use vizier_core::{DeterministicRng, MatchId, PlayerId};
use vizier_rules::ProposalKind;

use super::*;
use crate::state::{
    CauseRef, CommittedEvent, Duration, EffectState, EventApplyError, EventProvenance, GameInt,
    MagicEventKind, MagicState, PreventionEffect, ReplacementClassId, ReplacementEffect, RuleTag,
    RulesSource, StateValidationError, Timestamp, VisibilityScope, apply_committed_batch,
};

fn create(
    state: &mut MagicState,
    kind: EffectKind,
    captured: Vec<TypedValue>,
) -> Result<(), EventApplyError> {
    let effect = EffectState {
        id: state.effects().next_ids(1).expect("effect id")[0],
        game: state.root_game,
        flow: None,
        source: RulesSource::Rule(RuleTag(44)),
        controller: None,
        created_at: Timestamp(1),
        duration: Duration::Permanent,
        program: ProgramId::from_index(0),
        kind,
        captured,
    };
    let event = CommittedEvent {
        sequence: state.next_event,
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(44)),
            cause: CauseRef::Rule(RuleTag(44)),
            parent: None,
            transaction: state.next_transaction,
        },
        visibility: VisibilityScope::Public,
        kind: MagicEventKind::EffectCreated(Box::new(effect)),
    };
    apply_committed_batch(state, &[event])
}

fn state() -> MagicState {
    let match_id = MatchId([47; 16]);
    let rng = DeterministicRng::new(match_id, [48; 32], 0).snapshot();
    MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("state")
}

#[test]
fn object_damage_prevention_owns_one_exact_object_capture() {
    let kind: EffectKind = EffectKind::Prevention(PreventionEffect {
        proposal_kind: ProposalKind::Damage,
        predicate: Some(crate::state::OBJECT_DAMAGE_PREVENTION_PREDICATE),
        priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
        shield: GameInt::new(i64::MAX),
    });
    let captures: Vec<TypedValue> = vec![TypedValue::Object(crate::state::ObjectReference::Live(
        vizier_core::ObjectId::from_parts(13, 1),
    ))];
    assert!(interception_captures_match(&kind, &captures));
    assert!(!interception_captures_match(&kind, &captures[..0]));
    assert!(!interception_captures_match(
        &kind,
        &[TypedValue::<crate::state::ObjectReference>::Player(
            PlayerId(1)
        )]
    ));
    assert!(!interception_captures_match(
        &kind,
        &[captures[0].clone(), captures[0].clone()]
    ));
    let EffectKind::Prevention(mut foreign) = kind else {
        unreachable!()
    };
    foreign.priority = ReplacementClassId(u32::MAX);
    let foreign: EffectKind = EffectKind::Prevention(foreign);
    assert!(interception_layout(&foreign).is_none());
}

#[test]
fn produced_interception_layouts_reject_other_capture_shapes() {
    let locked = || {
        EffectKind::Prevention(PreventionEffect {
            proposal_kind: ProposalKind::Damage,
            predicate: Some(LOCKED_DAMAGE_PREVENTION_PREDICATE),
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            shield: GameInt::new(2),
        })
    };
    let mut valid = state();
    create(&mut valid, locked(), vec![TypedValue::Player(PlayerId(1))]).expect("locked shield");
    assert_eq!(
        create(
            &mut state(),
            locked(),
            vec![TypedValue::Integer(GameInt::new(1))]
        ),
        Err(EventApplyError::State(StateValidationError::InvalidEffect))
    );

    // A regeneration shield names the permanent it protects, not a player.
    let regeneration = EffectKind::Replacement(ReplacementEffect {
        proposal_kind: ProposalKind::ZoneMove,
        predicate: Some(REGENERATION_DESTROY_PREDICATE),
        priority: REGENERATION_REPLACEMENT_CLASS,
        remaining: Some(GameInt::new(1)),
    });
    assert!(!interception_captures_match(
        &regeneration,
        &[TypedValue::<crate::state::ObjectReference>::Player(
            PlayerId(1)
        )]
    ));
    assert_eq!(
        create(
            &mut state(),
            regeneration,
            vec![TypedValue::Player(PlayerId(1))]
        ),
        Err(EventApplyError::State(StateValidationError::InvalidEffect))
    );

    // A pair with no producer is left to its family checks, but has no layout
    // to disclose.
    let generic = EffectKind::Replacement(ReplacementEffect {
        proposal_kind: ProposalKind::LifeChange,
        predicate: None,
        priority: ReplacementClassId(1),
        remaining: Some(GameInt::new(1)),
    });
    assert_eq!(interception_layout(&generic), None);
    create(&mut state(), generic, Vec::new()).expect("generic replacement");
}
