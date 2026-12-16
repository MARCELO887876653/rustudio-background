//! Explicitly approved Android background session, with a durable project-bound approval.
//! Request authentication and tool permissions remain independent.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackgroundPermissions {
    pub private_checkpoint: bool,
    /// Separate local opt-in: only regular .rbxl/.rbxlx in private MCP-Tests.
    pub private_test_places: bool,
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
    team_create_ids: Option<(u64, u64)>,
    token_digest: [u8; 32],
    permissions: BackgroundPermissions,
    revoked: bool,
}

impl SessionGrant {
    /// Create a runtime grant from a locally approved context. Durable restore
    /// must first verify the saved project, credential and exact permissions.
    pub fn authorize_local(ctx: &LocalContext) -> Option<Self> {
        ctx.eligible().then_some(Self {
            document_id: ctx.document_id,
            play_document_id: ctx.play_document_id,
            team_create_ids: ctx.team_create_ids,
            token_digest: ctx.token_digest,
            permissions: ctx.permissions,
            revoked: false,
        })
    }

    /// Validate the exact document, Team Create identity, token and permissions.
    /// A grant can enter successive separately authorized Play sessions and
    /// return to the same Edit document without consuming its approval.
    fn validate_bindings(&mut self, ctx: &LocalContext, require_background_environment: bool) -> bool {
        let starting_authorized_play = self.play_document_id.is_none()
            && ctx.play_document_id.is_some()
            && self.permissions.local_play_start_authorized
            && ctx.permissions.local_play_start_authorized;
        let ending_authorized_play = self.play_document_id.is_some()
            && ctx.play_document_id.is_none();

        let project_context_valid = ctx.local_document
            || (self.team_create_ids.is_some()
                && ctx.team_create_ids == self.team_create_ids
                && ctx.permissions.live_team_create_authorized);
        if self.revoked
            || self.document_id != ctx.document_id
            || self.team_create_ids != ctx.team_create_ids
            || (self.play_document_id != ctx.play_document_id
                && !starting_authorized_play
                && !ending_authorized_play)
            || self.token_digest != ctx.token_digest
            || self.permissions != ctx.permissions
            || !ctx.authenticated
            || !project_context_valid
        {
            self.revoke();
            return false;
        }
        // Only Android readiness signals are transient. A missing/changed
        // project or lost authentication permanently revokes the grant above.
        if require_background_environment && (!ctx.unlocked || !ctx.service_available) {
            return false;
        }
        if starting_authorized_play {
            self.play_document_id = ctx.play_document_id;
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

/// Stable identity, unlike the runtime Document.id which is recreated on restart.
/// Local approval is for a canonical saved file, never an unnamed/recovery document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectScope {
    LocalFile(PathBuf),
    LocalTestFolder(PathBuf),
    TeamCreate { universe: u64, place: u64 },
}

impl ProjectScope {
    fn matches_context(&self, ctx: &LocalContext) -> bool {
        match self {
            Self::LocalFile(path) => path.is_absolute() && ctx.local_document && ctx.team_create_ids.is_none(),
            Self::LocalTestFolder(path) => path.is_absolute() && ctx.local_document && ctx.team_create_ids.is_none() && ctx.permissions.private_test_places,
            Self::TeamCreate { universe, place } => *universe != 0 && *place != 0
                && ctx.team_create_ids == Some((*universe, *place))
                && ctx.permissions.live_team_create_authorized,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::LocalFile(path) => path.display().to_string(),
            Self::LocalTestFolder(path) => format!("Local test folder: {}", path.display()),
            Self::TeamCreate { universe, place } => format!("Team Create: universo {universe}, place {place}"),
        }
    }
}

/// Stored only after a local foreground UI approval. Contains a digest, not
/// the bearer token. A persisted record never grants another project access.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistentApproval {
    scope: ProjectScope,
    token_digest: [u8; 32],
    permissions: BackgroundPermissions,
}

impl PersistentApproval {
    pub fn authorize_local(scope: ProjectScope, ctx: &LocalContext) -> Option<Self> {
        (ctx.eligible() && scope.matches_context(ctx)).then_some(Self {
            scope,
            token_digest: ctx.token_digest,
            permissions: ctx.permissions,
        })
    }

    pub fn permissions(&self) -> BackgroundPermissions { self.permissions }

    pub fn label(&self) -> String { self.scope.label() }

    pub fn token_matches(&self, digest: [u8; 32]) -> bool {
        self.token_digest == digest
    }

