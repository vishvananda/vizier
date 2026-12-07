//! Paired fixture execution shared by the recipient conformance regressions.
use crate::ExecutionPath;

type FixtureSession = Box<dyn FnMut(&[u8], &str, ExecutionPath) -> crate::AdapterResult>;

thread_local! {
    // Reuse the same production pack compiler/cache throughout each test's
    // paired cases. Game state, recipient owners and observations stay fresh.
    static FIXTURES: std::cell::RefCell<FixtureSession> =
        std::cell::RefCell::new(Box::new(crate::adapter::fixture_session_with_path()));
}

pub(super) fn execute_source_with_path(
    source: &[u8],
    name: &str,
    path: ExecutionPath,
) -> crate::AdapterResult {
    FIXTURES.with(|session| session.borrow_mut()(source, name, path))
}

pub(super) fn compare(relative: &str) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let source = std::fs::read(root.join(relative)).expect("case source");
    compare_source(relative, &source);
}

pub(super) fn compare_source(relative: &str, source: &[u8]) {
    compare_source_using(relative, source, &mut execute_source_with_path);
}

pub(super) fn compare_source_using(
    relative: &str,
    source: &[u8],
    run: &mut impl FnMut(&[u8], &str, ExecutionPath) -> crate::AdapterResult,
) {
    let native = run(source, relative, ExecutionPath::Native);
    assert_eq!(
        native.code,
        0,
        "native {relative}: {}",
        String::from_utf8_lossy(&native.output)
    );
    let recipient = run(source, relative, ExecutionPath::PlayerView);
    assert_eq!(
        recipient.code,
        0,
        "PlayerView {relative}: {}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(recipient.output, native.output, "observation {relative}");
}

pub(super) fn representation_contains_definition(
    representation: &vizier_magic::SemanticRowRepresentation,
    definition: vizier_content_magic::CardDefId,
) -> bool {
    if representation.card_definition() == Some(definition) {
        return true;
    }
    representation.known().is_some_and(|known| {
        matches!(&known.substrate, vizier_magic::state::CardSubstrate::Components {
            arrangement: vizier_magic::state::ComponentArrangement::Mutated { parts, .. }, ..
        } if parts.iter().any(|part| part.card_definition() == Some(definition)))
    })
}
