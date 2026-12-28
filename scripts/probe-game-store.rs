//! Standalone optimized probe of the production storage implementation.
//! Build against an existing vizier-core rlib with rustc -O; see --help.

use std::hint::black_box;
use std::time::Instant;

use vizier_core::{DenseId, GenerationalArena};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum GameKey {}
type GameInstanceId = DenseId<GameKey>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {}

#[path = "../crates/vizier-magic-state/src/state/game_entity_store.rs"]
#[allow(
    dead_code,
    reason = "The probe imports the production API, including unused mutation methods."
)]
mod state;

use state::{GameEntityDirectory, GameEntityStore};

fn measure(mut work: impl FnMut()) -> u128 {
    let mut samples = (0..5)
        .map(|_| {
            let start = Instant::now();
            work();
            start.elapsed().as_nanos()
        })
        .collect::<Vec<_>>();
    samples.sort_unstable();
    samples[2]
}

fn run(count: usize) {
    let game = GameInstanceId::from_index(0);
    let mut flat = GenerationalArena::<Key, [u64; 32]>::new();
    let mut directory = GameEntityDirectory::<Key>::new();
    let mut boxed_directory = GameEntityDirectory::<Key>::new();
    let mut owned = GameEntityStore::new(game);
    let mut boxed = GameEntityStore::new(game);
    let ids = (0..count)
        .map(|value| {
            let payload = [u64::try_from(value).unwrap(); 32];
            let id = flat.insert(payload).unwrap();
            assert_eq!(owned.insert_with(&mut directory, |_| payload).unwrap(), id);
            assert_eq!(
                boxed
                    .insert_with(&mut boxed_directory, |_| Box::new(payload))
                    .unwrap(),
                id
            );
            id
        })
        .collect::<Vec<_>>();
    let lookups = 1_000_000;
    let flat_ns = measure(|| {
        for index in 0..lookups {
            let id = ids[black_box(index * 17 % count)];
            black_box(flat.get(black_box(id)).unwrap()[0]);
        }
    });
    let owned_ns = measure(|| {
        for index in 0..lookups {
            let id = ids[black_box(index * 17 % count)];
            black_box(owned.get(&directory, black_box(id)).unwrap()[0]);
        }
    });
    let boxed_ns = measure(|| {
        for index in 0..lookups {
            let id = ids[black_box(index * 17 % count)];
            black_box(boxed.get(&boxed_directory, black_box(id)).unwrap()[0]);
        }
    });
    let flat_scan = measure(|| {
        for _ in 0..1000 {
            for (_, value) in flat.iter() {
                black_box(value[0]);
            }
        }
    });
    let owned_scan = measure(|| {
        for _ in 0..1000 {
            for (_, value) in owned.iter() {
                black_box(value[0]);
            }
        }
    });
    let boxed_scan = measure(|| {
        for _ in 0..1000 {
            for (_, value) in boxed.iter() {
                black_box(value[0]);
            }
        }
    });
    let mut flat_ids = ids.clone();
    let mut owned_ids = ids.clone();
    let mut boxed_ids = ids;
    let churn = 10_000;
    let flat_churn = measure(|| {
        for step in 0..churn {
            let index = black_box(step * 17 % count);
            let value = flat.remove(flat_ids[index]).unwrap();
            flat_ids[index] = flat.insert(value).unwrap();
        }
    });
    let owned_churn = measure(|| {
        for step in 0..churn {
            let index = black_box(step * 17 % count);
            let value = owned.remove(&mut directory, owned_ids[index]).unwrap();
            owned_ids[index] = owned.insert_with(&mut directory, |_| value).unwrap();
        }
    });
    let boxed_churn = measure(|| {
        for step in 0..churn {
            let index = black_box(step * 17 % count);
            let value = boxed
                .remove(&mut boxed_directory, boxed_ids[index])
                .unwrap();
            boxed_ids[index] = boxed.insert_with(&mut boxed_directory, |_| value).unwrap();
        }
    });
    println!(
        "entries={count} lookups={lookups} median_ns flat={flat_ns} owned={owned_ns} boxed={boxed_ns} scans_1000 flat={flat_scan} owned={owned_scan} boxed={boxed_scan} churn_{churn} flat={flat_churn} owned={owned_churn} boxed={boxed_churn}"
    );
}

fn main() {
    if std::env::args().any(|arg| arg == "--help") {
        println!(
            "Compile the production generic store without rebuilding the engine:\n  rustc --edition=2024 -O scripts/probe-game-store.rs --extern vizier_core=<current core rlib> -L dependency=target/debug/deps -o <temporary probe path>\n  <temporary probe path>\nReports median of five optimized samples at 64, 512 and 4096 entries. This is a storage microbenchmark, not the complete engine performance gate."
        );
        return;
    }
    for count in [64, 512, 4096] {
        run(count);
    }
}