    pub fn matches(&self, scope: Option<&ProjectScope>, ctx: &LocalContext) -> bool {
        scope == Some(&self.scope)
            && self.scope.matches_context(ctx)
            && self.token_matches(ctx.token_digest)
            && self.permissions == ctx.permissions
            && ctx.authenticated
    }

    /// A fresh runtime grant is reconstructed only for the same explicit
    /// durable approval, after Android and the current project are ready.
    pub fn restore(&self, scope: Option<&ProjectScope>, ctx: &LocalContext) -> Option<SessionGrant> {
        if !self.matches(scope, ctx)
            || (ctx.play_document_id.is_some() && !ctx.permissions.local_play_start_authorized)
        {
            return None;
        }
        SessionGrant::authorize_local(ctx)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, String> {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice::<Option<Self>>(&bytes).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Atomic replacement in app-private storage. None is a durable revocation.
    /// Never write a credential or a session ID into this separate file.
    pub fn store(path: &Path, approval: Option<&Self>) -> Result<(), String> {
        use std::io::Write;
        let parent = path.parent().ok_or("Pasta de autorização indisponível")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("approval.tmp");
        let bytes = serde_json::to_vec(&approval).map_err(|e| e.to_string())?;
        let result = (|| -> Result<(), String> {
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut file = opts.open(&tmp).map_err(|e| e.to_string())?;
            file.write_all(&bytes).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())?;
            drop(file);
            std::fs::rename(&tmp, path).map_err(|e| e.to_string())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result
    }
}

// Keep background scope explicit. Experimental flows require separate,
// local opt-ins captured in the saved approval.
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
            | "close_place"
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
            "session_info" | "play_status" | "play_test_report" | "read_output" | "get_source" | "stop" => true,
            "team_create_status" | "team_create_wait" => team_create,
            "screenshot" | "viewport_preview" | "cached_viewport_preview" | "ui_action" => {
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
        "open_place" | "save_place" | "close_place" => permissions.private_test_places,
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

    #[test]
    fn v35_play_capture_requires_preview_opt_in_without_expanding_scope() {
        let mut p = BackgroundPermissions::default();
        assert!(!allows_tool("screenshot", true, p));
        assert!(!allows_tool("viewport_preview", true, p));
        assert!(!allows_tool("ui_action", true, p));
        assert!(allows_tool("get_source", true, p));
        assert!(!allows_tool("set_source", true, p));
        p.experimental_remote_preview = true;
        assert!(allows_tool("screenshot", true, p));
        assert!(allows_tool("viewport_preview", true, p));
        assert!(allows_tool("get_source", true, p));
        assert!(allows_tool("ui_action", true, p));
        assert!(!allows_tool("send_input", true, p));
        assert!(!allows_tool("play_gui_text", true, p));
        p.local_play_gui_authorized = true;
        assert!(allows_tool("play_gui_text", true, p));
        assert!(allows_tool("get_source", true, p));
        assert!(allows_tool("ui_action", true, p));
    }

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
                private_test_places: false,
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
    fn authorized_background_play_start_survives_multiple_sessions() {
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

        // A new Play session of the same Edit document retains approval.
        for id in [10, 11, 12] {
            ctx.play_document_id = Some(id);
            assert!(grant.validate(&ctx));
            assert!(allows_tool("stop", true, ctx.permissions));
            ctx.play_document_id = None;
            assert!(grant.validate(&ctx));
        }
    }

    #[test]
    fn transient_background_readiness_loss_does_not_revoke_runtime_grant() {
        let mut ctx = context();
        let mut grant = SessionGrant::authorize_local(&ctx).unwrap();

        // Android can briefly report the screen or service readiness as absent.
        ctx.unlocked = false;
        assert!(!grant.validate_if_suspended(&ctx, true));
        ctx.unlocked = true;
        ctx.service_available = false;
        assert!(!grant.validate_if_suspended(&ctx, true));

        // Once the same approved project and service are ready again, the grant works.
        ctx.service_available = true;
        assert!(grant.validate_if_suspended(&ctx, true));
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

        // Subsequent authorized Play sessions remain in the same Edit scope.
        ctx.play_document_id = Some(ctx.document_id + 1);
        assert!(grant.validate_if_suspended(&ctx, true));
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
    fn invalid_project_or_auth_contexts_revoke_existing_grants() {
        let ctx = context();
        for changed in [
            LocalContext {
                local_document: false,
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
    fn durable_approval_survives_disk_round_trip_and_new_runtime_document() {
        let mut ctx = context();
        ctx.local_document = false;
        ctx.team_create_ids = Some((100, 200));
        ctx.permissions.live_team_create_authorized = true;
        ctx.permissions.local_play_start_authorized = true;
        let scope = ProjectScope::TeamCreate { universe: 100, place: 200 };
        let approval = PersistentApproval::authorize_local(scope.clone(), &ctx).unwrap();
        let dir = std::env::temp_dir().join(format!("rustudio-v32-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let file = dir.join("background.json");
        PersistentApproval::store(&file, Some(&approval)).unwrap();
        // New process: runtime ID changes, durable place and token do not.
        drop(approval);
        ctx.document_id = 128;
        let loaded = PersistentApproval::load(&file).unwrap().unwrap();
        let mut grant = loaded.restore(Some(&scope), &ctx).unwrap();
        for id in [128, 129, 130] {
            ctx.play_document_id = Some(id);
            assert!(grant.validate(&ctx));
            assert!(allows_tool_in_context("stop", true, true, loaded.permissions()));
            ctx.play_document_id = None;
            assert!(grant.validate(&ctx));
        }
        // Explicit revoke persists across another load, not just in RAM.
        PersistentApproval::store(&file, None).unwrap();
        assert!(PersistentApproval::load(&file).unwrap().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn v38_test_folder_scope_requires_explicit_local_approval() {
        let mut ctx = context();
        let scope = ProjectScope::LocalTestFolder(PathBuf::from("/private/MCP-Tests"));
        assert!(PersistentApproval::authorize_local(scope.clone(), &ctx).is_none());
        ctx.permissions.private_test_places = true;
        let approval = PersistentApproval::authorize_local(scope.clone(), &ctx).unwrap();
        for tool in ["open_place", "save_place", "close_place"] {
            assert!(allows_tool(tool, false, ctx.permissions));
            assert!(!allows_tool(tool, true, ctx.permissions));
            assert!(!allows_tool_in_context(tool, false, true, ctx.permissions));
        }
        assert!(approval.restore(Some(&scope), &LocalContext { document_id: 100, ..ctx }).is_some());
        assert!(approval.restore(Some(&ProjectScope::LocalFile(PathBuf::from("/private/other.rbxl"))), &ctx).is_none());
        assert!(approval.restore(Some(&scope), &LocalContext { token_digest: [8; 32], ..ctx }).is_none());
    }

    #[test]
    fn durable_scope_never_restores_for_another_project_token_or_permission() {
        let ctx = context();
        let scope = ProjectScope::LocalFile(PathBuf::from("/private/approved.rbxl"));
        let approval = PersistentApproval::authorize_local(scope.clone(), &ctx).unwrap();
        let other = ProjectScope::LocalFile(PathBuf::from("/private/other.rbxl"));
        assert!(approval.restore(Some(&other), &ctx).is_none());
        assert!(approval.restore(None, &ctx).is_none());
        assert!(approval.restore(Some(&scope), &LocalContext { token_digest: [8; 32], ..ctx }).is_none());
        assert!(approval.restore(Some(&scope), &LocalContext { authenticated: false, ..ctx }).is_none());
        let mut changed = ctx;
        changed.permissions.local_play_luau_authorized = true;
        assert!(approval.restore(Some(&scope), &changed).is_none());
        assert!(approval.restore(Some(&scope), &LocalContext { document_id: 99, ..ctx }).is_some());
    }

    #[test]
    fn durable_approval_pauses_during_lock_service_loss_and_team_disconnect() {
        let mut ctx = context();
        ctx.local_document = false;
        ctx.team_create_ids = Some((100, 200));
        ctx.permissions.live_team_create_authorized = true;
        let scope = ProjectScope::TeamCreate { universe: 100, place: 200 };
        let approval = PersistentApproval::authorize_local(scope.clone(), &ctx).unwrap();
        assert!(approval.restore(Some(&scope), &LocalContext { unlocked: false, ..ctx }).is_none());
        assert!(approval.restore(Some(&scope), &LocalContext { service_available: false, ..ctx }).is_none());
        assert!(approval.restore(Some(&scope), &LocalContext { team_create_ids: None, ..ctx }).is_none());
        assert!(approval.restore(Some(&scope), &LocalContext { team_create_ids: Some((100, 201)), ..ctx }).is_none());
        assert!(approval.restore(Some(&scope), &ctx).is_some());
        // Background Play opt-in still required.
        ctx.play_document_id = Some(9);
        assert!(approval.restore(Some(&scope), &ctx).is_none());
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
