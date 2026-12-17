use std::collections::BTreeSet;

use crate::model::{
    validate_history_entry, ApiHistoryEntry, ApiWorkspaceState, MAX_HISTORY_ENTRIES,
};

/// Validate the history list bounds, entries, and identifier uniqueness.
pub fn validate_history(entries: &[ApiHistoryEntry]) -> Result<(), String> {
    if entries.len() > MAX_HISTORY_ENTRIES {
        return Err(format!(
            "Request history cannot contain more than {MAX_HISTORY_ENTRIES} entries."
        ));
    }
    let mut ids = BTreeSet::new();
    for entry in entries {
        validate_history_entry(entry)?;
        if !ids.insert(entry.id.as_str()) {
            return Err(format!("Duplicate history entry ID: {}", entry.id));
        }
    }
    Ok(())
}

/// Insert a new history entry at the front and keep the list bounded. Callers
/// are responsible for passing an already-redacted URL and error message.
pub fn push_history(state: &mut ApiWorkspaceState, entry: ApiHistoryEntry) -> Result<(), String> {
    validate_history_entry(&entry)?;
    if state.history.iter().any(|existing| existing.id == entry.id) {
        return Err(format!("Duplicate history entry ID: {}", entry.id));
    }
    state.history.insert(0, entry);
    state.history.truncate(MAX_HISTORY_ENTRIES);
    Ok(())
}

pub fn clear_history(state: &mut ApiWorkspaceState) {
    state.history.clear();
}
