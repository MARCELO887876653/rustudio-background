"""Audited V38/0.11.4 conflict resolution. Refuse unfamiliar conflict blocks."""
from pathlib import Path
import re
import subprocess

def run(*args):
    return subprocess.check_output(args, text=True)

def replace_once(text, old, new):
    if text.count(old) != 1:
        raise RuntimeError(f"expected exactly one occurrence: {old[:160]!r}")
    return text.replace(old, new, 1)

def resolve(file, ours, base, theirs):
    if file == "Cargo.lock" and '"base64 0.23.1",' in ours and '"arboard",' in theirs:
        return theirs + ours
    if file.endswith("rustudio-account/src/store.rs") and "fn load(user:" in ours and "fn load_outcome(" in theirs:
        return theirs.replace('any(target_os = "ios", target_os = "android")', 'target_os = "ios"')
    if file.endswith("rustudio-core/src/asset_import.rs") and "node_path:" in ours and "skin: None" in theirs:
        # Our streamed primitive owns a URI, not a second expanded Geometry.
        return ours
    if file.endswith("rustudio-player/src/game_view.rs") and "RUSTUDIO_TEST_QUALITY" in ours and "quality_selection" in theirs:
        return theirs
    if file.endswith("rustudio-player/src/run_harness.rs") and "normalized_world_click" in ours and "HarnessAction" in theirs:
        return ours
    if file == "src/app.rs":
        if "fn start_pending_play" in ours and "fn harness_tick" in theirs:
            return ours
        if "if background_authorized" in ours and "watchdog.with_in_frame_budget" in theirs:
            return ours
    if file == "src/game_settings_ui.rs" and "unsaved_name" in ours and "cloud_base" in theirs:
        return ours.replace("let mut next_draft = CloudDraft::from_snapshot(&snap);", "let mut next_draft = CloudDraft::from_snapshot(&snap);\n                                self.game_settings.cloud_base = Some(next_draft.clone());")
    if file == "src/mcp/exec.rs":
        if "fn mcp_cached_preview_result" in ours and "fn mcp_call" in theirs:
            return ours.replace("fn mcp_call(&mut self, tool:", "fn mcp_call(&mut self, ctx: &egui::Context, tool:")
        if '"recovery_status"' in ours and '"gpu_memory"' in theirs:
            return ours + theirs
        if '"screenshot" =>' in ours and "after: self.game.frame_no" in theirs:
            return ours.replace("asked: Instant::now(),", "asked: Instant::now(), after: self.game.frame_no,")
        if '"ui_action" =>' in ours and "mcp_ui_action(ctx, a)" in theirs:
            return ours.replace("self.mcp_ui_action(a)", "self.mcp_ui_action(ctx, a)")
        if 'unwrap_or("shown")' in ours and "owned_fallback" in theirs:
            return ours[:ours.index("        let Some(Variant::String(src))")] + theirs[theirs.index("        // Borrow"):]
        if "fn mcp_background_play_input" in ours and "fn mcp_mesh_cost" in theirs:
            return ours[:ours.index("    fn mcp_ui_action(")] + theirs
        if "fn mcp_recovered" in ours and "fn mcp_frame_shot" in theirs:
            return ours + theirs
        if "Op::Shot { preview_doc" in ours and "Op::ShotPath" in theirs:
            return ours.replace("settled, asked }", "settled, asked, after }").replace("settled, *asked)\n                }", "settled, *asked, *after)\n                }") + theirs[theirs.index('            #[cfg'):]
        if "mcp_poll_shot_web" in ours and "mcp_poll_shot_web" in theirs:
            return theirs.replace("after, readback }", "after, readback, .. }")
        if "fn mcp_poll_preview" in ours and "fn mcp_poll_shot" in theirs:
            return ours.replace("asked: Instant) -> Option<ToolResult> {\n", "asked: Instant) -> Option<ToolResult> {\n", 1).replace("fn mcp_poll_shot(&mut self, ctx: &egui::Context, save: Option<PathBuf>, requested: &mut bool, settled: &mut bool, asked: Instant)", "fn mcp_poll_shot(&mut self, ctx: &egui::Context, save: Option<PathBuf>, requested: &mut bool, settled: &mut bool, asked: Instant, after: u64)")
        if "draw_cache.capture_pending()" in ours and "has_deferred()" in theirs:
            return ours + "                && !self.game.draw_cache.has_deferred()\n"
    if file == "src/mcp/mod.rs":
        if "mod file_transfer;" in ours and "mod monetization;" in theirs:
            return ours + theirs
        if "PlayRemoteView" in ours and "ShotPath" in theirs:
            return ours + theirs.replace("    Play { want: bool },\n", "")
        if "self.mcp_gate(&job)" in ours and "self.mcp_run(ctx, job, act)" in theirs:
            return ours.replace("self.mcp_run(job, act)", "self.mcp_run(ctx, job, act)")
    if file == "src/mcp/tools.rs" and '"play_gui_click"' in ours and '"frame_shot"' in theirs:
        return ours + theirs
    if file == "src/selftest/light.rs" and "set_calibration_camera(ed)" in ours and "ed.game.cam" in theirs:
        return ours
    raise RuntimeError(f"unreviewed conflict in {file}:\nOURS:\n{ours}\nBASE:\n{base}\nTHEIRS:\n{theirs}")

