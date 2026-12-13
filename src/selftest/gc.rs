//! Self-test step `gc`: instances a game makes and lets go of are freed, as
//! Roblox's garbage collector frees them. A script makes thousands of parts,
//! each with two Attachments, a Beam, a ParticleEmitter, a Sound and a
//! Touched connection (the power-up weapon's tracers, impacts and shot sounds
//! on a live place grew RSS past 24 GB), and gets rid of them three ways:
//! Destroy, Debris:AddItem and Parent = nil. Once they're gone the DataModel,
//! the collector's unparented set and the Lua value cache must be back at
//! their baseline, and every one of them freed. A part kept in a script
//! variable while unparented must survive (Roblox keeps it, and it can come
//! back).

use rbx_dom_weak::InstanceBuilder;

use super::{SelfTest, Step};
use crate::app::Editor;
use rustudio_core::doc::Document;

/// Parts per wave, waves.
const PER_WAVE: usize = 60;
const WAVES: usize = 3;
/// Instances made per part (Part, 2 Attachments, Beam, ParticleEmitter, Sound).
const PER_PART: usize = 6;

const SRC: &str = r#"local N, WAVES = ...
local Debris = game:GetService("Debris")
print(string.format("GCTEST base kb=%.0f", gcinfo()))
-- Yield so the editor can sample the live Play baseline after runtime startup
-- but before this script creates the 1,080 temporary instances.
task.wait(0.1)
local kept = Instance.new("Part")
kept.Name = "KeptOut"
kept.Parent = workspace
kept.Parent = nil
-- Keep a strong Lua reference while cleanup is performed synchronously.
_G.__gc_kept = kept
for w = 1, WAVES do
	print(string.format("GCTEST wave=%d start", w))
	for i = 1, N do
		local p = Instance.new("Part")
		p.Anchored = true
		p.Size = Vector3.new(1, 1, 1)
		p.Position = Vector3.new(i % 40, 30 + w, i // 40)
		local a0 = Instance.new("Attachment", p)
		local a1 = Instance.new("Attachment", p)
		a1.Position = Vector3.new(0, 3, 0)
		local b = Instance.new("Beam")
		b.Attachment0, b.Attachment1 = a0, a1
		b.Parent = p
		local e = Instance.new("ParticleEmitter")
		e.Rate = 0
		e.Parent = p
		local s = Instance.new("Sound")
		s.Parent = p
		p.Touched:Connect(function() end)
		p.Parent = workspace
		local k = i % 3
		if k == 0 then
			p:Destroy()
		elseif k == 1 then
			Debris:AddItem(p, 0)
		else
			p.Parent = nil
		end
		-- Do not let the script's loop locals masquerade as live game owners.
		p, a0, a1, b, e, s = nil, nil, nil, nil, nil, nil
	end
	print(string.format("GCTEST wave=%d done", w))
	-- Debris uses legacy delay(); give its zero-lifetime callbacks a scheduler turn.
	task.wait(0.1)
end
print(string.format("GCTEST done kb=%.0f kept=%s", gcinfo(), tostring(kept.Name)))
local alive, name = pcall(function() return kept.Name end)
local parented, err = pcall(function() kept.Parent = workspace end)
local back = parented and workspace:FindFirstChild("KeptOut") ~= nil
print("GCTEST back=" .. tostring(back) .. " alive=" .. tostring(alive) .. " name=" .. tostring(name) .. " err=" .. tostring(err))
"#;

#[derive(Default)]
pub(super) struct GcTest {
    t0: Option<std::time::Instant>,
    settled_at: Option<std::time::Instant>,
    mark: usize,
    /// DataModel instances, slots, watched roots, total frees and Lua KB.
    base: Option<(usize, usize, usize, u64, f64)>,
    done: Option<(usize, usize, usize, u64, f64)>,
}

fn kb(line: &str) -> f64 {
    line.split("kb=")
        .nth(1)
        .and_then(|r| r.split_whitespace().next())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0)
}

