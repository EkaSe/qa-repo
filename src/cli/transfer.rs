//! Explicit artifact replacement, shared by local and service export commands.
use qar::{
    directory::{self, ExpectedTarget},
    portable::Bundle,
};
use std::{
    io::{self, IsTerminal, Write},
    path::Path,
};

pub fn confirm(
    id: uuid::Uuid,
    destination: &str,
    fingerprint: &str,
    confirmed: Option<&str>,
) -> Result<(), String> {
    eprintln!(
        "Warning: replacing run {id} at {destination} discards its complete current state and results. No data will be merged."
    );
    eprintln!("Destination fingerprint: {fingerprint}");
    match confirmed {
        Some(value) if value == fingerprint => Ok(()),
        Some(_) => Err("destination_changed: Confirmation does not match the current destination; review it again".into()),
        None if io::stdin().is_terminal() => {
            eprint!("Type replace to confirm: ");
            io::stderr().flush().map_err(|cause| cause.to_string())?;
            let mut answer = String::new();
            io::stdin().read_line(&mut answer).map_err(|cause| cause.to_string())?;
            if answer.trim() == "replace" { Ok(()) } else { Err("replacement_cancelled: Destination was not changed".into()) }
        }
        None => Err(format!("confirmation_required: Review the destination, then explicitly pass --confirm-replace {fingerprint}; no change was made")),
    }
}

pub fn save(bundle: &Bundle, out: &Path, confirmed: Option<&str>) -> Result<(), String> {
    let existing = directory::inspect_run(out).map_err(|cause| cause.to_string())?;
    let expected = match existing {
        None => {
            if confirmed.is_some() {
                return Err(
                    "destination_changed: Previously reviewed destination is absent".into(),
                );
            }
            ExpectedTarget::Absent
        }
        Some(current) => {
            let fingerprint = current.fingerprint().map_err(|cause| cause.to_string())?;
            if fingerprint == bundle.fingerprint().map_err(|cause| cause.to_string())? {
                return Ok(());
            }
            confirm(
                current.manifest.id,
                &out.display().to_string(),
                &fingerprint,
                confirmed,
            )?;
            ExpectedTarget::Fingerprint(fingerprint)
        }
    };
    directory::save(out, bundle, expected).map_err(|cause| cause.to_string())
}
