use super::*;
use crate::state::{DecisionValue, ManaKind, ZoneKind};
use crate::{
    CardPack, MagicEngine, ObjectGroupChoiceKind, PuzzleCard, PuzzleSetup,
    VisibleObjectGroupDecision, VisibleValueDecision,
};
use std::collections::BTreeMap;
use vizier_content_magic::CardNameId;
use vizier_core::{DecisionId, MatchId, StateRevision};

fn context() -> Context {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/unlimited-playtest.vzc"
    )))
    .unwrap();
    let source = pack.id_for_name("Sol Ring").unwrap();
    let engine = MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [92; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition: source,
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    Context::from_engine(&engine, &BTreeMap::new(), PlayerId(1)).unwrap()
}

#[test]
fn explicit_scalar_binding_keeps_membership_player_and_fences_without_a_search_cutoff() {
    let mut context = context();
    // This is a binding-contract domain, not a claim about the fixture's card
    // catalog. The paired named-card cases exercise an actual permitted domain.
    let candidates =
        (0..u32::try_from(crate::MAX_SIMULATION_ACTIONS).expect("bounded action count") + 32)
            .map(|index| DecisionValue::CardName(CardNameId::from_index(index)))
            .collect::<Vec<_>>();
    let value = *candidates.last().unwrap();
    context.view.value_choice = Some(VisibleValueDecision {
        id: DecisionId(13),
        revision: StateRevision(2),
        subject: PlayerId(1),
        authority: PlayerId(1),
        candidates,
        labels: Vec::new(),
    });
    let command = MagicCommand::ChooseValue {
        decision_id: DecisionId(13),
        decision_revision: StateRevision(2),
        value,
    };
    assert!(
        matches!(bind(&context, PlayerId(1), &command).unwrap().kind, Kind::ChooseScalar(chosen) if chosen == value)
    );
    assert_eq!(
        bind(&context, PlayerId(2), &command),
        Err(SimulationError::InvalidAction)
    );
    for (decision_id, decision_revision, value) in [
        (DecisionId(14), StateRevision(2), value),
        (DecisionId(13), StateRevision(1), value),
        (DecisionId(13), StateRevision(2), DecisionValue::Bool(true)),
    ] {
        assert_eq!(
            bind(
                &context,
                PlayerId(1),
                &MagicCommand::ChooseValue {
                    decision_id,
                    decision_revision,
                    value
                }
            ),
            Err(SimulationError::InvalidAction)
        );
    }
}

#[test]
fn cancelable_groups_bind_and_enumerate_the_current_fence() {
    let mut context = context();
    context.view.object_group = Some(VisibleObjectGroupDecision {
        id: DecisionId(15),
        revision: StateRevision(3),
        subject: PlayerId(1),
        authority: PlayerId(1),
        cancelable: true,
        prompt: String::new(),
        kind: ObjectGroupChoiceKind::LibrarySelection,
        minimum: 0,
        maximum: 0,
        ordered: false,
        candidates: Vec::new(),
        prior_selections: Vec::new(),
        mulligan_again_available: None,
    });
    let command = MagicCommand::DecisionCancellation {
        decision_id: DecisionId(15),
        decision_revision: StateRevision(3),
    };
    assert_eq!(
        bind(&context, PlayerId(1), &command).unwrap().kind,
        Kind::CancelChoice
    );
    let answers =
        super::super::simulation_actions::context_actions(&context, PlayerId(1), 1).unwrap();
    assert_eq!(answers.actions[0].kind, Kind::CancelChoice);
    assert!(!answers.enumeration_complete);
    context.view.object_group.as_mut().unwrap().revision = StateRevision(4);
    assert_eq!(
        bind(&context, PlayerId(1), &command),
        Err(SimulationError::InvalidAction)
    );
    context.view.object_group.as_mut().unwrap().cancelable = false;
    assert_eq!(
        bind(&context, PlayerId(1), &command),
        Err(SimulationError::InvalidAction)
    );
    let group = context.view.object_group.as_mut().unwrap();
    group.revision = StateRevision(3);
    group.cancelable = true;
    group.authority = PlayerId(2);
    assert_eq!(
        bind(&context, PlayerId(1), &command),
        Err(SimulationError::InvalidAction)
    );
}

#[test]
fn manual_mana_choices_bind_only_the_current_source_and_ordinal() {
    let mut context = context();
    let offer = context
        .view
        .actions
        .iter()
        .find(|offer| offer.kind == VisibleActionKind::ActivateManaAbility)
        .unwrap()
        .clone();
    let source = context.handle(offer.source.unwrap()).unwrap();
    let ordinal = offer.ability_ordinal.unwrap();
    // Fixed-output abilities are offered without a selected kind. Test the
    // fixed-choice contract explicitly, then the unselected contract below.
    context
        .view
        .actions
        .iter_mut()
        .filter(|offer| offer.kind == VisibleActionKind::ActivateManaAbility)
        .for_each(|offer| offer.mana_kind = Some(ManaKind::Colorless.into()));
    let kind = |source, ordinal, mana| Kind::ActivateMana {
        source,
        ordinal,
        mana,
        accepted: None,
    };
    assert_eq!(
        validate_offer(
            &context,
            &kind(source, ordinal, Some(ManaKind::Colorless.into()))
        ),
        Ok(())
    );
    assert_eq!(
        validate_offer(
            &context,
            &kind(source, ordinal, Some(ManaKind::Blue.into()))
        ),
        Err(SimulationError::InvalidAction)
    );
    // An offer without a fixed kind lets production validate the chosen mana.
    context
        .view
        .actions
        .iter_mut()
        .filter(|offer| offer.kind == VisibleActionKind::ActivateManaAbility)
        .for_each(|offer| offer.mana_kind = None);
    assert_eq!(
        validate_offer(
            &context,
            &kind(source, ordinal, Some(ManaKind::Blue.into()))
        ),
        Ok(())
    );
    assert_eq!(
        validate_offer(
            &context,
            &kind(source, ordinal + 1, Some(ManaKind::Blue.into()))
        ),
        Err(SimulationError::InvalidAction)
    );
    assert_eq!(
        validate_offer(
            &context,
            &kind(
                crate::AnalysisHandle(u64::MAX),
                ordinal,
                Some(ManaKind::Blue.into())
            )
        ),
        Err(SimulationError::InvalidAction)
    );
}
