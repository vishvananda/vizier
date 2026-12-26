use crate::state::{
    DamageEvent, DamagePreventionProgress, DamageRecipient, DamageSourceAssignment, GameInstanceId,
    InfectDamage, ObjectReference,
};
use vizier_core::{CanonicalHasher, ObjectId, PlayerId};

pub(super) fn infect_damage_event_and_progress_round_trip() {
    let creature = ObjectId::from_parts(2, 1);
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(ObjectId::from_parts(1, 1)),
            combat: false,
            deathtouch: true,
            infect: Some(InfectDamage {
                creatures_only: false,
                creatures: vec![creature],
                ..InfectDamage::default()
            }),
            recipients: vec![
                DamageRecipient::Object {
                    object: creature,
                    amount: 2.into(),
                },
                DamageRecipient::Player {
                    game: GameInstanceId::from_index(0),
                    player: PlayerId(2),
                    amount: 3.into(),
                },
            ],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: vec![],
    };
    let encoded = crate::wire::event::encode_damage_event(&damage);
    assert_eq!(
        crate::wire::event::decode_damage_event(encoded).unwrap(),
        damage
    );
    let progress = DamagePreventionProgress::new(damage.clone());
    assert_eq!(super::decode(super::encode(&progress)).unwrap(), progress);
    let hash = |damage: &DamageEvent| {
        let mut hash = CanonicalHasher::new(b"infect-damage");
        hash.value(&crate::state::MagicEventKind::DamageDealt(damage.clone()));
        hash.finish()
    };
    let mut ordinary = damage.clone();
    ordinary.assignments[0].infect = None;
    let mut player_only = damage.clone();
    player_only.assignments[0]
        .infect
        .as_mut()
        .unwrap()
        .creatures
        .clear();
    assert_ne!(hash(&damage), hash(&ordinary));
    assert_ne!(hash(&damage), hash(&player_only));
    assert_ne!(hash(&player_only), hash(&ordinary));
}

pub(super) fn infect_wire_rejects_duplicate_and_unassigned_creature_recipients() {
    let source = ObjectId::from_parts(1, 1);
    let target = ObjectId::from_parts(2, 1);
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(source),
            combat: true,
            deathtouch: false,
            infect: Some(InfectDamage {
                creatures_only: false,
                creatures: vec![target],
                ..InfectDamage::default()
            }),
            recipients: vec![DamageRecipient::Object {
                object: target,
                amount: 1.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: vec![],
    };
    for creatures in [vec![target, target], vec![source], vec![target, source]] {
        let mut invalid = damage.clone();
        invalid.assignments[0].infect.as_mut().unwrap().creatures = creatures;
        assert!(
            crate::wire::event::decode_damage_event(crate::wire::event::encode_damage_event(
                &invalid
            ))
            .is_err()
        );
    }
}
