use super::{card, refused};

#[test]
fn oracle_obligations_refuse_changed_bodies_with_unchanged_claims() {
    let original = card("Sorcery", "Draw a card.");
    let donor = card("Sorcery", "Draw two cards.");
    crate::draft_evidence(std::slice::from_ref(&original)).unwrap();
    crate::draft_evidence(std::slice::from_ref(&donor)).unwrap();
    for mutation in 0..7 {
        let mut changed = original.clone();
        let ability = &mut changed.abilities[0];
        match mutation {
            0 => ability.ast = donor.abilities[0].ast.clone(),
            1 => ability.spec = donor.abilities[0].spec.clone(),
            2 => ability.program = donor.abilities[0].program.clone(),
            3 => ability.verification.worst_case_work += 1,
            4 => ability.class_level = Some(2),
            5 => {
                ability.link = Some(crate::AbilityLink {
                    group: 0,
                    role: crate::AbilityLinkRole::Pair,
                });
            }
            6 => {
                ability.ast = donor.abilities[0].ast.clone();
                ability.spec = donor.abilities[0].spec.clone();
                ability.program = donor.abilities[0].program.clone();
                ability.verification = donor.abilities[0].verification;
            }
            _ => unreachable!(),
        }
        // A node-lowered spell keeps its behavior in the program alone, so
        // the donor's frame can equal the original's.
        if changed == original {
            assert!(mutation < 2);
            continue;
        }
        let ability = &changed.abilities[0];
        assert_eq!(ability.syntax_origin, original.abilities[0].syntax_origin);
        assert_eq!(ability.source, original.abilities[0].source);
        assert_eq!(ability.context_syntax, original.abilities[0].context_syntax);
        refused(changed);
    }
}

#[test]
fn oracle_obligations_cover_auxiliary_programs_and_mode_bodies() {
    let conditional = card(
        "Creature — Spirit",
        "At the beginning of your upkeep, if this card is in your graveyard with three or more creature cards above it, you may put this card onto the battlefield.",
    );
    let mut changed = conditional.clone();
    assert!(changed.abilities[0].condition_program.take().is_some());
    refused(changed);
    let payment = card(
        "Enchantment",
        "At the beginning of your upkeep, put a wind counter on this enchantment, then sacrifice this enchantment unless you pay {G} for each wind counter on it. If you pay, this enchantment deals damage equal to the number of wind counters on it to each creature and each player.",
    );
    let mut changed = payment.clone();
    assert!(
        changed.abilities[0]
            .payment_preparation_program
            .take()
            .is_some()
    );
    refused(changed);
    let mut changed = payment.clone();
    assert!(
        changed.abilities[0]
            .payment_alternate_program
            .take()
            .is_some()
    );
    refused(changed);
    let continuous = card(
        "Instant",
        "Target creature gets -3/-0 until end of turn.\nTarget creature gets -0/-3 until end of turn.",
    );
    let mut changed = continuous.clone();
    assert!(!changed.abilities[0].continuous_programs.is_empty());
    changed.abilities[0].continuous_programs.clear();
    refused(changed);
    let modal = card(
        "Instant",
        "Choose one —\n• Target player gains 3 life.\n• Prevent the next 3 damage that would be dealt to any target this turn.",
    );
    assert_eq!(modal.abilities[0].modes.len(), 2);
    for mutation in 0..4 {
        let mut changed = modal.clone();
        let modes = &mut changed.abilities[0].modes;
        match mutation {
            0 => modes.swap(0, 1),
            1 => modes[0].program = modes[1].program.clone(),
            2 => modes[0].targets.clear(),
            3 => modes[0].verification.worst_case_work += 1,
            _ => unreachable!(),
        }
        refused(changed);
    }
    for valid in [conditional, payment, continuous, modal] {
        crate::draft_evidence(&[valid]).unwrap();
    }
}

#[test]
fn oracle_obligations_cover_origin_free_generated_dependencies() {
    let original = card(
        "Creature",
        "When this creature enters or dies, create a Food token.",
    );
    assert!(original.tokens[0].abilities[0].syntax_origin.is_none());
    crate::draft_evidence(std::slice::from_ref(&original)).unwrap();
    let donor = card(
        "Artifact",
        "{2}, {T}, Sacrifice this artifact: You gain 4 life.",
    );
    assert_ne!(
        original.tokens[0].abilities[0].program,
        donor.abilities[0].program
    );
    for mutation in 0..6 {
        let mut changed = original.clone();
        match mutation {
            0 => changed.tokens.clear(),
            1 => changed.tokens[0].abilities.clear(),
            2 => changed.tokens[0].spec.power += 1,
            3 => changed.tokens[0].abilities[0].program = donor.abilities[0].program.clone(),
            4 => changed.tokens.push(changed.tokens[0].clone()),
            5 => changed
                .abilities
                .push(changed.tokens[0].abilities[0].clone()),
            _ => unreachable!(),
        }
        refused(changed);
    }
    let mut vanilla = card("Creature", "");
    assert!(vanilla.abilities.is_empty());
    vanilla
        .abilities
        .push(original.tokens[0].abilities[0].clone());
    assert!(vanilla.abilities[0].syntax_origin.is_none());
    refused(vanilla);
}
