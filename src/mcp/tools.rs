//! The tools the MCP server offers: name, group, whether a call changes
//! something, the description an agent reads and the input schema. Every
//! tool is always listed (a client may cache the list); a call to one whose
//! group is off in the panel fails with a message saying which switch.

use serde_json::{json, Value as J};

use super::settings::Group;

pub struct ToolDef {
    pub name: &'static str,
    pub group: Group,
    /// Changes the place, the session or the files (confirmation applies).
    pub write: bool,
    /// Writes the edit DataModel: refused during Play, and needs the live
    /// group when the open place is a Team Create session.
    pub doc_write: bool,
    pub description: &'static str,
    /// The `properties` of the input object schema, as JSON text.
    pub props: &'static str,
    pub required: &'static [&'static str],
}

const PATH: &str = r##"{"type": "string", "description": "An instance path as GetFullName gives it (\"Workspace.Map.Door\", \"game.ServerScriptService.Main\"; a name with dots or brackets is written [\"a.b\"]), or an id from get_tree (\"#1a2b…\")"}"##;

macro_rules! tool {
    ($name:literal, $group:ident, $write:literal, $doc:literal, $desc:literal, $props:expr, [$($req:literal),*]) => {
        ToolDef { name: $name, group: Group::$group, write: $write, doc_write: $doc, description: $desc, props: $props, required: &[$($req),*] }
    };
}

