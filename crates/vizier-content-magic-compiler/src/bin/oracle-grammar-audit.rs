//! Audit Oracle Grammar compilation and catalog admission by card.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    vizier_content_magic_compiler::oracle_audit::run(None)
}
