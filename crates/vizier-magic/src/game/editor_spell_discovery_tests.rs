use super::*;
use crate::{EditorSpellChoices, EditorSpellDiscovery, EditorSpellUnavailable};

fn discover(draft: &PositionDraft, recipe: &EditorSpell) -> EditorSpellChoices {
    let before = draft.engine().serialization_record();
    let result = draft.discover_spell(draft.revision(), recipe).unwrap();
    assert_eq!(draft.engine().serialization_record(), before);
    let EditorSpellDiscovery::Choices(choices) = result else {
        panic!("available spell");
    };
    choices
}

#[test]
fn discovery_exposes_cost_and_targets_without_creating_a_card_or_history() {
    let source = source();
    let draft = source.begin_position_edit().unwrap();
    let mut spell = recipe(&source, "Editor Renewal");
    spell.targets.clear();
    spell.paid_mana.clear();
    let choices = discover(&draft, &spell);
    assert!(!choices.needs_modes && !choices.needs_x);
    assert!(choices.modes.is_none() && choices.x.is_none());
    assert_eq!(choices.mana_options.as_ref().unwrap().len(), 1);
    let group = &choices.targets.as_ref().unwrap()[0];
    assert_eq!((group.id, group.minimum, group.maximum), (1, 1, 1));
    assert_eq!(
        group.legal_targets,
        [Target::Player(PlayerId(1)), Target::Player(PlayerId(2))]
    );
    assert_eq!(
        choices.validation_error,
        Some(PositionEditError::InvalidSpellPayment)
    );
    assert_eq!(discover(&draft, &spell), choices);
    assert!(draft.engine().stack_objects().is_empty());
    assert_eq!(draft.revision(), 0);
    assert_eq!(
        discover(&draft, &recipe(&source, "Editor Renewal")).validation_error,
        None
    );
}

#[test]
fn discovery_waits_for_modes_and_x_and_uses_the_declared_payment_not_current_mana() {
    let source = source();
    let draft = source.begin_position_edit().unwrap();
    let mut modal = recipe(&source, "Healing Salve");
    modal.paid_mana = vec![mana(ManaKind::White, 1)];
    let options = discover(&draft, &modal);
    assert!(options.needs_modes && options.targets.is_none());
    let modes = options.modes.unwrap();
    assert_eq!((modes.minimum, modes.maximum), (1, 1));
    modal.modes = vec![modes.modes[0]];
    assert_eq!(discover(&draft, &modal).validation_error, None);
    modal.modes = vec![ModeId(u32::MAX)];
    assert!(discover(&draft, &modal).needs_modes);

    let mut variable = recipe(&source, "Disintegrate");
    let options = discover(&draft, &variable);
    assert!(options.needs_x && options.targets.is_none() && options.mana_options.is_none());
    assert_eq!(options.x.unwrap().maximum, i64::MAX.into());
    variable.x = Some(3_i64.into());
    variable.paid_mana = vec![mana(ManaKind::Red, 1), mana(ManaKind::Blue, 3)];
    let options = discover(&draft, &variable);
    assert!(!options.needs_x);
    assert_eq!(options.validation_error, None);
    assert!(
        options.mana_options.unwrap()[0]
            .contains(&crate::state::ManaRequirement::Generic(3_i64.into()))
    );
    assert!(draft.engine().player(PlayerId(2)).unwrap().mana.is_empty());
    variable.x = Some((-1_i64).into());
    assert!(discover(&draft, &variable).needs_x);
}

#[test]
fn discovery_division_contract_and_ready_state_match_real_construction() {
    let source = source();
    let draft = source.begin_position_edit().unwrap();
    let mut spell = recipe(&source, "Editor Division");
    spell.paid_mana = vec![mana(ManaKind::Red, 5)];
    let options = discover(&draft, &spell);
    let division = options.division.unwrap();
    assert_eq!(
        (division.group, division.total, division.allow_empty),
        (1, 4_i64.into(), true)
    );
    assert_eq!(
        options.validation_error,
        Some(PositionEditError::InvalidSpellChoices)
    );
    spell.targets[0].divisions = vec![4];
    assert_eq!(discover(&draft, &spell).validation_error, None);
    let mut candidate = draft.clone();
    candidate
        .apply(0, &[PositionEdit::ConstructSpell(spell)])
        .unwrap();
    assert_eq!(
        resolve_and_restore(&candidate)
            .player(PlayerId(2))
            .unwrap()
            .life,
        16_i64.into()
    );
}

#[test]
fn discovery_tracks_existing_stack_incarnations_and_refuses_stale_revisions() {
    let source = source();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::ConstructSpell(recipe(
                &source,
                "Editor Renewal",
            ))],
        )
        .unwrap();
    let original = draft.engine().stack_objects()[0];
    let mut counter = recipe(&source, "Editor Counter");
    counter.paid_mana = vec![mana(ManaKind::Blue, 1)];
    counter.targets.clear();
    assert_eq!(
        draft.discover_spell(0, &counter),
        Err(PositionEditError::StaleRevision)
    );
    let options = discover(&draft, &counter);
    assert_eq!(
        options.targets.unwrap()[0].legal_targets,
        [Target::Object(original)]
    );
    counter.targets = vec![TargetSelection {
        group_id: 1,
        targets: vec![Target::Object(original)],
        divisions: vec![],
    }];
    assert_eq!(discover(&draft, &counter).validation_error, None);
    draft
        .apply(1, &[PositionEdit::RemoveStack { object: original }])
        .unwrap();
    let options = discover(&draft, &counter);
    assert!(options.targets.unwrap()[0].legal_targets.is_empty());
    assert_eq!(
        options.validation_error,
        Some(PositionEditError::InvalidSpellChoices)
    );
}

#[test]
fn discovery_reports_precise_unavailable_forms_and_rejects_bad_identity_and_bounds() {
    let source = source();
    let draft = source.begin_position_edit().unwrap();
    for (name, reason) in [
        ("Editor Land", EditorSpellUnavailable::Land),
        ("Editor Absent", EditorSpellUnavailable::AbsentManaCost),
        ("Editor Sacrifice", EditorSpellUnavailable::AdditionalCost),
    ] {
        assert_eq!(
            draft.discover_spell(0, &recipe(&source, name)),
            Ok(EditorSpellDiscovery::Unavailable(reason))
        );
    }
    let mut bad = recipe(&source, "Editor Renewal");
    bad.controller = PlayerId(99);
    assert_eq!(
        draft.discover_spell(0, &bad),
        Err(PositionEditError::MissingPlayer)
    );
    bad.controller = PlayerId(1);
    bad.modes = vec![ModeId(0); 65];
    assert_eq!(
        draft.discover_spell(0, &bad),
        Err(PositionEditError::Bounds)
    );
    bad.modes.clear();
    bad.targets.push(bad.targets[0].clone());
    assert_eq!(
        draft.discover_spell(0, &bad),
        Err(PositionEditError::InvalidSpellChoices)
    );
}
