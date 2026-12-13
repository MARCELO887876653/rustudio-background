"""Fast integration-source guards; not a physical latency benchmark."""
from pathlib import Path
e=Path("src/mcp/exec.rs").read_text()
a=Path("src/app.rs").read_text()
play=e.split("fn mcp_play(&mut self",1)[1].split("fn mcp_stop",1)[0]
stop=e.split("fn mcp_stop",1)[1].split("fn mcp_play_state",1)[0]
hidden=a.split("fn hidden_interval",1)[1].split("fn edit_plugins_paused_for_play",1)[0]
checks={
 "start acknowledges without pending operation": 'Ok(Step::Done(ToolResult::json(&st)))' in play and 'Step::Wait' not in play,
 "start validates before dispatch": play.index("may_start(")<play.index("self.start_run(t)"),
 "no false acceptance after failed startup": 'if phase == "edit"' in play,
 "pending startup can be stopped": "cancel_play_start()" in stop,
 "hidden startup scheduled": "ed.game.play.is_some() || ed.game.is_play_starting()" in hidden,
 "hidden startup actually polled": "ed.poll_play_start();" in hidden,
 "status exposes phase": '"state": super::play_lifecycle::phase' in e and '"play_starting": self.game.is_play_starting()' in e,
}
for name, passed in checks.items():
 print(("PASS" if passed else "FAIL"),name)
assert all(checks.values())
