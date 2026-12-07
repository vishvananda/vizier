use super::*;
use crate::ids::{EffectDependencyId, EffectKindId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layer {
    Control,
    Stats,
}

fn part() -> LayerPart<Layer, u32, u8> {
    LayerPart {
        layer: Layer::Stats,
        operation: EffectKindId(9),
        capture_range: 1..3,
        timestamp: 40,
        depends_on: vec![1, 2],
        reads: vec![EffectDependencyId(1)],
        writes: vec![EffectDependencyId(2)],
    }
}

#[test]
fn captures_select_the_declared_range() {
    let values = ["a", "b", "c", "d"];
    assert_eq!(part().captures(&values), Some(&values[1..3]));
    let short = ["a"];
    assert_eq!(part().captures(&short), None);
}

#[test]
fn reference_mapping_keeps_layer_operation_and_dependency_order() {
    let mapped = part()
        .try_map_references(
            |t| Ok::<_, ()>(u64::from(*t) + 1),
            |e| Ok(u16::from(*e) * 10),
        )
        .expect("bindings resolve");
    assert_eq!(mapped.layer, Layer::Stats);
    assert_eq!(mapped.operation, EffectKindId(9));
    assert_eq!(mapped.capture_range, 1..3);
    assert_eq!(mapped.timestamp, 41);
    assert_eq!(mapped.depends_on, vec![10, 20]);
    assert_eq!(mapped.reads, vec![EffectDependencyId(1)]);
    assert_eq!(mapped.writes, vec![EffectDependencyId(2)]);
    let control = LayerPart {
        layer: Layer::Control,
        ..part()
    };
    assert_eq!(
        control.try_map_references(
            |t| Ok::<u32, &str>(*t),
            |_| Err::<u8, &str>("unbound effect")
        ),
        Err("unbound effect")
    );
}
