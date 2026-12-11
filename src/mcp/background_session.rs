//! In-memory, explicitly approved Android local-project session.
//! Request authentication and tool permissions remain independent.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalContext {
    pub document_id: u64,
    pub play_document_id: Option<u64>,
    pub token_digest: [u8; 32],
    pub local_document: bool,
    pub unlocked: bool,
    pub service_available: bool,
    pub authenticated: bool,
}

impl LocalContext {
    fn eligible(&self) -> bool {
        self.local_document && self.unlocked && self.service_available && self.authenticated
    }
}

#[derive(Debug)]
pub struct SessionGrant {
    document_id: u64,
    play_document_id: Option<u64>,
    token_digest: [u8; 32],
    revoked: bool,
}

impl SessionGrant {
    /// Call ONLY on explicit approval in the local foreground permission UI.
    /// Never call from MCP requests, persisted settings or relay reconnects.
    pub fn authorize_local(ctx: &LocalContext) -> Option<Self> {
        ctx.eligible().then_some(Self {
            document_id: ctx.document_id,
            play_document_id: ctx.play_document_id,
            token_digest: ctx.token_digest,
            revoked: false,
        })
    }

    /// No timer. Validate trusted local state at each background tick and
    /// before mutations. A failed gate revokes the grant permanently.
    /// The editor checks scope and tool permissions independently.
    pub fn validate(&mut self, ctx: &LocalContext) -> bool {
        if self.revoked
            || !ctx.eligible()
            || self.document_id != ctx.document_id
            || self.play_document_id != ctx.play_document_id
            || self.token_digest != ctx.token_digest
        {
            self.revoke();
            return false;
        }
        true
    }

    pub fn revoke(&mut self) {
        self.revoked = true;
    }
}

// Keep background scope explicit: no arbitrary scripts, edit-mode input,
// cloud writes or live rendering. Bounded input is allowed only in the separately
// approved Play DataModel; cached previews remain revision-bound.
pub fn allows_tool(name: &str, playing: bool) -> bool {
    if playing {
        return matches!(
            name,
            "session_info"
                | "play_status"
                | "read_output"
                | "send_input"
                | "stop"
                | "screenshot"
                | "viewport_preview"
                | "cached_viewport_preview"
        );
    }
    matches!(
        name,
        "session_info"
            | "get_tree"
            | "recovery_status"
            | "play_status"
            | "get_properties"
            | "get_source"
            | "grep_scripts"
            | "read_output"
            | "checkpoint_list"
            | "checkpoint_create"
            | "checkpoint_restore"
            | "insert_model"
            | "create_instance"
            | "clone_instance"
            | "move_instance"
            | "set_source"
            | "screenshot"
            | "viewport_preview"
            | "cached_viewport_preview"
            | "set_properties"
            | "bulk_set_properties"
            | "delete_instances"
            | "undo"
            | "redo"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> LocalContext {
        LocalContext {
            document_id: 9,
            play_document_id: None,
            token_digest: [7; 32],
            local_document: true,
            unlocked: true,
            service_available: true,
            authenticated: true,
        }
    }

    #[test]
    fn background_scope_is_explicit() {
        assert!(allows_tool("bulk_set_properties", false));
        assert!(allows_tool("recovery_status", false));
        assert!(allows_tool("cached_viewport_preview", false));
        assert!(allows_tool("screenshot", false));
        assert!(allows_tool("viewport_preview", false));
        for name in [
            "checkpoint_list",
            "checkpoint_create",
            "checkpoint_restore",
            "insert_model",
            "create_instance",
            "clone_instance",
            "move_instance",
            "set_source",
            "set_properties",
            "delete_instances",
            "undo",
            "redo",
        ] {
            assert!(
                allows_tool(name, false),
                "{name} should be allowed in an approved local edit session"
            );
        }
        for name in [
            "run_luau",
            "play",
            "open_place",
            "send_input",
            "ui_action",
            "upload_asset",
            "unknown",
        ] {
            assert!(!allows_tool(name, false));
        }
    }

    #[test]
    fn play_scope_is_separate_and_bound_to_the_running_document() {
        let mut ctx = context();
        ctx.play_document_id = Some(42);
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        assert!(grant.validate(&ctx));
        assert!(allows_tool("read_output", true));
        assert!(allows_tool("play_status", true));
        assert!(allows_tool("send_input", true));
        assert!(allows_tool("stop", true));
        assert!(allows_tool("screenshot", true));
        assert!(allows_tool("viewport_preview", true));
        assert!(allows_tool("cached_viewport_preview", true));
        assert!(!allows_tool("bulk_set_properties", true));
        assert!(!allows_tool("run_luau", true));
        assert!(!allows_tool("play", true));
        assert!(!allows_tool("undo", true));
        for name in [
            "checkpoint_restore",
            "insert_model",
            "set_source",
            "delete_instances",
        ] {
            assert!(
                !allows_tool(name, true),
                "{name} must not edit the Play DataModel in background"
            );
        }
        ctx.play_document_id = Some(43);
        assert!(!grant.validate(&ctx));
        ctx.play_document_id = Some(42);
        assert!(!grant.validate(&ctx));
    }

    #[test]
    fn no_timer_or_automatic_expiry() {
        let ctx = context();
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        // Exercise repeated validations; this is not a real elapsed-time test.
        for _ in 0..100_000 {
            assert!(grant.validate(&ctx));
        }
    }

    #[test]
    fn manual_revocation_cannot_be_undone_by_requests() {
        let ctx = context();
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        grant.revoke();
        assert!(!grant.validate(&ctx));
        assert!(!grant.validate(&ctx));
    }

    #[test]
    fn changed_document_revokes_permanently() {
        let ctx = context();
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        let mut changed = ctx;
        changed.document_id += 1;
        assert!(!grant.validate(&changed));
        assert!(!grant.validate(&ctx));
    }

    #[test]
    fn token_rotation_revokes_permanently() {
        let ctx = context();
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        let mut changed = ctx;
        changed.token_digest = [8; 32];
        assert!(!grant.validate(&changed));
        assert!(!grant.validate(&ctx));
    }

    #[test]
    fn unsafe_contexts_are_rejected_and_revoke_existing_grants() {
        let ctx = context();
        for changed in [
            LocalContext {
                unlocked: false,
                ..ctx
            },
            LocalContext {
                local_document: false,
                ..ctx
            },
            LocalContext {
                service_available: false,
                ..ctx
            },
            LocalContext {
                authenticated: false,
                ..ctx
            },
        ] {
            assert!(SessionGrant::authorize_local(&changed).is_none());
            let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
            assert!(!grant.validate(&changed));
            assert!(!grant.validate(&ctx));
        }
    }

    #[test]
    fn fresh_explicit_approval_can_create_new_session() {
        let ctx = context();
        let mut old = SessionGrant::authorize_local(&ctx).unwrap();
        old.revoke();
        let mut new = SessionGrant::authorize_local(&ctx).unwrap();
        assert!(new.validate(&ctx));
        assert!(!old.validate(&ctx));
    }
}
