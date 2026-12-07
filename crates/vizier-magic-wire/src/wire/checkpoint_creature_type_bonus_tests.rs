use super::{object, player_meta};
use crate::state::{DecisionValue, ZoneKind};
use crate::{CardPack, MagicCommand, MagicEngine, MagicOutcome};
use vizier_core::{CheckedI64, MatchId, PlayerId, StateRevision};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn pass(engine: &mut MagicEngine, command: &mut u64) -> MagicOutcome {
    let holder = engine.project(A).priority.holder.unwrap();
    *command += 1;
    engine.submit(
        player_meta(engine, holder, *command),
        MagicCommand::PassPriority,
    )
}

pub(crate) fn chosen_type_choice_checkpoint_preserves_domain_authority_and_resumes_bonus() {
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000099901","name":"Generic Tribal Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Choose a creature type. Creatures you control of the chosen type get +2/+1 and gain indestructible until end of turn."}
{"oracle_id":"00000000-0000-4000-8000-000000099902","name":"Generic Elf","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elf","power":"2","toughness":"3","oracle_text":""}"#).unwrap();
    let spell = pack.id_for_name("Generic Tribal Spell").unwrap();
    let elf = pack.id_for_name("Generic Elf").unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [32; 32],
        pack.clone(),
        [(A, vec![spell, elf]), (B, vec![elf; 2])],
        2,
    )
    .unwrap();
    let mut command = 1;
    let entrant = object(&engine, elf, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(
            player_meta(&engine, A, command),
            MagicCommand::CastSpell { object: entrant }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut engine, &mut command),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut engine, &mut command),
        MagicOutcome::Committed(_)
    ));
    let subject = object(&engine, elf, ZoneKind::Battlefield);
    let source = object(&engine, spell, ZoneKind::Hand);
    command += 1;
    assert!(matches!(
        engine.submit(
            player_meta(&engine, A, command),
            MagicCommand::CastSpell { object: source }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut engine, &mut command),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut engine, &mut command),
        MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
    ));
    let pending = engine.pending_value_decision().unwrap();
    let expected =
        DecisionValue::CreatureType(pack.catalog().registries.subtypes.id_for("Elf").unwrap());
    assert!(pending.candidates.contains(&expected));
    assert_eq!(
        pending.candidates.len(),
        vizier_content_magic::CREATURE_SUBTYPES.lines().count()
    );
    for viewer in [A, B] {
        let view = engine.project(viewer);
        assert_eq!(view.value_choice.is_some(), viewer == A);
        assert_eq!(
            crate::decode_view(crate::encode_view(&view, 1)).unwrap(),
            view
        );
    }
    let bytes = super::super::encode_checkpoint_bytes(&engine);
    let mut restored = super::super::decode_checkpoint_bytes(&bytes, pack.clone()).unwrap();
    let command_id = engine.pending_command_id().unwrap().0;
    for (actor, revision, value) in [
        (B, pending.expected_revision, expected),
        (A, StateRevision(pending.expected_revision.0 - 1), expected),
        (
            A,
            pending.expected_revision,
            DecisionValue::CreatureType(vizier_content_magic::SubtypeId::from_index(u32::MAX)),
        ),
    ] {
        let before = engine.serialization_record();
        let answer = MagicCommand::ChooseValue {
            decision_id: pending.id,
            decision_revision: revision,
            value,
        };
        assert!(matches!(
            engine.submit(player_meta(&engine, actor, command_id), answer),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.serialization_record(), before);
    }
    let answer = MagicCommand::ChooseValue {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        value: expected,
    };
    let meta = player_meta(&engine, A, command_id);
    let outcome = engine.submit(meta, answer.clone());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(restored.submit(meta, answer), outcome);
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let characteristics = restored.current_characteristics(subject).unwrap();
    assert_eq!(characteristics.power, Some(CheckedI64::new(4)));
    assert_eq!(characteristics.toughness, Some(CheckedI64::new(4)));
    assert!(
        characteristics.keywords.contains(
            &pack
                .catalog()
                .registries
                .keywords
                .id_for("Indestructible")
                .unwrap()
        )
    );
}
