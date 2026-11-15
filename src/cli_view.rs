//! Snapshot output is separate from the authoritative run directory.
use qar::portable::Bundle;
use std::path::Path;

pub fn save(bundle: &Bundle, out: &Path, source: Option<&Path>) -> Result<(), String> {
    if let Some(source) = source {
        let source = source.canonicalize().map_err(|cause| cause.to_string())?;
        let absolute = std::path::absolute(out).map_err(|cause| cause.to_string())?;
        let parent = absolute
            .parent()
            .ok_or("HTML output needs a parent directory")?
            .canonicalize()
            .map_err(|cause| cause.to_string())?;
        if parent.starts_with(source) {
            return Err("Viewer output must be outside the run directory".into());
        }
    }
    qar::viewer::write_snapshot(bundle, out).map_err(|cause| cause.to_string())?;
    Ok(())
}
