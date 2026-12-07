use crate::{CounterKind, EffectSpec, ZoneMoveDestination, ZoneMovePlacement};

#[test]
fn movement_hashes_preserve_source_capture_entry_and_followup_order() {
    super::special::assert_returned_condition_hash_contract();
    let destination = ZoneMoveDestination::SharedRegion {
        region: vizier_rules::RegionKind::Exile,
        placement: ZoneMovePlacement::Bottom,
    };
    let mut effects = vec![
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            object: vizier_content_text::effect::SourceMovementObject::Source,
            optional: false,
            followup: None,
            destination: ZoneMoveDestination::OwnerHand,
        })),
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            object: vizier_content_text::effect::SourceMovementObject::Source,
            optional: false,
            followup: None,
            destination,
        })),
    ];
    for (object_index, entry_counter) in [
        (0, None),
        (7, None),
        (7, Some((CounterKind::PlusOnePlusOne, 0))),
        (7, Some((CounterKind::PlusOnePlusOne, 1))),
        (7, Some((CounterKind::MinusOneMinusOne, 1))),
    ] {
        effects.push(EffectSpec::Primitive(
            crate::EffectPrimitive::MoveResolutionObject {
                object: object_index,
                destination,
                entry: entry_counter,
            },
        ));
    }
    for followups in [
        vec![],
        vec![
            EffectSpec::CounterTarget(crate::EffectRecipient::Target),
            EffectSpec::EmptyTargetPlayerManaPool,
        ],
        vec![
            EffectSpec::EmptyTargetPlayerManaPool,
            EffectSpec::CounterTarget(crate::EffectRecipient::Target),
        ],
    ] {
        effects.push(EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(
            crate::SourceMovement {
                object: vizier_content_text::effect::SourceMovementObject::Source,
                optional: false,
                destination,
                followup: Some(crate::SourceMovementFollowup::Effects(followups)),
            },
        )));
    }
    let hashes = effects
        .iter()
        .map(|effect| {
            let mut hash = vizier_core::CanonicalHasher::new(b"vizier-effect-movement-port-v1");
            super::hash_effect_spec(&mut hash, effect);
            hash.finish().0
        })
        .collect::<Vec<_>>();
    assert_eq!(hashes, EXPECTED);
}

// Frozen on a4c4b9f32b before changing the authoring representation.
const EXPECTED: [[u8; 32]; 10] = [
    [
        161, 110, 53, 102, 202, 101, 189, 88, 252, 249, 126, 99, 213, 66, 158, 113, 166, 87, 77,
        209, 72, 105, 203, 107, 136, 241, 101, 180, 94, 160, 89, 206,
    ],
    [
        140, 215, 85, 108, 230, 177, 16, 30, 206, 171, 116, 139, 17, 157, 169, 253, 49, 166, 100,
        69, 126, 240, 29, 180, 211, 200, 146, 242, 253, 113, 128, 204,
    ],
    [
        225, 23, 245, 45, 228, 59, 143, 84, 150, 35, 118, 138, 253, 161, 20, 215, 61, 83, 112, 124,
        51, 174, 91, 244, 242, 66, 127, 49, 149, 96, 170, 6,
    ],
    [
        92, 199, 96, 243, 228, 215, 154, 208, 113, 186, 150, 130, 152, 186, 161, 235, 87, 161, 57,
        192, 210, 76, 196, 131, 176, 47, 107, 227, 50, 220, 237, 70,
    ],
    [
        242, 217, 111, 12, 212, 104, 67, 68, 31, 130, 34, 153, 68, 229, 207, 58, 250, 219, 43, 164,
        67, 139, 209, 173, 173, 224, 198, 117, 168, 130, 204, 177,
    ],
    [
        110, 155, 56, 76, 225, 233, 144, 145, 139, 160, 11, 76, 135, 249, 13, 239, 135, 12, 204,
        29, 56, 104, 216, 24, 164, 54, 157, 82, 154, 208, 247, 169,
    ],
    [
        10, 18, 206, 123, 33, 27, 38, 154, 91, 9, 56, 122, 2, 195, 49, 9, 218, 33, 153, 80, 7, 242,
        130, 140, 123, 125, 105, 216, 74, 250, 15, 233,
    ],
    [
        123, 145, 192, 44, 181, 215, 209, 140, 41, 244, 143, 77, 146, 130, 214, 26, 224, 81, 43,
        199, 223, 202, 128, 111, 93, 58, 133, 79, 100, 175, 146, 173,
    ],
    [
        9, 64, 183, 155, 34, 168, 97, 73, 71, 83, 138, 195, 104, 249, 26, 187, 254, 149, 71, 247,
        41, 127, 78, 59, 247, 93, 218, 78, 108, 57, 94, 114,
    ],
    [
        245, 18, 117, 153, 154, 6, 27, 156, 221, 155, 7, 25, 108, 10, 44, 90, 150, 140, 245, 91,
        220, 114, 217, 198, 166, 129, 183, 78, 26, 12, 185, 104,
    ],
];