pattern = re.compile(r"^<<<<<<<[^\n]*\n(.*?)^\|\|\|\|\|\|\|[^\n]*\n(.*?)^=======\n(.*?)^>>>>>>>[^\n]*\n", re.M | re.S)
files=run("git","diff","--name-only","--diff-filter=U").splitlines()
expected={"Cargo.lock","crates/rustudio-account/src/store.rs","crates/rustudio-core/src/asset_import.rs","crates/rustudio-player/src/game_view.rs","crates/rustudio-player/src/run_harness.rs","src/app.rs","src/game_settings_ui.rs","src/mcp/exec.rs","src/mcp/mod.rs","src/mcp/tools.rs","src/selftest/light.rs"}
assert set(files)==expected, files
for file in files:
    p=Path(file)
    txt=p.read_text()
    txt,n=pattern.subn(lambda m: resolve(file,*m.groups()),txt)
    if not n or re.search(r"^(<<<<<<<|=======|>>>>>>>)",txt,re.M):
        raise RuntimeError(f"unresolved markers: {file}")
    p.write_text(txt)
    print(f"Resolved {n} overlap(s): {file}")

# Complete the adjacent API changes after the three-way merge.
def edit(file, fn):
    p=Path(file); s=p.read_text(); p.write_text(fn(s))

def account(s):
    start=s.index('#[cfg(all(not(test), target_os = "android"))]\npub(crate) fn load(')
    end=s.index('#[cfg(all(not(test), target_os = "android"))]\npub(crate) fn save(',start)
    block=s[start:end]
    block=block.replace("fn load(user: &str) -> Result<Option<(Vec<u8>, StorageBackend)>>","fn load_outcome(user: &str) -> Result<LoadOutcome>").replace("return Ok(None)","return Ok(LoadOutcome::NotFound)").replace("Some((v, StorageBackend::Keyring))","LoadOutcome::Found(v, StorageBackend::Keyring)").replace("Ok(Some((bytes, StorageBackend::Keyring)))","Ok(LoadOutcome::Found(bytes, StorageBackend::Keyring))")
    return s[:start]+block+s[end:]
edit("crates/rustudio-account/src/store.rs",account)
edit("crates/rustudio-core/src/asset_import.rs",lambda s: s.replace("let geom = fbx::Geometry { positions, normals, uvs };","let geom = fbx::Geometry { positions, normals, uvs, skin: None };"))
def quality(s):
    s=replace_once(s,"    fn quality_selection(&self) -> rustudio_render::quality::QualitySelection {\n","    fn quality_selection(&self) -> rustudio_render::quality::QualitySelection {\n        if let Some(level) = std::env::var(\"RUSTUDIO_TEST_QUALITY\").ok().and_then(|v| v.parse::<u8>().ok()) {\n            return rustudio_render::quality::QualitySelection { profile: Some(rustudio_render::quality::Profile::at(level.clamp(1, 21))), observe_auto: false, auto_cap: 21 };\n        }\n")
    return s.replace("self.deferred_set.len() + self.waiting.len()","self.deferred_set.len() + self.waiting.len() + usize::from(self.material_deferred)")
edit("crates/rustudio-player/src/game_view.rs",quality)
def app(s):
    s=s.replace("fn harness_tick(&mut self, _ctx: &egui::Context) {}","fn harness_tick(&mut self, _ctx: &egui::Context, _watchdog: &crate::frame_watchdog::Watchdog) {}")
    s=s.replace("fn harness_tick(&mut self, ctx: &egui::Context) {\n        self.start_pending_play(false);","fn harness_tick(&mut self, ctx: &egui::Context, watchdog: &crate::frame_watchdog::Watchdog) {\n        if self.harness.run.start_play {\n            watchdog.with_in_frame_budget(\"Play startup\", \"synchronous account settle and Play initialization\", std::time::Duration::from_secs(25), || self.start_pending_play(false));\n        }")
    return s.replace("ed.harness_tick(&ctx);","ed.harness_tick(&ctx, &self.watchdog);")
edit("src/app.rs",app)
# Gate confirmations again after the foreground/grant state may have changed.
edit("src/mcp/mod.rs", lambda s: s.replace("self.mcp_run(job, act)","self.mcp_run(ctx, job, act)"))
subprocess.run(["git","add","--",*files],check=True)
