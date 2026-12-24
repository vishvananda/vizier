//! The card packs that unit tests read. A test reads no pack file itself.

use crate::LoadedCardPack;
use crate::content_parts::{load_pack, supported_playtest_pack};

/// Every card of the supported playtest pack, for a test that searches all of
/// them. A table may have a gap where the release reserves a removed row.
pub(crate) fn supported() -> LoadedCardPack {
    load_pack(&supported_playtest_pack()).expect("supported playtest pack")
}

/// Any pack will do: the vertical slice is small and its tables are dense.
pub(crate) fn slice() -> LoadedCardPack {
    fixture("vertical-slice.vzc")
}

/// The cards of one set, for a test that needs a printed shape that the slice
/// does not have. Its tables are dense.
pub(crate) fn set(code: &str) -> LoadedCardPack {
    fixture(&format!("sets/{code}-playtest.vzc"))
}

fn fixture(name: &str) -> LoadedCardPack {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/cardpacks")
        .join(name);
    load_pack(&path).expect("fixture pack")
}
