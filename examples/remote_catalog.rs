//! Acquisition proof only: no registration, database, run, or credential storage.
use qar::remote_git::{Limits, RemoteSource};
use std::path::Path;

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !(3..=4).contains(&args.len()) {
        eprintln!(
            "Usage: cargo run --example remote_catalog -- URL CACHE_DIR DEFAULT_BRANCH [REVISION]"
        );
        std::process::exit(2);
    }
    let result = RemoteSource::new(&args[0], &args[2]).and_then(|source| {
        source.acquire(
            Path::new(&args[1]),
            args.get(3).map(String::as_str),
            &Limits::default(),
        )
    });
    match result {
        Ok(source) => println!(
            "{}",
            serde_json::json!({
                "commit_id": source.catalog.commit_id(),
                "source_branch": source.source_branch,
                "managed_directory": source.managed_directory,
                "documents": source.catalog.documents().len(),
                "cases": source.catalog.cases().len(),
            })
        ),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    }
}