pub static TOOLS: &[ToolDef] = &[
    // ---- read
    tool!("bee_inspect", Read, false, false,
        "Inspect a rig before animating (rig path/id, defaults to focused Clip Editor+ actor). Returns exact part names, parent joints, rest transforms, saved clips, actors, and active tracks, frames, markers and event module. Use get_tree to locate Models. Edit mode only.",
        r#"{"rig":PATH}"#, []),
    tool!("bee_open", Edit, true, true,
        "Open Clip Editor+ and focus a rig, retaining other actors. Pass new_clip to create a named clip, saved_clip for an AnimSaves path/id, or neither to focus without replacing. Save dirty work before switching clips. Returns clip_id for edits.",
        r#"{"rig":PATH,"new_clip":{"type":"string"},"saved_clip":PATH,"fps":{"type":"integer","minimum":1,"maximum":120,"description":"New clips only, default 30."}}"#, ["rig"]),
    tool!("bee_edit", Edit, true, true,
        "One undoable Clip Editor+ batch on the focused clip. Poses run in list order. copy_frame copies sampled tracks, mirror swaps Left/Right and reflects X. Then key joints in order. Local position in unscaled studs and XYZ Euler rotation in degrees (omitted components keep sampled values). ik_target solves the limb to a world position in studs, optional rotation is world XYZ. Easing is applied to the written keys. Markers share the linked event ModuleScript; edit its source with set_source. Follow with bee_sample to measure motion.",
        r#"{"clip_id":{"type":"string"},"looping":{"type":"boolean"},"poses":{"type":"array","maxItems":256,"items":{"type":"object","required":["frame"],"properties":{"frame":{"type":"integer","minimum":0},"copy_frame":{"type":"integer","minimum":0},"mirror":{"type":"boolean"},"easing":{"enum":["Linear","Smooth","Snappy","EaseIn","EaseOut","Bounce","Elastic","Constant"]},"joints":{"type":"array","items":{"type":"object","required":["part"],"properties":{"part":{"type":"string"},"position":VEC3,"rotation":VEC3,"ik_target":VEC3,"delete":{"type":"boolean"},"easing":{"enum":["Linear","Smooth","Snappy","EaseIn","EaseOut","Bounce","Elastic","Constant"]}}}}}}},"markers":{"type":"array","maxItems":256,"items":{"type":"object","required":["frame","name"],"properties":{"frame":{"type":"integer","minimum":0},"name":{"type":"string"},"parameter":{"type":"string"},"delete":{"type":"boolean"}}}}}"#, ["clip_id"]),
    tool!("bee_sample", Read, false, false,
        "Sample the focused clip at increasing frame numbers without moving the playhead. Returns local and world transforms (XYZ degrees), displacement from first sample, largest step, and endpoint errors. Sample planted feet across stance for slide, first and last frames for loop seams. World transforms are unavailable for bones.",
        r#"{"clip_id":{"type":"string"},"frames":{"type":"array","minItems":1,"maxItems":128,"items":{"type":"integer","minimum":0}},"parts":{"type":"array","minItems":1,"maxItems":64,"items":{"type":"string"}}}"#, ["clip_id","frames","parts"]),
    tool!("bee_seek", Edit, true, true,
        "Pause and pose all Clip Editor+ actors and scene tracks at a focused clip frame without firing marker scripts. Use screenshot next for visual review.",
        r#"{"clip_id":{"type":"string"},"frame":{"type":"integer","minimum":0}}"#, ["clip_id","frame"]),
    tool!("bee_clip", Edit, true, true,
        "Undo or redo a focused clip edit, or save the clip into the rig's AnimSaves. Save updates a previously opened clip; replacing another same-name save needs overwrite. Use save_place separately to persist the place.",
        r#"{"clip_id":{"type":"string"},"action":{"enum":["undo","redo","save"]},"overwrite":{"type":"boolean"}}"#, ["clip_id","action"]),
    tool!("session_info", Read, false, false,
        "This rustudio window: pid, title, the open place (file, Roblox place, live Team Create session), mode (edit / play / run and the side shown), whether it has unsaved changes, instance count, which MCP tool groups are on, and the other rustudio windows with MCP on (their URLs).",
        "{}", []),
    tool!("recovery_status", Read, false, false,
        "Reports automatic recovery progress, committed document revision, current revision, last save time and write failure state without reading files or modifying the place.",
        "{}", []),
    tool!("recovery_list", Places, false, false,
        "Lists dead-session local Place recoveries and verified private exports without exposing source paths. Includes legacy raw .rbxl/.rbxlx files that have no metadata.",
        "{}", []),
    tool!("recovery_export", Places, true, false,
        "Copies one dead-session local Place recovery into private MCP-Recovered storage with a SHA-256 manifest. Supports legacy raw .rbxl/.rbxlx files. Never overwrites an export; cloud/project-linked and active-session files are excluded. Android background requires the separate private recovery export permission.",
        r#"{"id":{"type":"string","minLength":1,"maxLength":48,"pattern":"^[A-Za-z0-9_-]+$"}}"#, ["id"]),
    tool!("recovery_restore", Places, true, true,
        "Foreground only: verifies and opens a private MCP-Recovered export as a new unsaved local Place copy. Refuses damaged exports and unsaved current edits unless discard_changes is explicitly true.",
        r#"{"id":{"type":"string","minLength":1,"maxLength":48,"pattern":"^[A-Za-z0-9_-]+$"},"discard_changes":{"type":"boolean"}}"#, ["id"]),
    tool!("get_tree", Read, false, false,
        "Lists instances under a path, paged: path, class, id and child count each. Without filters it lists `depth` levels (default 1); with `class` / `name` it searches the whole subtree. Use `offset` with the returned `next_offset` for more.",
        r#"{"path": {"type": "string", "description": "Where to start (default \"game\"); a path or an id"},
            "depth": {"type": "integer", "minimum": 1, "maximum": 64},
            "class": {"type": "string", "description": "Only instances of this class or a subclass (IsA), e.g. \"LuaSourceContainer\", \"BasePart\""},
            "name": {"type": "string", "description": "Only names containing this (case-insensitive)"},
            "offset": {"type": "integer", "minimum": 0},
            "limit": {"type": "integer", "minimum": 1, "maximum": 2000, "description": "Default 200"}}"#, []),
    tool!("get_properties", Read, false, false,
        "An instance's class, path, properties (as project-file JSON: [x, y, z], enum names, …), attributes and tags. Lists the properties the instance has stored, or the ones named in `properties` (with defaults). Script Source is left out unless named (its length is given): use get_source.",
        r#"{"path": PATH, "properties": {"type": "array", "items": {"type": "string"}}}"#, ["path"]),
    tool!("get_source", Read, false, false,
        "A script's Source, optionally a line range (1-based, inclusive). Lines come back numbered. During Play target edit reads the saved project; shown (default) reads the displayed DataModel.",
        r#"{"path": PATH, "target":{"enum":["shown","edit"]}, "start_line": {"type": "integer", "minimum": 1}, "end_line": {"type": "integer", "minimum": 1}}"#, ["path"]),
    tool!("get_bytecode", Read, false, false,
        "Compiles a script (by `path` in the open place, using its live editor buffer if open, or inline `source`) with Roblox Studio's Luau compiler and returns disassembled Luau bytecode, compiler optimization remarks, annotated CodeGen IR or native x86_64/ARM64 assembly, or raw hex, plus instruction/size stats and O0 optimization delta. Useful for verifying inlining, FASTCALL lowering, closure captures, and `--!native` type specialization.",
        r#"{"path": PATH,
            "source": {"type": "string", "description": "Inline Luau source to compile instead of reading a script from the place"},
            "mode": {"enum": ["bytecode", "remarks", "ir", "asm", "hex"], "description": "Output view (default \"bytecode\")"},
            "opt_level": {"type": "integer", "minimum": 0, "maximum": 2, "description": "Luau optimization level: 0 none, 1 baseline (Studio edit), 2 full + inlining (default 2)"},
            "debug_level": {"type": "integer", "minimum": 0, "maximum": 2, "description": "Debug info level: 0 none, 1 lines + names (default), 2 full locals"},
            "type_info_level": {"type": "integer", "minimum": 0, "maximum": 1, "description": "Type info level: 0 native modules only, 1 all modules (default 1)"},
            "target": {"enum": ["host", "x64_sysv", "x64_win", "arm64"], "description": "Native CodeGen target for ir/asm modes (default \"host\")"},
            "include_source": {"type": "boolean", "description": "Interleave source lines (default true)"},
            "include_remarks": {"type": "boolean", "description": "Include compiler optimization remarks (default true)"},
            "include_constants": {"type": "boolean", "description": "Include constants table (default false)"},
            "include_locals": {"type": "boolean", "description": "Include local variable live ranges (default false)"},
            "include_types": {"type": "boolean", "description": "Include bytecode type annotations (default false)"},
            "function": {"type": "string", "description": "Optional case-insensitive substring filter on function headers (e.g. \"stepVelocity\") to return only matching functions"},
            "max_lines": {"type": "integer", "minimum": 1, "maximum": 10000, "description": "Maximum output lines returned (default 400)"}}"#, []),
    tool!("grep_scripts", Read, false, false,
        "Searches every script's Source for a substring (case-sensitive); returns path:line: text for each match.",
        r#"{"pattern": {"type": "string"}, "limit": {"type": "integer", "minimum": 1, "maximum": 2000, "description": "Default 200 matches"}}"#, ["pattern"]),
    tool!("read_output", Read, false, false,
        "The Output panel's lines since a cursor (each line has a `seq`; pass the returned `next` back as `since` to tail). Filter by level and text. The first call without `since` returns the last `limit` lines.",
        r#"{"since": {"type": "integer", "minimum": 0}, "levels": {"type": "array", "items": {"enum": ["print", "info", "warn", "error"]}}, "contains": {"type": "string"}, "limit": {"type": "integer", "minimum": 1, "maximum": 5000, "description": "Default 200"}}"#, []),
    tool!("screenshot", Read, false, false,
        "A PNG of the 3D view. Foreground capture waits for the viewport to settle and can save to path. Android background access requires the separate experimental remote-preview permission and reads the retained GPU 3D viewport target directly when available, without requiring an MCP preview cache; this is the last completed render frame, not a new background redraw, and may not include changes after suspension. Play captures use the current composed game image. Background PNG saving is limited to a new file in private MCP-Screenshots; use @screenshot/name.png or omit path to receive the image only.",
        r#"{"path": {"type": "string", "description": "Also save PNG (foreground absolute path; Android background @screenshot/name.png or absolute path inside private MCP-Screenshots, new files only)"}}"#, []),
    tool!("viewport_preview", Read, false, false,
        "Native 3D viewport preview, downscaled to at most 640 pixels on either axis. No OS screen capture or file writes. Android background access requires the separate experimental remote-preview permission and reads the retained GPU 3D target without requiring a cached MCP preview; it returns the last completed render frame, not a new background redraw.",
        "{}", []),
    tool!("cached_viewport_preview", Read, false, false,
        "Android only: returns an explicitly requested foreground preview cached in memory for the current document revision and separately approved experimental remote-preview permission. Includes age; never a live background render.",
        "{}", []),
    tool!("play_status", Read, false, false,
        "Reports edit/play/run mode, startup state (edit/starting/running), started flag and active simulation sides without changing the game.",
        "{}", []),
    tool!("play_test_report", Read, false, false,
        "Returns a compact live Playtest report: shown side, player spawn/death state, camera, selected Explorer paths, active editor tool, and recent Output errors/warnings. Read-only; requires an active Play or Run session.",
        "{}", []),
    tool!("list_plugins", Read, false, false,
        "The Studio plugins loaded in this window: id, name, file, whether running, errors.",
        "{}", []),
    tool!("file_sync_status", Read, false, false,
        "File Sync (the File Sync button): the Rojo / Argon project attached to this window's place, if any — project file, place, mapped paths and whether the place has them, changes waiting for an OK (with the reason: threshold, live guard, attach preview), live script commits being followed (sent / conflict), the last sync, the error, the settings that matter, and the last `log_lines` log entries (each change with its file and, in live places, sent / confirmed / failed).",
        r#"{"log_lines": {"type": "integer", "minimum": 0, "maximum": 500, "description": "Default 30"}}"#, []),
    tool!("file_sync_diff", Read, false, false,
        "Compares every file of the attached project with the open place and lists what \"files win\" would change now (create / set / delete, with the file each comes from); changes nothing. Use it to see whether the window has what's on disk. source_diffs adds line diffs of script sources.",
        r#"{"source_diffs": {"type": "boolean", "description": "Default false"}, "diff_lines": {"type": "integer", "minimum": 1, "maximum": 5000, "description": "Lines per script diff, default 200"}}"#, []),
    tool!("team_create_status", Read, false, false,
        "The live Team Create session of this window, if any: joining / connected, place and universe, script_editing_mode (\"live\" for Live Scripting vs \"drafts\" for Collaborative Editing), instance count, edits that could not be sent (unsynced) and why, the edits sent in the last 10 s (a disconnect may still drop those), script drafts (path, submitted, conflicting) and script commits waiting for the server. Android background requires the separate Team Create opt-in bound to this exact joined universe/place; writes additionally require the Live tool group. The server doesn't acknowledge plain edits: a rejected one ends the connection, and edits that can't be sent are warned about in the Output (team_create_wait collects them).",
        "{}", []),
    tool!("gpu_memory", Read, false, false,
        "What this window holds in graphics memory (on an integrated GPU that is system RAM): bytes allocated and reserved, and the allocations grouped by label, largest first (count, bytes). Use it to find what a place costs before and after a change.",
        r#"{"top": {"type": "integer", "minimum": 1, "maximum": 200, "description": "Groups to list (default 30)"}}"#, []),
    tool!("mesh_cost", Read, false, false,
        "Which meshes the place spends its triangles on: per mesh asset the parts that use it, its triangles at full detail and at each coarser level it carries (none: it draws at full detail from any distance), and parts x triangles, largest first, with one part as an example. Meshes not loaded yet are counted as unloaded.",
        r#"{"top": {"type": "integer", "minimum": 1, "maximum": 500, "description": "Meshes to list (default 30)"}}"#, []),
    tool!("capture_profile", Read, false, false,
        "Records a live MicroProfiler + Luau Script Profiler capture from this window for `seconds` (default 3) and returns the structured JSON report (frame times, lanes, hottest scopes with self/incl ms & source locations, frame spikes with culprits, counters, and top Luau scripts/functions). Works in Edit or Play mode. Pass `save_path` to also write a `.rsprof` (opens in View > MicroProfiler or profile_diff) or `.json` Chrome trace.",
        r#"{"seconds": {"type": "number", "minimum": 0.2, "maximum": 60, "description": "Duration to record in seconds (default 3)"},
            "scripts": {"type": "boolean", "description": "Also run the Luau Script Profiler during the capture (default true)"},
            "exact": {"type": "boolean", "description": "Exact per-function Luau timing instead of sampling (slower; implies scripts, default false)"},
            "sample_hz": {"type": "integer", "minimum": 50, "maximum": 10000, "description": "Luau Script Profiler sampling frequency in Hz (default 1000)"},
            "instr": {"type": "boolean", "description": "Also count retired CPU instructions (Linux) / cycles (Windows) per scope (default false)"},
            "gpu": {"type": "boolean", "description": "Include GPU pass timing (default true)"},
            "top": {"type": "integer", "minimum": 1, "maximum": 200, "description": "Top scopes / scripts / functions to include (default 25)"},
            "spikes": {"type": "integer", "minimum": 0, "maximum": 50, "description": "Worst display frames to include with culprits (default 5)"},
            "save_path": {"type": "string", "description": "Optional absolute path to also save the capture (.rsprof native or .json Chrome trace)"}}"#, []),
    tool!("profile_diff", Read, false, false,
        "Compares two saved profiler captures (.rsprof or Chrome trace) and returns frame deltas, verdicts, and the top changed scopes.",
        r#"{"before": {"type": "string", "description": "Absolute path to the baseline capture file"},
            "after": {"type": "string", "description": "Absolute path to the new capture file"},
            "top": {"type": "integer", "minimum": 1, "maximum": 200, "description": "Top changed scopes to include (default 25)"}}"#, ["before", "after"]),
    tool!("inspect_pixel", Read, false, false,
        "Inspects one pixel in the 3D viewport and returns every path that produced it: pass-by-pass HDR/sRGB color waterfall (scene, split water/glass, SSAO, WorldGui/FX, ForceField, DoF, Bloom, SunRays, Blur, tonemap, adornments, highlights), per-fragment WGSL shading math and overdraw count, multi-hit 3D world geometry/terrain stack, lighting/shadow/lightgrid/local-light attribution, and 2D GUI layers. Pass normalized `u`/`v` (0..1) or display pixel `x`/`y` (defaults to viewport center).",
        r#"{"u": {"type": "number", "minimum": 0, "maximum": 1, "description": "Normalized horizontal viewport coordinate (0=left, 1=right)"},
            "v": {"type": "number", "minimum": 0, "maximum": 1, "description": "Normalized vertical viewport coordinate (0=top, 1=bottom)"},
            "x": {"type": "integer", "minimum": 0, "description": "Display texture X pixel coordinate (overrides u when set)"},
            "y": {"type": "integer", "minimum": 0, "description": "Display texture Y pixel coordinate (overrides v when set)"},
            "include_shader_probe": {"type": "boolean", "description": "Also capture WGSL @group(3) shading terms and overdraw count when supported (default true)"}}"#, []),
    tool!("get_badge", Read, false, false,
        "Gets full details for a Roblox badge by `badge_id` (name, description, displayName, displayDescription, enabled, iconImageId, icon_content_id, created, updated, award statistics, and awardingUniverse). Optionally also fetches all localizations (`include_localizations`) and thumbnail URL (`include_thumbnail`).",
        r#"{"badge_id": {"type": "integer", "minimum": 1, "description": "Roblox badge ID"},
            "include_localizations": {"type": "boolean", "description": "Also fetch localized names, descriptions, and icons (default false)"},
            "include_thumbnail": {"type": "boolean", "description": "Also fetch the badge icon thumbnail URL (default false)"}}"#, ["badge_id"]),
    tool!("list_badges", Read, false, false,
        "Lists badges belonging to a Roblox experience (`universe_id`, defaulting to the open cloud place's universe). Supports sorting by `Rank` or `DateCreated`, pagination (`limit`, `cursor`), or `all: true` to fetch every page automatically.",
        r#"{"universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"},
            "sort_by": {"enum": ["Rank", "DateCreated"], "description": "Sort key"},
            "sort_order": {"enum": ["Asc", "Desc"], "description": "Sort direction"},
            "limit": {"type": "integer", "minimum": 10, "maximum": 100, "description": "Page size: 10, 25, 50, or 100 (default 50)"},
            "cursor": {"type": "string", "description": "Pagination cursor from a previous call"},
            "all": {"type": "boolean", "description": "Auto-paginate through all pages (default false)"}}"#, []),
    tool!("get_badge_metadata", Read, false, false,
        "Gets Roblox badge system metadata (creation price, max name/description lengths, default badge icon asset ID) plus, when `universe_id` is passed or a Roblox place is open, the experience's remaining daily free-badge quota (`free_badges_quota`) and whether the signed-in user is authorized to reorder badges (`reorder_authorization`).",
        r#"{"universe_id": {"type": "integer", "minimum": 1, "description": "Optional experience universe ID (defaults to the open Roblox place's universe if one is open)"}}"#, []),
    tool!("get_user_badges", Read, false, false,
        "Queries a Roblox user's awarded badges (`user_id`, defaulting to the signed-in account). With neither `badge_id` nor `badge_ids`, lists all badges awarded to the user (paged or `all: true`). With `badge_id`, returns whether/when that single badge was awarded. With `badge_ids`, batch-checks awarded dates (auto-chunked in batches of 100).",
        r#"{"user_id": {"type": "integer", "minimum": 1, "description": "Roblox user ID (defaults to the signed-in user)"},
            "badge_id": {"type": "integer", "minimum": 1, "description": "Check awarded status/date for a single badge"},
            "badge_ids": {"type": "array", "items": {"type": "integer", "minimum": 1}, "description": "Batch-check awarded dates for multiple badge IDs"},
            "limit": {"type": "integer", "minimum": 10, "maximum": 100, "description": "Page size when listing user badges: 10, 25, 50, or 100 (default 50)"},
            "cursor": {"type": "string", "description": "Pagination cursor when listing user badges"},
            "sort_order": {"enum": ["Asc", "Desc"], "description": "Sort direction when listing user badges"},
            "all": {"type": "boolean", "description": "Auto-paginate through all pages when listing user badges (default false)"}}"#, []),
    tool!("get_badge_icons", Read, false, false,
        "Gets badge icon thumbnail URLs (`thumbnails.roblox.com/v1/badges/icons`) for `badge_ids` (auto-chunked in batches of 100) and/or localized badge icons (`gameinternationalization.roblox.com/v1/badges/{badgeId}/icons`) for `badge_id`.",
        r#"{"badge_ids": {"type": "array", "items": {"type": "integer", "minimum": 1}, "description": "Badge IDs to fetch thumbnail URLs for"},
            "size": {"enum": ["150x150"], "description": "Thumbnail size (default \"150x150\")"},
            "format": {"enum": ["Png", "Webp"], "description": "Thumbnail format (default \"Png\")"},
            "is_circular": {"type": "boolean", "description": "Circular badge thumbnail (default false)"},
            "badge_id": {"type": "integer", "minimum": 1, "description": "Badge ID to fetch all localized icons for"},
            "width": {"type": "integer", "minimum": 1, "description": "Optional width filter for localized icons"},
            "height": {"type": "integer", "minimum": 1, "description": "Optional height filter for localized icons"}}"#, []),
    tool!("get_badge_localizations", Read, false, false,
        "Gets all localized names, descriptions, and (by default) localized icons configured for a Roblox badge (`badge_id`).",
        r#"{"badge_id": {"type": "integer", "minimum": 1, "description": "Roblox badge ID"},
            "include_icons": {"type": "boolean", "description": "Also fetch localized icon entries (default true)"},
            "width": {"type": "integer", "minimum": 1, "description": "Optional width filter for localized icons"},
            "height": {"type": "integer", "minimum": 1, "description": "Optional height filter for localized icons"}}"#, ["badge_id"]),
    tool!("list_game_passes", Read, false, false,
        "Lists Game Passes belonging to a Roblox experience (`universe_id`, defaulting to the open cloud place's universe). Supports pagination (`page_size` 1..=100, `page_token`) or `fetch_all: true` to fetch every page automatically.",
        r#"{"universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"},
            "page_size": {"type": "integer", "minimum": 1, "maximum": 100, "description": "Page size: 1..=100 (default 50)"},
            "page_token": {"type": "string", "description": "Pagination token from a previous call"},
            "fetch_all": {"type": "boolean", "description": "Auto-paginate through all pages (default false)"}}"#, []),
    tool!("get_game_pass", Read, false, false,
        "Gets full creator details for a Roblox Game Pass (`game_pass_id`) in an experience (`universe_id`, defaulting to the open cloud place's universe), optionally including its thumbnail URL (`include_thumbnail`).",
        r#"{"game_pass_id": {"type": "integer", "minimum": 1, "description": "Roblox Game Pass ID"},
            "universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"},
            "include_thumbnail": {"type": "boolean", "description": "Also fetch the Game Pass icon thumbnail URL (default false)"}}"#, ["game_pass_id"]),
    tool!("list_developer_products", Read, false, false,
        "Lists Developer Products belonging to a Roblox experience (`universe_id`, defaulting to the open cloud place's universe). Supports pagination (`page_size` 1..=100, `page_token`) or `fetch_all: true` to fetch every page automatically.",
        r#"{"universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"},
            "page_size": {"type": "integer", "minimum": 1, "maximum": 100, "description": "Page size: 1..=100 (default 50)"},
            "page_token": {"type": "string", "description": "Pagination token from a previous call"},
            "fetch_all": {"type": "boolean", "description": "Auto-paginate through all pages (default false)"}}"#, []),
    tool!("get_developer_product", Read, false, false,
        "Gets full creator details for a Roblox Developer Product (`product_id`) in an experience (`universe_id`, defaulting to the open cloud place's universe).",
        r#"{"product_id": {"type": "integer", "minimum": 1, "description": "Roblox Developer Product ID"},
            "universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"}}"#, ["product_id"]),
    tool!("list_subscriptions", Read, false, false,
        "Lists Experience Subscriptions belonging to a Roblox experience (`universe_id`, defaulting to the open cloud place's universe). Supports pagination (`page_token`) or `fetch_all: true` to fetch every page automatically.",
        r#"{"universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"},
            "page_token": {"type": "string", "description": "Pagination token from a previous call"},
            "fetch_all": {"type": "boolean", "description": "Auto-paginate through all pages (default false)"}}"#, []),
    tool!("get_subscription", Read, false, false,
        "Gets full details for an Experience Subscription (`subscription_id`) in a Roblox experience (`universe_id`, defaulting to the open cloud place's universe).",
        r#"{"subscription_id": {"type": "string", "description": "Roblox Experience Subscription ID"},
            "universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"}}"#, ["subscription_id"]),
    tool!("get_monetization_settings", Read, false, false,
        "Gets an experience's monetization settings and summary: Paid Access (`is_for_sale`, `price`), Private/VIP Servers (`allow_private_servers`, `private_server_price`, `active_vip_servers`, `active_vip_subscriptions`), `allow_third_party_sales`, `allow_rewarded_ads`, `rewarded_ads_eligible`, marketplace `tax_rate` / `minimum_fee`, and counts for `game_passes`, `dev_products`, `subscriptions`, and `badges`.",
        r#"{"universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"}}"#, []),
    // ---- edit
    tool!("run_luau", Edit, true, false,
        "Runs Luau like the Command Bar and returns the chunk's return values (as JSON; Instances as full names) and the Output printed while it ran. target \"edit\" (default) runs in the edit DataModel (Edit group; on live Team Create its writes need the Live group); \"server\" / \"client\" run in the Play DataModels (Play group). Android background: local Play targets require the separate local Play Luau opt-in; joined Team Create edit targets require the separate Team Create opt-in plus Edit and Live groups. All Android background targets are limited to 256 KiB of UTF-8 code per call and 30 seconds; edit target is foreground-only outside an approved Team Create session. The chunk may yield (task.wait).",
        r#"{"code": {"type": "string"}, "target": {"enum": ["edit", "server", "client"]}, "timeout": {"type": "number", "minimum": 0.1, "maximum": 600, "description": "Seconds, default 15"}}"#, ["code"]),
    tool!("set_properties", Edit, true, true,
        "Sets properties, attributes and tags of one instance as one undo step. Values are project-file JSON (Rojo): true, 4, \"Neon\", [1, 2, 3], [r, g, b] (0-1, or 0-255 when a part's Color has a component above 1), {\"Vector3\": [1,2,3]} for an explicit type. Name renames. Attributes: {name: value or null to remove}. Everything is checked before anything changes.",
        r#"{"path": PATH, "properties": {"type": "object"}, "attributes": {"type": "object"}, "tags": {"type": "array", "items": {"type": "string"}, "description": "Replaces the instance's tags"}}"#, ["path"]),
    tool!("bulk_set_properties", Edit, true, true,
        "Validates up to 256 local BaseParts and edits their common geometry/material properties as a single undo step. Preview only by default; set dry_run=false to apply. No scripts, parenting, cloud places or duplicate instances.",
        r#"{"edits":{"type":"array","minItems":1,"maxItems":256,"items":{"type":"object","required":["path","properties"],"properties":{"path":{"type":"string"},"properties":{"type":"object"}}}},"dry_run":{"type":"boolean","default":true}}"#, ["edits"]),
    tool!("set_source", Edit, true, true,
        "Replaces a script's Source (one undo step). On a live Team Create place this syncs automatically in Live Scripting mode, or makes a private draft when Collaborative Editing is enabled (commit drafts with team_create_commit_drafts).",
        r#"{"path": PATH, "source": {"type": "string"}}"#, ["path", "source"]),
    tool!("create_instance", Edit, true, true,
        "Creates an instance under `parent` with optional name and properties (project-file JSON values). Returns its path and id.",
        r#"{"parent": PATH, "class": {"type": "string"}, "name": {"type": "string"}, "properties": {"type": "object"}}"#, ["parent", "class"]),
    tool!("clone_instance", Edit, true, true,
        "Copies an instance (with its descendants) under `parent` (default: its own parent). Returns the copy's path and id.",
        r#"{"path": PATH, "parent": PATH}"#, ["path"]),
    tool!("delete_instances", Edit, true, true,
        "Deletes instances (and their descendants) in one undo step. Services and the DataModel can't be deleted.",
        r#"{"paths": {"type": "array", "items": PATH}}"#, ["paths"]),
    tool!("move_instance", Edit, true, true,
        "Moves an instance under a new parent and/or renames it.",
        r#"{"path": PATH, "parent": PATH, "name": {"type": "string"}}"#, ["path"]),
    tool!("file_transfer_begin", Edit, true, false,
        "Starts an authenticated local MCP file transfer into private MCP-Imports storage. No Roblox HTTP requests. Declare the exact byte size and SHA-256 first. Maximum 64 MiB per file (32 MiB in an approved Android Background Session); one active transfer at a time. Then send ordered base64 chunks with file_transfer_chunk (maximum 256 KiB decoded per call), followed by file_transfer_finish.",
        r#"{"filename":{"type":"string","maxLength":128},"size_bytes":{"type":"integer","minimum":1,"maximum":67108864},"sha256":{"type":"string","minLength":64,"maxLength":64}}"#, ["filename","size_bytes","sha256"]),
    tool!("file_transfer_chunk", Edit, false, false,
        "Appends one ordered base64 chunk to an already approved MCP file transfer. Each chunk is at most 256 KiB decoded (about 350 KiB base64); index starts at 0 and must increase by 1. Returns received bytes and next index. The private file is not imported until verification and a separate import_uploaded_file call.",
        r#"{"upload_id":{"type":"string","minLength":24,"maxLength":24},"index":{"type":"integer","minimum":0},"data":{"type":"string","maxLength":349528}}"#, ["upload_id","index","data"]),
    tool!("file_transfer_finish", Edit, true, false,
        "Finalizes the transfer only when the declared byte count and SHA-256 match. Keeps the verified file in private MCP-Imports storage and returns its path. Then call import_uploaded_file for models/assets, or open_place for RBXL/RBXLX place files. A mismatch discards the invalid transfer.",
        r#"{"upload_id":{"type":"string","minLength":24,"maxLength":24}}"#, ["upload_id"]),
    tool!("import_uploaded_file", Edit, true, true,
        "Imports a SHA-256-verified file previously received by file_transfer_* directly into the current project (RBXM/RBXMX, meshes, images and audio). Android Background Session requires the separate staged-import opt-in and accepts only approved visual/audio classes, no scripts, up to 32 MiB and 2,048 instances. Self-contained GLB preview uses native embedded textures and bounded geometry expansion; no cloud upload. Team Create also requires its separate background opt-in plus Edit and Live groups. RBXL/RBXLX are staged for open_place instead.",
        r#"{"upload_id":{"type":"string","minLength":24,"maxLength":24},"parent":{"type":"string"},"allow_scripts":{"type":"boolean","default":false}}"#, ["upload_id"]),
    tool!("insert_model", Edit, true, true,
        "Inserts a model under parent (default Workspace). Foreground: .rbxm/.rbxmx up to 64 MiB. Approved Android background: a direct .rbxmx or verified completed upload from the private MCP-Imports folder, up to 32 MiB, with visual-only classes and an explicit staged-visual-import permission. Use @model/name.rbxmx or @upload/<upload_id> after file_transfer_finish. Preview with dry_run; no scripts or arbitrary paths in background.",
        r#"{"file":{"type":"string","description":"Absolute path in foreground, or @model/name.rbxmx / @upload/<upload_id> in approved Android background"},"parent":{"type":"string"},"dry_run":{"type":"boolean","default":false},"allow_scripts":{"type":"boolean","default":false}}"#, ["file"]),
    tool!("apply_project", Edit, true, true,
        "Pushes a Rojo / Argon project into the open place: reads the project file (or the folder's default.project.json), compares every instance it maps with the place, and creates what's missing, sets what differs (script Source included) and, with delete_extra, deletes what the project's folders no longer have. dry_run (the default) only reports the plan. Applied as one undo step; on a live Team Create place script changes sync automatically in Live Scripting mode or become drafts to commit when Collaborative Editing is enabled.",
        r#"{"project": {"type": "string", "description": "A *.project.json or a folder with one"}, "dry_run": {"type": "boolean", "description": "Default true"}, "delete_extra": {"type": "boolean", "description": "Delete place instances under mapped folders that the project doesn't have (default false)"}}"#, ["project"]),
    tool!("file_sync_attach", Edit, true, true,
        "Attaches a Rojo / Argon project to the open place (any place: a file, a Roblox place, a live Team Create session) as the File Sync button does: files saved on disk from then on reach the place (and the Team Create server). on_attach: \"preview\" (default: the differences wait, see file_sync_status; file_sync_apply makes the files win), \"files\" (applied at once, still waiting over the threshold / in live places), \"place\" (the place is kept; only later file changes sync). remember (default true) attaches it again when this place opens.",
        r#"{"project": {"type": "string", "description": "A *.project.json or a folder with one (absolute)"}, "on_attach": {"enum": ["preview", "files", "place"]}, "remember": {"type": "boolean"}}"#, ["project"]),
    tool!("file_sync_apply", Edit, true, true,
        "Applies the File Sync changes waiting for an OK (planned again against the files and the place as they are now), or with all=true makes the whole place match every file now; skip=true drops the waiting changes instead. Returns the log of what changed. In a live place, script sources are committed and followed (file_sync_status).",
        r#"{"all": {"type": "boolean"}, "skip": {"type": "boolean"}}"#, []),
    tool!("file_sync_detach", Edit, true, false,
        "Detaches the File Sync project (files stop syncing). forget=true also stops it attaching again when this place opens.",
        r#"{"forget": {"type": "boolean"}}"#, []),
    tool!("undo", Edit, true, true, "Undoes the last change (as Ctrl+Z).", "{}", []),
    tool!("redo", Edit, true, true, "Redoes the last undone change (as Ctrl+Y).", "{}", []),
    tool!("load_plugin", Edit, true, false,
        "Loads a Studio plugin file (.rbxm / .rbxmx / .lua / .luau) into the open window, as if it were in the Plugins folder (it runs at once).",
        r#"{"file": {"type": "string", "description": "Absolute path"}}"#, ["file"]),
    tool!("reload_plugin", Edit, true, false,
        "Reads a loaded plugin's file again and restarts it (by id or name from list_plugins).",
        r#"{"plugin": {"type": ["string", "integer"]}}"#, ["plugin"]),
    tool!("unload_plugin", Edit, true, false,
        "Stops and removes a loaded plugin (by id or name).",
        r#"{"plugin": {"type": ["string", "integer"]}}"#, ["plugin"]),
    tool!("ui_action", Edit, true, false,
        "Runs an editor menu / ribbon action by id. Foreground: save, test, stop, group, panel_output, or a plugin action. With explicit Android remote-preview permission, background also supports remote-view and remote-click:FRAME:X:Y for existing Explorer rows in Edit; in authorized background Play remote-view returns a fresh client image and remote-click uses its PNG pixel coordinates with the separate pointer opt-in. Frames expire after 30 seconds.",
        r#"{"action": {"type": "string"}}"#, ["action"]),
    // ---- play
    tool!("play", Play, true, false,
        "Accepts a test session start and returns without waiting for the asynchronous worker to finish. Use play_status until state=running; inspect read_output if startup returns to edit. Start modes: mode \"play\" (Play: server + your client, the default) or \"run\" (server only). Android background start requires the separate Local Playtest start opt-in and an approved local Background Session; it is limited to mode \"play\" with one client. Server-only Run requires the foreground. This permission is separate from input and Luau execution.",
        r#"{"mode": {"enum": ["play", "run"]}}"#, []),
    tool!("stop", Play, true, false, "Cancels pending Play startup, or stops Play / Run and waits until the editor is back in edit mode.", "{}", []),
    tool!("send_input", Play, true, false,
        "Sends bounded input to a local Playtest. Supports movement/jump keys, pixel clicks, normalized world_click [u,v], one-finger tap [u,v], normalized drag [u1,v1,u2,v2], type, wheel and relative mouse-look. Android background movement, GUI interaction and pointer/tap/drag each require their separate local opt-in. Background click coordinates are viewport-local points, not OS coordinates; remote-click uses PNG pixels. Text goes to the focused game TextBox. Bounded to 128 foreground / 16 background steps, 30-second action window and 10-second key holds.",
        r#"{"steps": {"type": "array", "items": {"type": "object"}}}"#, ["steps"]),
    tool!("play_gui_click", Play, true, false,
        "Fires a bounded mouse click (left/right) or one-finger touch tap on one GuiButton in the running Play client, by its DataModel path (for example Players.PlayerName.PlayerGui.ScreenGui.StartButton). Mouse dispatches InputBegan/Ended and MouseButton signals; touch dispatches InputBegan/Ended, TouchTap and Activated. Android background requires the separate Local Playtest GUI/tool/chat opt-in.",
        r#"{"path": {"type": "string", "description": "GuiButton path in the Play Client DataModel"}, "input": {"enum": ["mouse", "touch"], "default": "mouse"}, "button": {"enum": ["left", "right"], "default": "left"}}"#, ["path"]),
    tool!("play_select", Play, true, false,
        "Selects one or more instances in the currently shown Play DataModel and synchronizes the selection to Explorer. Supports replace, add and toggle for multi-selection; it does not edit instance properties or persist changes. Android background requires the separate Local Playtest editor-selection opt-in.",
        r#"{"paths":{"type":"array","minItems":1,"maxItems":32,"items":{"type":"string","description":"Instance path or get_tree id"}},"mode":{"enum":["replace","add","toggle"],"default":"replace"}}"#, ["paths"]),
    tool!("play_move_tool", Play, true, false,
        "Activates the Move tool in the current Play view (idempotent). This only changes the active editor tool; any drag is separately bounded through send_input and affects only the temporary Play DataModel. Android background requires the separate Local Playtest editor-selection opt-in.",
        "{}", []),
    tool!("play_gui_text", Play, true, false,
        "Writes up to 512 bytes into one TextBox in the running Play client, updating Text, CursorPosition and SelectionStart through the engine TextBox event path. Optional focus (default true) and submit (default false) dispatch Focused/FocusLost. Android background requires the separate Local Playtest GUI/tool/chat opt-in.",
        r#"{"path": {"type": "string", "description": "TextBox path in the Play Client DataModel"}, "text": {"type": "string", "maxLength": 512}, "focus": {"type": "boolean", "default": true}, "submit": {"type": "boolean", "default": false}}"#, ["path", "text"]),
    tool!("play_chat", Play, true, false,
        "Queues a 1–512 byte chat message through the Play client's normal TextChatService / Player.Chatted pipeline, preserving game channel and server command handling. Android background requires the separate Local Playtest GUI/tool/chat opt-in.",
        r#"{"message": {"type": "string", "minLength": 1, "maxLength": 512}}"#, ["message"]),
    tool!("frame_shot", Play, true, false,
        "Frames an instance (or a point and radius) and returns a screenshot of it: tries camera positions round it (elevation and bearing), keeps the first from which parts and terrain don't hide it, and moves the editor camera there. For checking one spot in a big place without placing the camera by hand. Returns the PNG; with `path` it is also saved there.",
        r#"{"target": {"type": "string", "description": "Instance path (GetFullName) or id; its parts' bounds are framed"}, "point": {"type": "array", "items": {"type": "number"}, "description": "[x, y, z] to frame instead of a target"}, "radius": {"type": "number", "description": "Studs round `point` to keep in view (default 8)"}, "bearing": {"type": "number", "description": "Preferred compass bearing in degrees to look from (default: the current camera's)"}, "path": {"type": "string", "description": "Also save the PNG here (absolute path)"}}"#, []),
    tool!("shot_path", Play, true, false,
        "Renders one frame per camera pose into a folder (0000.png, 0001.png, ...): a flight, a ride line or a turntable for review or a video. Each pose is {\"position\": [x, y, z], \"look_at\": [x, y, z]}; each frame is drawn after its pose is set. At most 3000 poses. Refuses to overwrite existing target PNGs unless `overwrite` is true.",
        r#"{"poses": {"type": "array", "items": {"type": "object"}}, "dir": {"type": "string", "description": "Folder for the PNGs (absolute path; made if missing)"}, "overwrite": {"type": "boolean", "description": "Allow overwriting existing 0000.png.. files in dir (default false)"}}"#, ["poses", "dir"]),
    tool!("set_camera", Play, true, false,
        "Moves the editor camera (edit mode or the server view): position [x, y, z], yaw and pitch in degrees, optional vertical fov.",
        r#"{"position": {"type": "array", "items": {"type": "number"}}, "yaw": {"type": "number"}, "pitch": {"type": "number"}, "fov": {"type": "number"}}"#, ["position"]),
    // ---- places
    tool!("checkpoint_create", Places, true, false,
        "Creates an immutable named checkpoint of the open local place. In Android background, create/list require the separate private-checkpoint permission; restore requires the foreground. Checkpoints stay in app-private MCP-Checkpoints storage and are SHA-256 verified before restore. No cloud or project-linked places. Up to 20 checkpoints of 64 MiB each.",
        r#"{"id":{"type":"string","minLength":1,"maxLength":48,"pattern":"^[A-Za-z0-9_-]+$"}}"#, ["id"]),
    tool!("checkpoint_list", Places, false, false,
        "Lists local checkpoint names, sizes and SHA-256 integrity status. In Android background, requires the separate private-checkpoint permission.", "{}", []),
    tool!("checkpoint_restore", Places, true, false,
        "Foreground only: restores a named checkpoint as an unsaved copy. Refuses to discard current unsaved changes.",
        r#"{"id":{"type":"string","minLength":1,"maxLength":48,"pattern":"^[A-Za-z0-9_-]+$"}}"#, ["id"]),
    tool!("open_place", Places, true, false,
        "Opens a place or model file or project. Android background: only approved private MCP-Tests .rbxl/.rbxlx, using @test/name.rbxl or its exact path. Optional upload_id copies a verified completed place transfer into a NEW test file. Save changes before replacing; background refuses discard_changes.",
        r#"{"file": {"type": "string"}, "upload_id": {"type": "string"}, "discard_changes": {"type": "boolean"}}"#, ["file"]),
    tool!("close_place", Places, true, false,
        "Closes a saved local place and returns to Start. Never discards unsaved changes, never closes a live or Play session. Background requires private MCP-Tests approval; reopen with open_place.", "{}", []),
    tool!("open_roblox_place", Places, true, false,
        "Opens a place from Roblox (as File > Open from Roblox), optionally a version or as a local copy, and waits until it has loaded.",
        r#"{"place_id": {"type": "integer"}, "version": {"type": "integer"}, "local_copy": {"type": "boolean"}, "discard_changes": {"type": "boolean"}}"#, ["place_id"]),
    tool!("join_team_create", Places, true, false,
        "Joins a Team Create session (universe and place ids) and waits until its DataModel is in (up to 3 minutes). Pass read_only: true to join in Read-Only safe mode (no outgoing edits, script commits, comments, or cloud saves).",
        r#"{"universe_id": {"type": "integer"}, "place_id": {"type": "integer"}, "read_only": {"type": "boolean"}, "discard_changes": {"type": "boolean"}}"#, ["universe_id", "place_id"]),
    tool!("save_place", Places, true, false,
        "Writes the open place to a file. By default a copy; copy=false makes it the active file. Android background requires private MCP-Tests approval, only @test/name.rbxl or .rbxlx (or exact private path), no live place. Use copy=false before close_place.",
        r#"{"file": {"type": "string", "description": "Absolute path"}, "copy": {"type": "boolean", "description": "Default true"}}"#, ["file"]),
    tool!("upload_asset", Places, true, false,
        "Uploads a local asset file to Roblox using the signed-in account (or a group) and returns its asset_id, content_id (rbxassetid://<id>), optional revision_id, and for Decal/Image uploads the resolved image_asset_id / image_content_id usable directly in ImageLabel.Image / Decal.Texture / SurfaceAppearance. Pass `asset_id` to push a new version of an existing asset (PATCH). Uses chunked multipart upload automatically above 7 MiB and retries HTTP 429/5xx automatically. Supported formats: images (.png, .jpg, .jpeg, .bmp, .tga -> Decal), audio (.mp3, .ogg, .wav, .flac -> Audio), models/animations/meshes (.rbxm, .rbxmx, .fbx, .obj, .gltf, .glb -> Model or Animation).",
        r#"{"file": {"type": "string", "description": "Absolute path to the local asset file"},
            "display_name": {"type": "string", "description": "Asset name on Roblox (defaults to the file stem)"},
            "description": {"type": "string", "description": "Asset description (default empty)"},
            "asset_type": {"enum": ["Decal", "Image", "Audio", "Model", "Animation"], "description": "Optional Roblox asset type override (inferred from file extension by default; Image maps to Decal)"},
            "group_id": {"type": "integer", "minimum": 1, "description": "Optional Roblox group ID to upload under when creating a new asset (omit for your personal account)"},
            "asset_id": {"type": "integer", "minimum": 1, "description": "Optional existing asset ID to update via PATCH instead of creating a new asset"},
            "expected_price": {"type": "integer", "minimum": 0, "description": "Optional expected Robux price (creationContext.expectedPrice)"},
            "resolve_image_id": {"type": "boolean", "description": "For Decal/Image uploads, also resolve the underlying Image asset ID (default true)"}}"#, ["file"]),
    tool!("upload_assets", Places, true, false,
        "Batch-uploads a folder (`dir`) and/or a list of local asset files (`files`) to Roblox in parallel using a bounded worker pool with shared CSRF and automatic HTTP 429/5xx retry. Returns a manifest mapping every file to its asset_id, content_id, optional revision_id, and resolved image_asset_id / image_content_id (for Decals), plus any per-file errors. Pass `manifest_path` to also write the JSON manifest to disk.",
        r#"{"dir": {"type": "string", "description": "Optional absolute path to a folder of asset files to upload (unsupported files in the folder are skipped and reported)"},
            "recursive": {"type": "boolean", "description": "When `dir` is set, also scan subdirectories (default false)"},
            "files": {"type": "array", "description": "Optional list of absolute file paths or objects {file, display_name?, description?, asset_type?, asset_id?}", "items": {"oneOf": [{"type": "string"}, {"type": "object", "properties": {"file": {"type": "string"}, "display_name": {"type": "string"}, "description": {"type": "string"}, "asset_type": {"enum": ["Decal", "Image", "Audio", "Model", "Animation"]}, "asset_id": {"type": "integer", "minimum": 1}}, "required": ["file"]}]}},
            "group_id": {"type": "integer", "minimum": 1, "description": "Optional Roblox group ID to upload new assets under (omit for your personal account)"},
            "expected_price": {"type": "integer", "minimum": 0, "description": "Optional expected Robux price (creationContext.expectedPrice)"},
            "resolve_image_id": {"type": "boolean", "description": "For Decal/Image uploads, also resolve the underlying Image asset ID (default true)"},
            "concurrency": {"type": "integer", "minimum": 1, "maximum": 32, "description": "Parallel upload workers (Android default 2, capped at 4 to limit RAM; other platforms default 12, capped at 32)"},
            "manifest_path": {"type": "string", "description": "Optional absolute path to also save the resulting JSON manifest"}}"#, []),
    tool!("create_badge", Places, true, false,
        "Creates a new Roblox badge under an experience (`universe_id`, defaulting to the open Roblox place's universe). Pass `icon_file` (absolute path to .png/.jpg/.jpeg/.bmp/.tga) or omit it to use Roblox's default badge icon. `expected_cost` defaults to 0 so it uses the daily free quota and will not spend Robux unless you explicitly pass the expected Robux cost (check `get_badge_metadata` first).",
        r#"{"universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"},
            "name": {"type": "string", "description": "Badge name (up to 50 characters)"},
            "description": {"type": "string", "description": "Badge description (default empty)"},
            "icon_file": {"type": "string", "description": "Optional absolute path to a local icon image (.png, .jpg, .jpeg, .bmp, .tga); omit for Roblox's default badge icon"},
            "payment_source": {"enum": ["User", "Group"], "description": "Funds source if creation costs Robux (default \"User\")"},
            "expected_cost": {"type": "integer", "minimum": 0, "description": "Expected Robux cost (default 0; protects against unintended charges when daily free quota is 0)"},
            "is_active": {"type": "boolean", "description": "Whether the badge is enabled on creation (default true)"},
            "idempotency_key": {"type": "string", "description": "Optional UUID idempotency key to prevent duplicate charges on retries"}}"#, ["name"]),
    tool!("update_badge", Places, true, false,
        "Updates an existing Roblox badge's configuration (`name`, `description`, `enabled`) and/or overwrites its icon (`icon_file`). Omitted metadata fields are preserved automatically by reading the current badge first.",
        r#"{"badge_id": {"type": "integer", "minimum": 1, "description": "Roblox badge ID to update"},
            "name": {"type": "string", "description": "New badge name"},
            "description": {"type": "string", "description": "New badge description"},
            "enabled": {"type": "boolean", "description": "Enable or disable the badge"},
            "icon_file": {"type": "string", "description": "Optional absolute path to a local image (.png, .jpg, .jpeg, .bmp, .tga) to overwrite the badge icon"}}"#, ["badge_id"]),
    tool!("reorder_badges", Places, true, false,
        "Reorders badges for a Roblox experience (`universe_id`, defaulting to the open Roblox place's universe). Pass either a flat `badge_ids` list (with optional `upper_bound` / `lower_bound` neighbor badge IDs) or raw `ordering_bins` ({ids, upper_bound?, lower_bound?}).",
        r#"{"universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"},
            "badge_ids": {"type": "array", "items": {"type": "integer", "minimum": 1}, "description": "Ordered list of badge IDs to move into one ordering bin"},
            "upper_bound": {"type": "integer", "minimum": 1, "description": "Optional badge ID immediately above `badge_ids`"},
            "lower_bound": {"type": "integer", "minimum": 1, "description": "Optional badge ID immediately below `badge_ids`"},
            "ordering_bins": {"type": "array", "items": {"type": "object", "required": ["ids"], "properties": {"ids": {"type": "array", "items": {"type": "integer", "minimum": 1}}, "upper_bound": {"type": "integer", "minimum": 1}, "lower_bound": {"type": "integer", "minimum": 1}}}, "description": "Explicit multi-bin ordering payload for PATCH /v1/universes/{universeId}/badges"}}"#, []),
    tool!("manage_badge_localization", Places, true, false,
        "Sets or deletes localized name, description, and/or icon for a Roblox badge in a given `language_code` (e.g. \"es\", \"fr\", \"ja\", \"pt-br\").",
        r#"{"badge_id": {"type": "integer", "minimum": 1, "description": "Roblox badge ID"},
            "language_code": {"type": "string", "description": "Target locale code (e.g. \"es\", \"fr\", \"de\", \"ja\", \"pt-br\")"},
            "action": {"enum": ["set", "delete"], "description": "Whether to set or delete the localization (default \"set\")"},
            "name": {"type": "string", "description": "Localized badge name (for action \"set\")"},
            "description": {"type": "string", "description": "Localized badge description (for action \"set\")"},
            "icon_file": {"type": "string", "description": "Absolute path to a localized badge icon image (.png/.jpg/.jpeg/.bmp/.tga, for action \"set\")"},
            "target": {"enum": ["text", "icon", "all"], "description": "What to delete when action is \"delete\" (default \"all\")"}}"#, ["badge_id", "language_code"]),
    tool!("remove_user_badge", Places, true, false,
        "Removes a badge (`badge_id`) from the signed-in Roblox user's own inventory (`DELETE /v1/user/badges/{badgeId}`).",
        r#"{"badge_id": {"type": "integer", "minimum": 1, "description": "Roblox badge ID to remove from the signed-in user"}}"#, ["badge_id"]),
    tool!("create_game_pass", Places, true, false,
        "Creates a new Game Pass under a Roblox experience (`universe_id`, defaulting to the open Roblox place's universe). `is_for_sale` defaults to true when `price_in_robux` is provided and false otherwise; when `is_for_sale` is true, `price_in_robux` must be at least 1 Robux.",
        r#"{"name": {"type": "string", "description": "Game Pass name (non-empty)"},
            "description": {"type": "string", "description": "Game Pass description (default empty)"},
            "price_in_robux": {"type": "integer", "minimum": 0, "description": "Price in Robux (must be >= 1 when is_for_sale is true)"},
            "is_for_sale": {"type": "boolean", "description": "Whether the Game Pass is for sale (default true if price_in_robux is given, else false)"},
            "is_regional_pricing_enabled": {"type": "boolean", "description": "Enable Roblox regional pricing (default false)"},
            "icon_path": {"type": "string", "description": "Optional absolute path to a local icon image (.png, .jpg, .jpeg, .bmp, .tga)"},
            "universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"}}"#, ["name"]),
    tool!("update_game_pass", Places, true, false,
        "Updates an existing Roblox Game Pass (`game_pass_id`). Provide at least one field to update (`name`, `description`, `price_in_robux`, `is_for_sale`, `is_regional_pricing_enabled`, or `icon_path`).",
        r#"{"game_pass_id": {"type": "integer", "minimum": 1, "description": "Roblox Game Pass ID to update"},
            "universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"},
            "name": {"type": "string", "description": "New Game Pass name"},
            "description": {"type": "string", "description": "New Game Pass description"},
            "price_in_robux": {"type": "integer", "minimum": 1, "description": "New price in Robux (>= 1)"},
            "is_for_sale": {"type": "boolean", "description": "Enable or disable Game Pass sales"},
            "is_regional_pricing_enabled": {"type": "boolean", "description": "Enable or disable Roblox regional pricing"},
            "icon_path": {"type": "string", "description": "Optional absolute path to a local icon image (.png, .jpg, .jpeg, .bmp, .tga)"}}"#, ["game_pass_id"]),
    tool!("create_developer_product", Places, true, false,
        "Creates a new Developer Product under a Roblox experience (`universe_id`, defaulting to the open Roblox place's universe). `price_in_robux` must be at least 1 Robux when `is_for_sale` is true (default true).",
        r#"{"name": {"type": "string", "description": "Developer Product name (non-empty)"},
            "price_in_robux": {"type": "integer", "minimum": 0, "description": "Price in Robux (must be >= 1 when is_for_sale is true)"},
            "description": {"type": "string", "description": "Developer Product description (default empty)"},
            "is_for_sale": {"type": "boolean", "description": "Whether the Developer Product is for sale (default true)"},
            "is_regional_pricing_enabled": {"type": "boolean", "description": "Enable Roblox regional pricing (default false)"},
            "store_page_enabled": {"type": "boolean", "description": "Show Developer Product on the experience store page (default false)"},
            "icon_path": {"type": "string", "description": "Optional absolute path to a local icon image (.png, .jpg, .jpeg, .bmp, .tga)"},
            "universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"}}"#, ["name", "price_in_robux"]),
    tool!("update_developer_product", Places, true, false,
        "Updates an existing Roblox Developer Product (`product_id`). Provide at least one field to update (`name`, `price_in_robux`, `description`, `is_for_sale`, `is_regional_pricing_enabled`, `store_page_enabled`, or `icon_path`).",
        r#"{"product_id": {"type": "integer", "minimum": 1, "description": "Roblox Developer Product ID to update"},
            "universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"},
            "name": {"type": "string", "description": "New Developer Product name"},
            "price_in_robux": {"type": "integer", "minimum": 0, "description": "New price in Robux (>= 1 when for sale)"},
            "description": {"type": "string", "description": "New Developer Product description"},
            "is_for_sale": {"type": "boolean", "description": "Enable or disable Developer Product sales"},
            "is_regional_pricing_enabled": {"type": "boolean", "description": "Enable or disable Roblox regional pricing"},
            "store_page_enabled": {"type": "boolean", "description": "Show or hide on the experience store page"},
            "icon_path": {"type": "string", "description": "Optional absolute path to a local icon image (.png, .jpg, .jpeg, .bmp, .tga)"}}"#, ["product_id"]),
    tool!("update_monetization_settings", Places, true, false,
        "Updates an experience's monetization settings via `PATCH develop/v2/universes/{universeId}/configuration`: Paid Access (`is_for_sale`, `price` 25..=1000 Robux), Private/VIP Servers (`allow_private_servers`, `private_server_price` 0 for free or >= 10 Robux), `allow_third_party_sales`, and `allow_rewarded_ads`. Returns structured `vip_price_cooldown` info if Roblox rejects a VIP server price change during cooldown.",
        r#"{"universe_id": {"type": "integer", "minimum": 1, "description": "Experience universe ID (defaults to the open Roblox place's universe)"},
            "is_for_sale": {"type": "boolean", "description": "Enable or disable Paid Access"},
            "price": {"type": "integer", "minimum": 25, "maximum": 1000, "description": "Paid Access price in Robux (25..=1000)"},
            "allow_private_servers": {"type": "boolean", "description": "Enable or disable Private/VIP Servers"},
            "private_server_price": {"type": "integer", "minimum": 0, "description": "Private server monthly price in Robux (0 for free, or >= 10)"},
            "allow_third_party_sales": {"type": "boolean", "description": "Allow third-party in-experience sales"},
            "allow_rewarded_ads": {"type": "boolean", "description": "Allow rewarded on-demand video ads"}}"#, []),
    // ---- live
    tool!("team_create_commit_drafts", Live, true, false,
        "Commits live script drafts to the Team Create server (all of them, or the given scripts), as the script tab's Commit button. Only needed when Collaborative Editing (Drafts) is enabled; in Live Scripting mode script edits sync automatically. Android background requires the separate Team Create opt-in and Live tool group; discard remains foreground-only. Reports what was sent; the server confirms commits asynchronously (see team_create_status).",
        r#"{"paths": {"type": "array", "items": PATH}}"#, []),
    tool!("team_create_discard_drafts", Live, true, false,
        "Throws away live script drafts (all, or the given scripts) and puts the server's Source back (only applies when Collaborative Editing / Drafts mode is enabled).",
        r#"{"paths": {"type": "array", "items": PATH}}"#, []),
    tool!("team_create_wait", Live, false, false,
        "Waits until the live session has had no edit sent for `quiet` seconds (default 3) and no pending script commits, or `timeout` (default 30). Reports whether the connection is still up, edits that failed or were not sent since `since` (a seq from team_create_status), and the drafts left. Use after a batch of writes before verifying.",
        r#"{"quiet": {"type": "number", "minimum": 0, "maximum": 60}, "timeout": {"type": "number", "minimum": 1, "maximum": 600}}"#, []),
];

/// Tools that require native disk/plugin access are hidden on `wasm32`.
pub fn available_on_target(name: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        !matches!(
            name,
            "file_sync_status"
                | "file_sync_diff"
                | "file_sync_attach"
                | "file_sync_apply"
                | "file_sync_detach"
                | "insert_model"
                | "apply_project"
                | "load_plugin"
                | "reload_plugin"
                | "unload_plugin"
                | "list_plugins"
                | "profile_diff"
                | "send_input"
                | "shot_path"
                | "open_place"
                | "close_place"
                | "save_place"
                | "upload_asset"
                | "upload_assets"
                | "get_badge"
                | "list_badges"
                | "get_badge_metadata"
                | "get_user_badges"
                | "get_badge_icons"
                | "get_badge_localizations"
                | "create_badge"
                | "update_badge"
                | "reorder_badges"
                | "manage_badge_localization"
                | "remove_user_badge"
                | "list_game_passes"
                | "get_game_pass"
                | "create_game_pass"
                | "update_game_pass"
                | "list_developer_products"
                | "get_developer_product"
                | "create_developer_product"
                | "update_developer_product"
                | "list_subscriptions"
                | "get_subscription"
                | "get_monetization_settings"
                | "update_monetization_settings"
        )
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = name;
        true
    }
}

pub fn find(name: &str) -> Option<&'static ToolDef> {
    TOOLS
        .iter()
        .find(|t| t.name == name && available_on_target(t.name))
}

/// The `tools/list` entries.
pub fn list() -> Vec<J> {
    TOOLS
        .iter()
        .filter(|t| available_on_target(t.name))
        .map(|t| {
            let props: J = serde_json::from_str(&t.props.replace("PATH", PATH).replace(
                "VEC3",
                r#"{"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3}"#,
            ))
            .expect("tool schema JSON");
            let mut schema = json!({ "type": "object", "properties": props });
            if !t.required.is_empty() {
                schema["required"] = json!(t.required);
            }
            let group_label = if t.name == "run_luau" {
                "edit/play"
            } else {
                t.group.key()
            };
            json!({
                "name": t.name,
                "description": format!("[{}] {}", group_label, t.description),
                "inputSchema": schema,
                "annotations": {
                    "readOnlyHint": !t.write,
                    "destructiveHint": t.write,
                    "openWorldHint": matches!(t.group, Group::Live | Group::Places),
                },
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_schema_parses_and_names_are_unique() {
        let list = list();
        assert_eq!(list.len(), TOOLS.len());
        let mut names: Vec<&str> = TOOLS.iter().map(|t| t.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), TOOLS.len());
        for t in &list {
            let props = t["inputSchema"]["properties"].as_object().unwrap();
            for r in t["inputSchema"]["required"]
                .as_array()
                .into_iter()
                .flatten()
            {
                assert!(
                    props.contains_key(r.as_str().unwrap()),
                    "{}: required {r} isn't a property",
                    t["name"]
                );
            }
        }
        // Read tools never write; live tools are the live group's.
        assert!(TOOLS
            .iter()
            .filter(|t| t.group == Group::Read)
            .all(|t| !t.write && !t.doc_write));
        assert!(find("team_create_commit_drafts").is_some_and(|t| t.group == Group::Live));
        for name in [
            "play_gui_click",
            "play_gui_text",
            "play_chat",
            "play_select",
            "play_move_tool",
        ] {
            assert!(
                find(name).is_some_and(|t| t.group == Group::Play && t.write && !t.doc_write),
                "{name} must be a Play-only mutation"
            );
        }
        assert!(find("play_test_report").is_some_and(|t| t.group == Group::Read && !t.write));
        let gui_click = find("play_gui_click").unwrap();
        let click_props: J = serde_json::from_str(gui_click.props).unwrap();
        assert_eq!(click_props["input"]["enum"], json!(["mouse", "touch"]));
        let select = find("play_select").unwrap();
        let select_props: J = serde_json::from_str(select.props).unwrap();
        assert_eq!(
            select_props["mode"]["enum"],
            json!(["replace", "add", "toggle"])
        );
        assert_eq!(select_props["paths"]["maxItems"], 32);
    }
}
