//! In-memory, explicitly approved Android local-project session.
//! Request authentication and tool permissions remain independent.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BackgroundPermissions {
    pub private_checkpoint: bool,
    pub staged_visual_import: bool,
    pub experimental_remote_preview: bool,
    pub local_play_input_authorized: bool,
    pub local_play_pointer_authorized: bool,
    pub local_play_gui_authorized: bool,
    pub local_play_editor_authorized: bool,
    pub local_play_start_authorized: bool,
    pub local_play_luau_authorized: bool,
    /// Explicitly permits background access to the currently joined Team Create place.
    /// Live writes still require the separate Live tool group.
    pub live_team_create_authorized: bool,
    pub private_recovery_export: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalContext {
    pub document_id: u64,
    pub play_document_id: Option<u64>,
    /// Exact (universe, place) identity for an already joined live Team Create session.
    pub team_create_ids: Option<(u64, u64)>,
    pub token_digest: [u8; 32],
    pub local_document: bool,
    pub unlocked: bool,
    pub service_available: bool,
    pub authenticated: bool,
    pub permissions: BackgroundPermissions,
}

/// Resolve Team Create against the original Edit document, never the temporary
/// Play mirror. The lookup still requires an exact joined document identity.
pub fn edit_team_create_ids(
    visible_document_id: u64,
    saved_edit_document_id: Option<u64>,
    lookup: impl FnOnce(u64) -> Option<(u64, u64)>,
) -> Option<(u64, u64)> {
    lookup(saved_edit_document_id.unwrap_or(visible_document_id))
}

impl LocalContext {
    fn eligible(&self) -> bool {
        (self.local_document
            || (self.team_create_ids.is_some() && self.permissions.live_team_create_authorized))
            && self.unlocked
            && self.service_available
            && self.authenticated
    }
}

#[derive(Debug)]
pub struct SessionGrant {
    document_id: u64,
    play_document_id: Option<u64>,
    /// The one explicitly authorized background Play session has been consumed.
    /// Returning to the same Edit document keeps the grant; another Play needs
    /// a fresh foreground approval.
    play_session_consumed: bool,
    team_create_ids: Option<(u64, u64)>,
    token_digest: [u8; 32],
    permissions: BackgroundPermissions,
    revoked: bool,
}

impl SessionGrant {
    /// Call ONLY on explicit approval in the local foreground permission UI.
    /// Never call from MCP requests, persisted settings or relay reconnects.
    pub fn authorize_local(ctx: &LocalContext) -> Option<Self> {
        ctx.eligible().then_some(Self {
            document_id: ctx.document_id,
            play_document_id: ctx.play_document_id,
            play_session_consumed: ctx.play_document_id.is_some(),
            team_create_ids: ctx.team_create_ids,
            token_digest: ctx.token_digest,
            permissions: ctx.permissions,
            revoked: false,
        })
    }

    /// Validate the exact document, Team Create identity, token and permissions.
    /// A grant can enter one separately authorized Play session and return to
    /// the same Edit document without losing its background scope.
    fn validate_bindings(&mut self, ctx: &LocalContext, require_background_environment: bool) -> bool {
        let starting_authorized_play = !self.play_session_consumed
            && self.play_document_id.is_none()
            && ctx.play_document_id.is_some()
            && self.permissions.local_play_start_authorized
            && ctx.permissions.local_play_start_authorized;
        let ending_authorized_play = self.play_session_consumed
            && self.play_document_id.is_some()
            && ctx.play_document_id.is_none();

        if self.revoked
            || (require_background_environment && !ctx.eligible())
            || self.document_id != ctx.document_id
            || self.team_create_ids != ctx.team_create_ids
            || (self.play_document_id != ctx.play_document_id
                && !starting_authorized_play
                && !ending_authorized_play)
            || self.token_digest != ctx.token_digest
            || self.permissions != ctx.permissions
        {
            self.revoke();
            return false;
        }
        if starting_authorized_play {
            self.play_document_id = ctx.play_document_id;
            self.play_session_consumed = true;
        }
        if ending_authorized_play {
            self.play_document_id = None;
        }
        true
    }

    /// Validate trusted Android background eligibility only while suspended.
    /// Foreground ticks still track Play start/return and immediately revoke
    /// on document, Team Create, token or permission changes, but ignore
    /// transient background-service/unlock signals during UI transitions.
    pub fn validate(&mut self, ctx: &LocalContext) -> bool {
        self.validate_bindings(ctx, true)
    }

