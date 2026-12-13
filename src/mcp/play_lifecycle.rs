//! Shared lifecycle rules for MCP Play acceptance and status.
pub(crate) fn phase(playing: bool, starting: bool) -> &'static str {
    if playing {
        "running"
    } else if starting {
        "starting"
    } else {
        "edit"
    }
}

pub(crate) fn may_start(playing: bool, starting: bool, loading: bool) -> Result<(), String> {
    if playing {
        Err("Already running; call stop first.".into())
    } else if starting {
        Err("Play is already starting; use play_status or stop.".into())
    } else if loading {
        Err("Place still loading; retry play after session_info reports loading=false.".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_accepts_start() {
        assert!(may_start(false, false, false).is_ok());
    }
    #[test]
    fn pending_start_is_not_running() {
        assert_eq!(phase(false, true), "starting");
    }
    #[test]
    fn worker_ready_is_running() {
        assert_eq!(phase(true, false), "running");
    }
    #[test]
    fn duplicate_start_is_rejected() {
        assert!(may_start(false, true, false).is_err());
    }
    #[test]
    fn active_play_rejects_start() {
        assert!(may_start(true, false, false).is_err());
    }
    #[test]
    fn loading_document_rejects_start() {
        assert!(may_start(false, false, true).is_err());
    }
    #[test]
    fn cancel_or_failed_start_returns_to_edit() {
        assert_eq!(phase(false, false), "edit");
    }
}