impl SelfTest {
    /// Phases 240..=241.
    pub(super) fn tick_gc(&mut self, _f: u64, ed: &mut Editor) -> bool {
        if self.r4.phase == 240 {
            let mut doc = Document::new_place();
            let root = doc.dom.root_ref();
            let sss = doc
                .find_child(root, "ServerScriptService")
                .expect("ServerScriptService");
            let src = format!(
                "return (function(...)\n{SRC}\nend)({PER_WAVE}, {WAVES})"
            );
            doc.insert(
                sss,
                InstanceBuilder::new("Script")
                    .with_name("GcTest")
                    .with_property("Source", src),
            );
            ed.set_document(doc);
            self.gc = GcTest {
                t0: Some(std::time::Instant::now()),
                mark: ed.game.log.len(),
                ..Default::default()
            };
            ed.start_play(rustudio_engine::runtime::RunMode::Run);
            self.r4.phase = 241;
            return false;
        }
        let lines: Vec<String> = ed.game.log[self.gc.mark.min(ed.game.log.len())..]
            .iter()
            .filter(|l| l.text.contains("GCTEST"))
            .map(|l| l.text.clone())
            .collect();
        let tree = ed.game.doc.dom.descendants().count();
        let counts = ed.game.play.as_ref().map(|s| s.gc_counts());
        if self.gc.base.is_none() {
            if let (Some(l), Some((orphans, freed, slots))) = (lines.iter().find(|l| l.contains("base")), counts) {
                self.gc.base = Some((tree, slots, orphans, freed, kb(l)));
            }
        }
        let back = lines.iter().find(|l| l.contains("back=")).cloned();
        let waited = self.gc.t0.map(|t| t.elapsed().as_secs_f32()).unwrap_or(0.0);
        let Some(back_line) = back.as_deref() else {
            if waited < 60.0 {
                return false;
            }
            ed.stop_play();
            self.steps.push(Step {
                step: "gc",
                passed: false,
                detail: format!("GC script did not finish within 60 s: {lines:?}"),
            });
            self.r4.phase = 97;
            return false;
        };

        // The script runs synchronously, so wall time spent creating instances
        // does not advance the simulation clock used by the periodic orphan
        // collector. Start the settling window only after the script has ended.
        let settled_at = *self.gc.settled_at.get_or_insert_with(std::time::Instant::now);
        let settled_secs = settled_at.elapsed().as_secs_f32();
        if settled_secs < 1.5 {
            return false;
        }

        // Refresh the collector counters while Play continues. The old test
        // froze these at the first "done" log, before a GC sweep could run.
        let done_kb = lines.iter().find(|l| l.contains("done")).map(|l| kb(l)).unwrap_or(0.0);
        if let Some((orphans, freed, slots)) = ed.game.play.as_ref().map(|s| s.gc_counts()) {
            self.gc.done = Some((tree, slots, orphans, freed, done_kb));
        }

        let made = PER_WAVE * WAVES * PER_PART;
        let collected = match (self.gc.base, self.gc.done) {
            (Some((t0, s0, o0, f0, _)), Some((t1, s1, orphans, freed, _))) => {
                let freed = freed.saturating_sub(f0);
                t1 == t0 + 1
                    && s1 <= s0 + 16
                    && orphans <= o0 + 2
                    && freed as usize >= made
                    && back_line.contains("back=true")
            }
            _ => false,
        };
        // Allow incremental sweeps to finish, but keep the regression bounded.
        // A busy sweep can finish first, then Luau switches to its 8s idle
        // cycle to clear the remaining weak-cache slots. Include that cycle
        // plus the final orphan pass, while keeping the test bounded.
        if !collected && settled_secs < 20.0 {
            return false;
        }

        ed.stop_play();
        let (ok, detail) = match (self.gc.base, self.gc.done) {
            (Some((t0, s0, o0, f0, k0)), Some((t1, s1, orphans, freed, k1))) => {
                let freed = freed.saturating_sub(f0);
                let ok = t1 == t0 + 1
                    && s1 <= s0 + 16
                    && orphans <= o0 + 2
                    && freed as usize >= made
                    && back_line.contains("back=true");
                (
                    ok,
                    format!(
                        "made {made} instances ({WAVES} waves of {PER_WAVE} parts with 2 Attachments, a Beam, a ParticleEmitter, a Sound, a Touched connection; Destroy / Debris / Parent = nil); DataModel {t0} → {t1} (want +1 intentionally reparented kept part), Lua slots {s0} → {s1} (want ≤ +16), unparented still watched {o0} → {orphans} (want ≤ +2: the kept part), freed {freed} (want ≥ {made}), Lua heap {k0:.0} → {k1:.0} KB; collector sampled {settled_secs:.1}s after script completion; kept unparented part came back: {back_line}",
                    ),
                )
            }
            _ => (false, format!("no GCTEST base/done counters after {settled_secs:.1}s: {lines:?}")),
        };
        self.steps.push(Step { step: "gc", passed: ok, detail });
        self.r4.phase = 97;
        false
    }
}
