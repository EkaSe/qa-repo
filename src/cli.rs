//! Binary adapters for repository setup, validation, and local execution.
pub(crate) mod catalog_index;
pub(crate) mod execution;
pub(crate) mod fix;
pub(crate) mod identity;

fn read_editor_input<T: serde::de::DeserializeOwned>() -> Result<T, String> {
    use std::io::Read;
    const LIMIT: u64 = 32 * 1024 * 1024;
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("Editor input exceeds 32 MiB".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}
