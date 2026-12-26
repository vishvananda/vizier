use crate::state::{
    DamageEvent, DamagePreventionProgress, DamageRecipient, DamageSourceAssignment, GameInstanceId,
    InfectDamage, ObjectReference,
};
use vizier_core::{CanonicalHasher, ObjectId, PlayerId};

pub(super) fn wither_damage_and_pending_prevention_round_trip() {
    let creature = ObjectId::from_parts(2, 1);
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(ObjectId::from_parts(1, 1)),
            combat: false,
            deathtouch: true,
            infect: Some(InfectDamage {
                creatures_only: true,
                creatures: vec![creature],
                counted_creatures: vec![(creature, 4.into())],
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
    let mut infect = damage.clone();
    infect.assignments[0]
        .infect
        .as_mut()
        .unwrap()
        .creatures_only = false;
    assert_ne!(hash(&damage), hash(&infect));
    let mut uncounted = damage.clone();
    uncounted.assignments[0]
        .infect
        .as_mut()
        .unwrap()
        .counted_creatures
        .clear();
    assert_ne!(hash(&damage), hash(&uncounted));
    let mut ordinary = damage.clone();
    ordinary.assignments[0].infect = None;
    let mut player_only = damage.clone();
    player_only.assignments[0]
        .infect
        .as_mut()
        .unwrap()
        .creatures
        .clear();
    player_only.assignments[0]
        .infect
        .as_mut()
        .unwrap()
        .counted_creatures
        .clear();
    assert_ne!(hash(&damage), hash(&ordinary));
    assert_ne!(hash(&damage), hash(&player_only));
    assert_ne!(hash(&player_only), hash(&ordinary));
}
