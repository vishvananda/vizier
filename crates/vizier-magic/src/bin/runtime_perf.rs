#[cfg(feature = "allocation-profiling")]
#[global_allocator]
static ALLOCATOR: vizier_magic::performance::allocation::TrackingAllocator =
    vizier_magic::performance::allocation::TrackingAllocator::new();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let options = vizier_magic::performance::CliOptions::parse(std::env::args().skip(1))?;
    let output = options.output.clone();
    let report = vizier_magic::performance::run(&options.config)?;
    let json = serde_json::to_string_pretty(&report)?;
    if let Some(path) = output {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, format!("{json}\n"))?;
    } else {
        println!("{json}");
    }
    Ok(())
}