    pub fn validate_if_suspended(&mut self, ctx: &LocalContext, suspended: bool) -> bool {
        self.validate_bindings(ctx, suspended)
    }

    pub fn revoke(&mut self) {
        self.revoked = true;
    }
}

// Keep background scope explicit. Experimental flows require separate,
// in-memory opt-ins in the local permission panel.
pub fn allows_tool(name: &str, playing: bool, permissions: BackgroundPermissions) -> bool {
    allows_tool_in_context(name, playing, false, permissions)
}

/// Team Create runs only after a separate foreground opt-in, and the grant is
/// bound to the exact joined universe/place. The normal tool-group gate still
/// requires the Live group for every write that reaches collaborators.
pub fn allows_tool_in_context(
    name: &str,
    playing: bool,
    team_create: bool,
    permissions: BackgroundPermissions,
) -> bool {
    if team_create {
        if !permissions.live_team_create_authorized {
            return false;
        }
        // Joining/leaving places, local recovery/checkpoints and draft discard
        // remain foreground-only even after Team Create background approval.
        match name {
            "join_team_create"
            | "open_place"
            | "open_roblox_place"
            | "save_place"
            | "upload_asset"
            | "upload_assets"
            | "checkpoint_list"
            | "checkpoint_create"
            | "checkpoint_restore"
            | "recovery_status"
            | "recovery_list"
            | "recovery_export"
            | "recovery_restore"
            | "team_create_discard_drafts"
            | "file_sync_attach"
            | "file_sync_apply"
            | "file_sync_detach"
            | "file_sync_status"
            | "file_sync_diff" => return false,
            "team_create_status" | "team_create_wait" => return true,
            "team_create_commit_drafts" => return !playing,
            // Edit-side Luau can change the shared place; mcp_gate additionally
            // requires both Edit and Live tool groups before it can run.
            "run_luau" if !playing => return true,
            _ => {}
        }
    }

    if playing {
        return match name {
            "session_info" | "play_status" | "play_test_report" | "read_output" | "stop" => true,
            "team_create_status" | "team_create_wait" => team_create,
            "screenshot" | "viewport_preview" | "cached_viewport_preview" => {
                permissions.experimental_remote_preview
            }
            "send_input" => {
                permissions.local_play_input_authorized
                    || permissions.local_play_pointer_authorized
                    || permissions.local_play_gui_authorized
            }
            "play_gui_click" | "play_gui_text" | "play_chat" => {
                permissions.local_play_gui_authorized
            }
            "play_select" | "play_move_tool" => permissions.local_play_editor_authorized,
            "run_luau" => permissions.local_play_luau_authorized,
            _ => false,
        };
    }
    match name {
        "checkpoint_list" | "checkpoint_create" => permissions.private_checkpoint,
        "recovery_list" | "recovery_export" => permissions.private_recovery_export,
        "insert_model" | "file_transfer_begin" | "file_transfer_chunk"
        | "file_transfer_finish" | "import_uploaded_file" => permissions.staged_visual_import,
        "play" => permissions.local_play_start_authorized,
        "ui_action" => permissions.experimental_remote_preview,
        "screenshot" | "viewport_preview" | "cached_viewport_preview" => {
            permissions.experimental_remote_preview
        }
        "session_info"
        | "get_tree"
        | "recovery_status"
        | "play_status"
        | "get_properties"
        | "get_source"
        | "grep_scripts"
        | "read_output"
        | "create_instance"
        | "clone_instance"
        | "move_instance"
        | "set_source"
        | "set_properties"
        | "bulk_set_properties"
        | "delete_instances"
        | "undo"
        | "redo" => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> LocalContext {
        LocalContext {
            document_id: 9,
            play_document_id: None,
            team_create_ids: None,
            token_digest: [7; 32],
            local_document: true,
            unlocked: true,
            service_available: true,
            authenticated: true,
            permissions: BackgroundPermissions {
                private_checkpoint: true,
                staged_visual_import: true,
                experimental_remote_preview: true,
                local_play_input_authorized: false,
                local_play_pointer_authorized: false,
                local_play_gui_authorized: false,
                local_play_editor_authorized: false,
                local_play_start_authorized: false,
                local_play_luau_authorized: false,
                live_team_create_authorized: false,
                private_recovery_export: false,
            },
        }
    }

    #[test]
    fn background_scope_is_explicit() {
        assert!(allows_tool(
            "bulk_set_properties",
            false,
            context().permissions
        ));
        assert!(allows_tool("recovery_status", false, context().permissions));
        assert!(allows_tool(
            "cached_viewport_preview",
            false,
            context().permissions
        ));
        assert!(allows_tool("screenshot", false, context().permissions));
        assert!(allows_tool(
            "viewport_preview",
            false,
            context().permissions
        ));
        for name in [
            "checkpoint_list",
            "checkpoint_create",
            "file_transfer_begin",
            "file_transfer_chunk",
            "file_transfer_finish",
            "import_uploaded_file",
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
                allows_tool(name, false, context().permissions),
                "{name} should be allowed in an approved local edit session"
            );
        }
        for name in [
            "run_luau",
            "play",
            "open_place",
            "send_input",
            "checkpoint_restore",
            "upload_asset",
            "unknown",
        ] {
            assert!(!allows_tool(name, false, context().permissions));
        }
    }

    #[test]
    fn file_transfer_requires_the_explicit_staged_import_permission() {
        let mut permissions = context().permissions;
        for name in ["file_transfer_begin", "file_transfer_chunk", "file_transfer_finish", "import_uploaded_file"] {
            assert!(allows_tool(name, false, permissions), "{name} should be allowed after staged-import opt-in");
        }
        permissions.staged_visual_import = false;
        for name in ["file_transfer_begin", "file_transfer_chunk", "file_transfer_finish", "import_uploaded_file"] {
            assert!(!allows_tool(name, false, permissions), "{name} must be denied without staged-import opt-in");
        }
        permissions.staged_visual_import = true;
        permissions.live_team_create_authorized = false;
        assert!(!allows_tool_in_context("file_transfer_begin", false, true, permissions));
        permissions.live_team_create_authorized = true;
        assert!(allows_tool_in_context("file_transfer_begin", false, true, permissions));
    }

    #[test]
    fn authorized_background_play_start_binds_one_session() {
        let mut ctx = context();
        assert!(!allows_tool("play", false, ctx.permissions));
        ctx.permissions.local_play_start_authorized = true;
        assert!(allows_tool("play", false, ctx.permissions));
        assert!(!allows_tool("run_luau", true, ctx.permissions));

        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        assert!(grant.validate(&ctx));
        ctx.play_document_id = Some(ctx.document_id);
        assert!(grant.validate(&ctx));
        assert!(!allows_tool("play", true, ctx.permissions));

        // Returning to the same Edit document preserves the approved grant.
        ctx.play_document_id = None;
        assert!(grant.validate(&ctx));

        // A second Play session is outside this one-session approval.
        ctx.play_document_id = Some(ctx.document_id + 1);
        assert!(!grant.validate(&ctx));
    }

    #[test]
    fn foreground_resume_and_play_return_preserve_approved_background_scope() {
        let mut ctx = context();
        ctx.permissions.local_play_start_authorized = true;
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        assert!(grant.validate(&ctx));

        // Start Play while the foreground UI transition makes background
        // service/unlock signals temporarily unavailable.
        ctx.play_document_id = Some(ctx.document_id);
        ctx.unlocked = false;
        ctx.service_available = false;
        assert!(grant.validate_if_suspended(&ctx, false));

        // Stop Play and return to the same Edit document in the foreground.
        ctx.play_document_id = None;
        assert!(grant.validate_if_suspended(&ctx, false));

        // Once Android suspends again, the same grant is still valid.
        ctx.unlocked = true;
        ctx.service_available = true;
        assert!(grant.validate_if_suspended(&ctx, true));

        // The consumed one-session grant cannot silently authorize another Play.
        ctx.play_document_id = Some(ctx.document_id + 1);
        assert!(!grant.validate_if_suspended(&ctx, true));
        assert!(!grant.validate_if_suspended(&LocalContext { document_id: 10, ..ctx }, true));
    }

    #[test]
    fn play_scope_is_separate_and_bound_to_the_running_document() {
        let mut ctx = context();
        ctx.play_document_id = Some(42);
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        assert!(grant.validate(&ctx));
        assert!(allows_tool("read_output", true, ctx.permissions));
        assert!(allows_tool("play_status", true, ctx.permissions));
        assert!(allows_tool("play_test_report", true, ctx.permissions));
        assert!(!allows_tool("play_select", true, ctx.permissions));
        assert!(!allows_tool("play_move_tool", true, ctx.permissions));
        assert!(!allows_tool("send_input", true, ctx.permissions));
        assert!(!allows_tool("recovery_list", false, ctx.permissions));
        assert!(!allows_tool("recovery_export", false, ctx.permissions));
        let mut recovery = ctx.permissions;
        recovery.private_recovery_export = true;
        assert!(allows_tool("recovery_list", false, recovery));
        assert!(allows_tool("recovery_export", false, recovery));
        assert!(!allows_tool("recovery_restore", false, recovery));
        assert!(!allows_tool("recovery_export", true, recovery));
        let mut play_input = ctx.permissions;
        play_input.local_play_input_authorized = true;
        assert!(allows_tool("send_input", true, play_input));
        assert!(!allows_tool("send_input", false, play_input));
        let mut play_pointer = ctx.permissions;
        play_pointer.local_play_pointer_authorized = true;
        assert!(allows_tool("send_input", true, play_pointer));
        assert!(!allows_tool("send_input", false, play_pointer));
        let mut play_editor = ctx.permissions;
        play_editor.local_play_editor_authorized = true;
        for name in ["play_select", "play_move_tool"] {
            assert!(allows_tool(name, true, play_editor), "{name} needs the editor-selection opt-in");
            assert!(!allows_tool(name, false, play_editor));
        }
        let mut play_gui = ctx.permissions;
        play_gui.local_play_gui_authorized = true;
        assert!(allows_tool("send_input", true, play_gui));
        for name in ["play_gui_click", "play_gui_text", "play_chat"] {
            assert!(allows_tool(name, true, play_gui), "{name} needs the GUI opt-in");
            assert!(!allows_tool(name, false, play_gui));
        }
        assert!(!allows_tool("run_luau", true, play_gui));
        let mut play_luau = ctx.permissions;
        play_luau.local_play_luau_authorized = true;
        assert!(allows_tool("run_luau", true, play_luau));
        assert!(!allows_tool("run_luau", false, play_luau));
        assert!(!allows_tool("play_chat", true, play_luau));
        assert!(allows_tool("stop", true, ctx.permissions));
        assert!(allows_tool("screenshot", true, ctx.permissions));
        assert!(allows_tool("viewport_preview", true, ctx.permissions));
        assert!(allows_tool(
            "cached_viewport_preview",
            true,
            ctx.permissions
        ));
        assert!(!allows_tool("bulk_set_properties", true, ctx.permissions));
        assert!(!allows_tool("run_luau", true, ctx.permissions));
        assert!(!allows_tool("play", true, ctx.permissions));
        assert!(!allows_tool("undo", true, ctx.permissions));
        for name in [
            "checkpoint_restore",
            "insert_model",
            "set_source",
            "delete_instances",
        ] {
            assert!(
                !allows_tool(name, true, ctx.permissions),
                "{name} must not edit the Play DataModel in background"
            );
        }
        ctx.play_document_id = Some(43);
        assert!(!grant.validate(&ctx));
        ctx.play_document_id = Some(42);
        assert!(!grant.validate(&ctx));
    }

    #[test]
    fn changing_pointer_permission_revokes_existing_play_grant() {
        let mut ctx = context();
        ctx.play_document_id = Some(42);
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        assert!(grant.validate(&ctx));
        ctx.permissions.local_play_pointer_authorized = true;
        assert!(!grant.validate(&ctx));
        assert!(!grant.validate(&ctx));
    }

    #[test]
    fn changing_play_gui_or_luau_permission_revokes_existing_grant() {
        let mut ctx = context();
        ctx.play_document_id = Some(42);
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        assert!(grant.validate(&ctx));
        ctx.permissions.local_play_gui_authorized = true;
        assert!(!grant.validate(&ctx));

        let mut ctx = context();
        ctx.play_document_id = Some(42);
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        assert!(grant.validate(&ctx));
        ctx.permissions.local_play_luau_authorized = true;
        assert!(!grant.validate(&ctx));

        let mut ctx = context();
        ctx.play_document_id = Some(42);
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        assert!(grant.validate(&ctx));
        ctx.permissions.local_play_editor_authorized = true;
        assert!(!grant.validate(&ctx));
    }

    #[test]
    fn team_create_requires_explicit_opt_in_and_is_bound_to_the_joined_place() {
        let mut ctx = context();
        ctx.local_document = false;
        ctx.team_create_ids = Some((100, 200));
        assert!(SessionGrant::authorize_local(&ctx).is_none());
        assert!(!allows_tool_in_context("team_create_status", false, true, ctx.permissions));

        ctx.permissions.live_team_create_authorized = true;
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        assert!(grant.validate(&ctx));
        assert!(allows_tool_in_context("team_create_status", false, true, ctx.permissions));
        assert!(allows_tool_in_context("create_instance", false, true, ctx.permissions));
        assert!(allows_tool_in_context("run_luau", false, true, ctx.permissions));
        assert!(!allows_tool_in_context("join_team_create", false, true, ctx.permissions));
        assert!(!allows_tool_in_context("team_create_discard_drafts", false, true, ctx.permissions));
        assert!(!allows_tool_in_context("checkpoint_create", false, true, ctx.permissions));

        let changed_place = LocalContext {
            team_create_ids: Some((100, 201)),
            ..ctx
        };
        assert!(!grant.validate(&changed_place));
        assert!(!grant.validate(&ctx));
    }

    #[test]
    fn team_create_background_scope_uses_saved_edit_identity_during_play() {
        let mut ctx = context();
        ctx.local_document = false;
        ctx.permissions.live_team_create_authorized = true;
        ctx.permissions.local_play_start_authorized = true;
        let lookup = |id| (id == 9).then_some((100, 200));
        ctx.team_create_ids = edit_team_create_ids(9, None, lookup);
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        // The visible client/server DataModels have distinct IDs.
        for visible_id in [42, 43] {
            ctx.play_document_id = Some(9);
            ctx.team_create_ids = edit_team_create_ids(visible_id, Some(9), lookup);
            assert!(grant.validate_if_suspended(&ctx, true));
            for tool in ["session_info", "play_status", "stop", "team_create_status", "team_create_wait"] {
                assert!(allows_tool_in_context(tool, true, ctx.team_create_ids.is_some(), ctx.permissions), "{tool}");
            }
            assert!(!allows_tool_in_context("run_luau", true, true, ctx.permissions));
        }
        ctx.play_document_id = None;
        ctx.team_create_ids = edit_team_create_ids(9, None, lookup);
        assert!(grant.validate_if_suspended(&ctx, true));
        assert!(allows_tool_in_context("team_create_wait", false, true, ctx.permissions));
        // A real disconnect or different joined document still revokes.
        ctx.team_create_ids = edit_team_create_ids(9, None, |_| None);
        assert!(!grant.validate_if_suspended(&ctx, true));
        ctx.team_create_ids = edit_team_create_ids(9, None, lookup);
        assert!(!grant.validate_if_suspended(&ctx, true));
    }

    #[test]
    fn team_create_keeps_play_luau_and_preview_permissions_separate() {
        let mut ctx = context();
        ctx.local_document = false;
        ctx.team_create_ids = Some((100, 200));
        ctx.permissions.live_team_create_authorized = true;
        // Team Create approval must not implicitly enable the independent preview scope.
        ctx.permissions.experimental_remote_preview = false;

        assert!(!allows_tool_in_context("play", false, true, ctx.permissions));
        assert!(!allows_tool_in_context("screenshot", false, true, ctx.permissions));
        let mut start = ctx.permissions;
        start.local_play_start_authorized = true;
        assert!(allows_tool_in_context("play", false, true, start));

        let mut preview = ctx.permissions;
        preview.experimental_remote_preview = true;
        assert!(allows_tool_in_context("screenshot", false, true, preview));

        assert!(!allows_tool_in_context("run_luau", true, true, ctx.permissions));
        let mut luau = ctx.permissions;
        luau.local_play_luau_authorized = true;
        assert!(allows_tool_in_context("run_luau", true, true, luau));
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
    fn changing_any_optional_permission_revokes_permanently() {
        let ctx = context();
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();
        let mut changed = ctx;
        changed.permissions.local_play_start_authorized = true;
        assert!(!grant.validate(&changed));
        assert!(!grant.validate(&ctx));
    }

    #[test]
    fn optional_background_flows_are_off_by_default() {
        let mut ctx = context();
        ctx.permissions = BackgroundPermissions::default();
        assert!(!allows_tool("checkpoint_create", false, ctx.permissions));
        assert!(!allows_tool("insert_model", false, ctx.permissions));
        assert!(!allows_tool("ui_action", false, ctx.permissions));
        assert!(!allows_tool(
            "cached_viewport_preview",
            false,
            ctx.permissions
        ));
        assert!(allows_tool("bulk_set_properties", false, ctx.permissions));
        assert!(!allows_tool("send_input", true, ctx.permissions));
        assert!(!allows_tool("play_select", true, ctx.permissions));
        assert!(!allows_tool("play_move_tool", true, ctx.permissions));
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
