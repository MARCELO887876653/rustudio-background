//! File > Save as Project Folder… and File > Project Settings…: the windows
//! for src/project_export.rs and src/project_config.rs.

use std::path::PathBuf;

use egui::{Align, CornerRadius, Layout, Margin, RichText, Sense, Stroke, Vec2};
#[cfg(any(target_os = "ios", target_os = "android"))]
use rustudio_core::ios_dialog as rfd;
use rustudio_engine::{theme, ti};

use crate::app::Editor;
use crate::project::FileKind;
use crate::project_config::{kind_label, LineEndings, LuaExt, ProjectConfig, SyncRule, KINDS};
use crate::project_export::{ExportOptions, CONTAINERS};

/// Save as Project Folder: where, and what goes to files.
pub struct ExportDialog {
    pub opts: ExportOptions,
    /// The folder the project folder is made in.
    pub parent: String,
    pub open_after: bool,
    /// Keep this place open and attach the new folder with File Sync
    /// (Place wins), instead of reopening it as a project.
    pub attach_after: bool,
    pub error: Option<String>,
}

/// Project Settings: an editable copy of the open project's settings.
pub struct SettingsDialog {
    pub cfg: ProjectConfig,
    pub ignore_text: String,
    pub error: Option<String>,
}

fn safe_name(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_alphanumeric() || "-_ ".contains(c) { c } else { '_' }).collect();
    let s = s.trim().replace(' ', "-");
    if s.is_empty() { "game".into() } else { s }
}

impl Editor {
    pub fn open_export_dialog(&mut self) {
        let name = self.game
            .doc
            .cloud
            .as_ref()
            .map(|c| if c.experience.is_empty() { c.name.clone() } else { c.experience.clone() })
            .or_else(|| self.game.doc.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "game".into());
        let parent = self.game
            .doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(PathBuf::from)
            .unwrap_or_else(rustudio_core::paths::home);
        self.project_export = Some(ExportDialog {
            opts: ExportOptions { name: safe_name(&name), ..Default::default() },
            parent: parent.display().to_string(),
            open_after: true,
            attach_after: false,
            error: None,
        });
    }

    /// File Sync's "New project…": the same window, set to attach the new
    /// folder to the open place.
    pub fn open_export_dialog_attach(&mut self) {
        self.open_export_dialog();
        if let Some(d) = &mut self.project_export {
            d.open_after = false;
            d.attach_after = true;
        }
    }

    pub fn open_settings_dialog(&mut self) {
        let Some(st) = self.project.as_ref() else { return };
        let cfg = (*st.config).clone();
        self.project_settings = Some(SettingsDialog { ignore_text: cfg.ignore_globs.join("\n"), cfg, error: None });
    }

    /// Draws the open project windows (once a frame).
    pub fn project_windows(&mut self, ctx: &egui::Context) {
        self.export_window(ctx);
        self.settings_window(ctx);
    }

    fn export_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.project_export.take() else { return };
        let mut open = true;
        let mut cancel = false;
        let mut go = false;
        let mut browse: Option<String> = None;
        let root = self.game.doc.dom.root_ref();
        let present: Vec<(&str, bool)> = CONTAINERS
            .iter()
            .copied()
            .filter(|(c, _)| {
                let mut r = root;
                c.split('/').all(|seg| {
                    let next = self.game.doc.dom.get_by_ref(r).and_then(|i| {
                        i.children().iter().copied().find(|k| self.game.doc.dom.get_by_ref(*k).is_some_and(|x| x.name == seg))
                    });
                    next.map(|n| r = n).is_some()
                })
            })
            .collect();

        let dark = theme::is_dark();
        let surface_bg = if dark { theme::panel_dark() } else { theme::faint_bg() };
        let border = theme::divider();
        let accent = theme::accent();
        let screen = ctx.content_rect();
        let max_size = (screen.size() - Vec2::new(32.0, 48.0)).max(Vec2::new(320.0, 300.0));
        let win_w = 540.0f32.min(max_size.x);
        let est_h = 540.0f32.min(max_size.y);
        let def_pos = screen.center() - Vec2::new(win_w, est_h) * 0.5;
        let inner_w = (win_w - 40.0).max(280.0);
        let max_body_h = (max_size.y - 110.0).max(200.0);

        let window_frame = egui::Frame::window(&ctx.global_style())
            .fill(theme::panel())
            .stroke(Stroke::new(1.0, border))
            .inner_margin(Margin::ZERO);

        egui::Window::new("Save as Project Folder")
            .id(egui::Id::new("project_export_window"))
            .collapsible(false)
            .resizable(false)
            .default_pos(def_pos)
            .constrain_to(screen)
            .min_width(win_w)
            .max_width(win_w)
            .frame(window_frame)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_min_width(win_w);

                // ── Scrollable Body ──────────────────────────────────────────
                egui::Frame::NONE
                    .inner_margin(Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        ui.set_min_width(inner_w);
                        egui::ScrollArea::vertical()
                            .id_salt("project_export_scroll")
                            .max_height(max_body_h)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_width(inner_w);

                                // Header subtitle with icon badge
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 12.0;
                                    let (badge, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                                    ui.painter().rect_filled(
                                        badge,
                                        CornerRadius::same(8),
                                        accent.gamma_multiply(if dark { 0.18 } else { 0.12 }),
                                    );
                                    ti::paint(ui.painter(), badge.shrink(8.0), "folder-plus", accent);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.label(
                                            RichText::new("Export as Rojo / Argon Project")
                                                .size(14.5)
                                                .strong()
                                                .color(theme::text()),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(
                                                    "Writes scripts as source files; everything else stays in a place file beside the project.",
                                                )
                                                .size(12.0)
                                                .color(theme::text_dim()),
                                            )
                                            .wrap(),
                                        );
                                    });
                                });

                                ui.add_space(14.0);

                                // Structured Project Name / Location / Output Path preview card
                                egui::Frame::new()
                                    .fill(surface_bg)
                                    .stroke(Stroke::new(1.0, border.gamma_multiply(if dark { 0.78 } else { 0.9 })))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(14, 12))
                                    .show(ui, |ui| {
                                        let card_inner = (inner_w - 28.0).max(220.0);
                                        let label_w = 92.0;
                                        let field_w = (card_inner - label_w - 12.0).max(140.0);
                                        egui::Grid::new("export_grid")
                                            .num_columns(2)
                                            .spacing([12.0, 10.0])
                                            .min_col_width(label_w)
                                            .show(ui, |ui| {
                                                ui.label(RichText::new("Project Name").size(12.5).color(theme::text()));
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut d.opts.name)
                                                        .desired_width(field_w)
                                                        .hint_text("my-experience"),
                                                );
                                                ui.end_row();

                                                ui.label(RichText::new("Location").size(12.5).color(theme::text()));
                                                ui.horizontal(|ui| {
                                                    let browse_w = 82.0;
                                                    ui.add(
                                                        egui::TextEdit::singleline(&mut d.parent)
                                                            .desired_width((field_w - browse_w - 8.0).max(100.0)),
                                                    );
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new("Browse…").size(12.0).color(theme::text()),
                                                            )
                                                            .fill(if dark { theme::panel_alt() } else { theme::panel() })
                                                            .stroke(Stroke::new(1.0, border))
                                                            .corner_radius(CornerRadius::same(5))
                                                            .min_size(Vec2::new(browse_w, 26.0)),
                                                        )
                                                        .clicked()
                                                    {
                                                        browse = Some(d.parent.clone());
                                                    }
                                                });
                                                ui.end_row();
                                            });

                                        ui.add_space(10.0);
                                        ui.separator();
                                        ui.add_space(8.0);

                                        let out_path = PathBuf::from(&d.parent)
                                            .join(safe_name(&d.opts.name))
                                            .display()
                                            .to_string();
                                        ui.horizontal(|ui| {
                                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                            ti::paint(ui.painter(), ir, "folder", theme::select());
                                            ui.label(RichText::new("Output").size(11.5).strong().color(theme::text_dim()));
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&out_path)
                                                        .monospace()
                                                        .size(11.5)
                                                        .color(theme::text()),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(&out_path);
                                        });
                                    });

                                ui.add_space(14.0);

                                // Clean 2-column Service Checkboxes
                                let selected_count = present
                                    .iter()
                                    .filter(|(c, _)| d.opts.containers.iter().any(|x| x == c))
                                    .count();
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Synced Services")
                                            .size(13.0)
                                            .strong()
                                            .color(theme::text()),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!("{selected_count} of {} selected", present.len()))
                                                .size(11.5)
                                                .color(theme::text_dim()),
                                        );
                                    });
                                });
                                ui.add_space(6.0);
                                egui::Frame::new()
                                    .fill(surface_bg)
                                    .stroke(Stroke::new(1.0, border.gamma_multiply(if dark { 0.78 } else { 0.9 })))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(14, 10))
                                    .show(ui, |ui| {
                                        if present.is_empty() {
                                            ui.label(
                                                RichText::new("No standard services present in this place.")
                                                    .size(12.0)
                                                    .color(theme::text_dim()),
                                            );
                                        } else {
                                            ui.columns(2, |cols| {
                                                for col in cols.iter_mut() {
                                                    col.spacing_mut().item_spacing.y = 6.0;
                                                }
                                                let half = present.len().div_ceil(2);
                                                for (n, (c, _)) in present.iter().enumerate() {
                                                    let col_idx = if n < half { 0 } else { 1 };
                                                    let mut on = d.opts.containers.iter().any(|x| x == c);
                                                    if cols[col_idx]
                                                        .checkbox(&mut on, RichText::new(*c).size(12.5).color(theme::text()))
                                                        .changed()
                                                    {
                                                        d.opts.containers.retain(|x| x != c);
                                                        if on {
                                                            d.opts.containers.push(c.to_string());
                                                        }
                                                    }
                                                }
                                            });
                                        }
                                    });

                                ui.add_space(14.0);

                                // Crisp Options Section
                                ui.label(RichText::new("Options").size(13.0).strong().color(theme::text()));
                                ui.add_space(6.0);
                                ui.spacing_mut().item_spacing.y = 6.0;
                                ui.checkbox(
                                    &mut d.opts.lua,
                                    RichText::new("Use .lua file extensions instead of .luau")
                                        .size(12.5)
                                        .color(theme::text()),
                                );
                                ui.checkbox(
                                    &mut d.opts.sourcemap,
                                    RichText::new("Keep sourcemap.json up to date (for luau-lsp)")
                                        .size(12.5)
                                        .color(theme::text()),
                                );
                                if ui
                                    .checkbox(
                                        &mut d.attach_after,
                                        RichText::new("Attach to this place with File Sync")
                                            .size(12.5)
                                            .color(theme::text()),
                                    )
                                    .on_hover_text(
                                        "Keeps this place open and links the new folder to it (Place wins: nothing in the place changes)",
                                    )
                                    .changed()
                                    && d.attach_after
                                {
                                    d.open_after = false;
                                }
                                if ui
                                    .checkbox(
                                        &mut d.open_after,
                                        RichText::new("Open the project folder afterwards")
                                            .size(12.5)
                                            .color(theme::text()),
                                    )
                                    .changed()
                                    && d.open_after
                                {
                                    d.attach_after = false;
                                }

                                if let Some(e) = &d.error {
                                    ui.add_space(10.0);
                                    let err_col = theme::error();
                                    egui::Frame::new()
                                        .fill(err_col.gamma_multiply(if dark { 0.16 } else { 0.10 }))
                                        .stroke(Stroke::new(1.0, err_col.gamma_multiply(0.45)))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::symmetric(10, 7))
                                        .show(ui, |ui| {
                                            ui.label(RichText::new(e).size(12.0).color(err_col));
                                        });
                                }
                            });
                    });

                // ── Footer Bar ───────────────────────────────────────────────
                egui::Frame::NONE
                    .fill(surface_bg)
                    .stroke(Stroke::new(1.0, border))
                    .inner_margin(Margin::symmetric(20, 12))
                    .show(ui, |ui| {
                        ui.set_min_width(inner_w);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Save as Project Folder")
                                            .size(13.0)
                                            .color(theme::text_on(accent)),
                                    )
                                    .fill(accent)
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(Vec2::new(172.0, 32.0)),
                                )
                                .clicked()
                            {
                                go = true;
                            }
                            ui.add_space(6.0);
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("Cancel").size(13.0).color(theme::text()))
                                        .fill(if dark { theme::panel_alt() } else { theme::panel() })
                                        .stroke(Stroke::new(1.0, border))
                                        .corner_radius(CornerRadius::same(6))
                                        .min_size(Vec2::new(84.0, 32.0)),
                                )
                                .clicked()
                            {
                                cancel = true;
                            }
                        });
                    });
            });
        if cancel {
            open = false;
        }
        if let Some(start) = browse {
            use crate::file_dialog::{Kind, Purpose};
            let fd = rfd::AsyncFileDialog::new().set_directory(&start);
            self.dialogs.start(Purpose::ProjectParent, fd, Kind::PickFolder);
        }
        if go {
            let dir = PathBuf::from(&d.parent).join(safe_name(&d.opts.name));
            let mut opts = d.opts.clone();
            opts.name = safe_name(&opts.name);
            if let Some(c) = &self.game.doc.cloud {
                opts.place_id = Some(c.place_id);
                opts.game_id = Some(c.universe_id);
            }
            self.game.sync_camera_to_doc();
            match crate::project_export::export(&self.game.doc, &dir, &opts) {
                Ok(rep) => {
                    self.info(format!(
                        "Saved as project folder {}: {} scripts, {} folders, {} model files",
                        dir.display(),
                        rep.scripts,
                        rep.folders,
                        rep.models
                    ));
                    for w in rep.warnings.iter().take(20) {
                        self.warn(format!("Project export: {w}"));
                    }
                    if d.attach_after {
                        if let Err(e) = self.file_sync_attach(&rep.project_file, crate::file_sync::settings::Initial::Place) {
                            self.error(format!("Saved the project, but File Sync couldn't attach it: {e}"));
                        }
                    } else if d.open_after {
                        self.open_project(&rep.project_file);
                    }
                    return;
                }
                Err(e) => d.error = Some(e),
            }
        }
        if open {
            self.project_export = Some(d);
        }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.project_settings.take() else { return };
        if self.project.is_none() {
            return;
        }
        let mut open = true;
        let mut cancel = false;
        let mut save = false;
        let mut write_map = false;

        let dark = theme::is_dark();
        let surface_bg = if dark { theme::panel_dark() } else { theme::faint_bg() };
        let border = theme::divider();
        let accent = theme::accent();
        let screen = ctx.content_rect();
        let max_size = (screen.size() - Vec2::new(32.0, 48.0)).max(Vec2::new(380.0, 320.0));
        let def_size = Vec2::new(660.0, 560.0).min(max_size);
        let def_pos = screen.center() - def_size * 0.5;
        let window_frame = egui::Frame::window(&ctx.global_style())
            .fill(theme::panel())
            .stroke(Stroke::new(1.0, border))
            .inner_margin(Margin::ZERO);

        egui::Window::new("Project Settings")
            .id(egui::Id::new("project_settings_window"))
            .collapsible(false)
            .resizable(true)
            .default_pos(def_pos)
            .default_size(def_size)
            .min_size(Vec2::new(500.0, 380.0).min(max_size))
            .max_size(max_size)
            .constrain_to(screen)
            .frame(window_frame)
            .open(&mut open)
            .show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                let full = egui::Rect::from_min_size(full.min, Vec2::new(full.width().max(460.0), full.height().max(320.0)));
                ui.allocate_rect(full, Sense::hover());

                let footer_h = 54.0;
                let body_h = (full.height() - footer_h - 1.0).max(160.0);
                let body_rect = egui::Rect::from_min_size(full.min, Vec2::new(full.width(), body_h));
                let footer_rect = egui::Rect::from_min_max(
                    egui::pos2(full.min.x, body_rect.max.y + 1.0),
                    full.max,
                );
                let p = ui.painter();
                p.rect_filled(footer_rect, 0.0, surface_bg);
                p.hline(full.x_range(), body_rect.max.y, Stroke::new(1.0, border));

                let mut body_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(body_rect.shrink2(Vec2::new(18.0, 14.0)))
                        .layout(Layout::top_down(Align::Min)),
                );
                body_ui.set_clip_rect(body_rect);

                egui::ScrollArea::vertical()
                    .id_salt("project_settings_scroll")
                    .auto_shrink([false, false])
                    .show(&mut body_ui, |ui| {
                        let c = &mut d.cfg;
                        let root_str = c.root.display().to_string();
                        ui.horizontal(|ui| {
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                            ti::paint(ui.painter(), ir, "folder", theme::select());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&root_str).monospace().size(12.0).color(theme::text_dim()),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&root_str);
                        });
                        ui.add_space(10.0);

                        egui::CollapsingHeader::new(RichText::new("Files").size(13.5).strong().color(theme::text()))
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.add_space(4.0);
                                egui::Grid::new("ps_files").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                                    ui.label(RichText::new("New script files").color(theme::text()));
                                    egui::ComboBox::from_id_salt("ps_lua")
                                        .selected_text(match c.lua_ext {
                                            LuaExt::Auto => "Match the folder",
                                            LuaExt::Luau => ".luau",
                                            LuaExt::Lua => ".lua",
                                        })
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut c.lua_ext, LuaExt::Auto, "Match the folder");
                                            ui.selectable_value(&mut c.lua_ext, LuaExt::Luau, ".luau");
                                            ui.selectable_value(&mut c.lua_ext, LuaExt::Lua, ".lua");
                                        });
                                    ui.end_row();
                                    ui.label(RichText::new("Line endings").color(theme::text()));
                                    egui::ComboBox::from_id_salt("ps_le")
                                        .selected_text(match c.line_endings {
                                            LineEndings::Keep => "Keep each file's",
                                            LineEndings::Lf => "LF",
                                            LineEndings::Crlf => "CRLF",
                                        })
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut c.line_endings, LineEndings::Keep, "Keep each file's");
                                            ui.selectable_value(&mut c.line_endings, LineEndings::Lf, "LF");
                                            ui.selectable_value(&mut c.line_endings, LineEndings::Crlf, "CRLF");
                                        });
                                    ui.end_row();
                                    ui.label(RichText::new("Deleted instances").color(theme::text()));
                                    egui::ComboBox::from_id_salt("ps_trash")
                                        .selected_text(if c.trash { "Files go to the trash" } else { "Files are deleted" })
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut c.trash, true, "Files go to the trash");
                                            ui.selectable_value(&mut c.trash, false, "Files are deleted");
                                        });
                                    ui.end_row();
                                });
                                ui.add_space(4.0);
                                ui.checkbox(
                                    &mut c.emit_legacy_scripts,
                                    "Legacy scripts (.client files are LocalScripts; off: Scripts with RunContext)",
                                );
                            });

                        ui.add_space(8.0);
                        egui::CollapsingHeader::new(RichText::new("Sourcemap").size(13.5).strong().color(theme::text()))
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.add_space(4.0);
                                ui.checkbox(&mut c.sourcemap, "Keep a sourcemap up to date (luau-lsp reads it)");
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("File").color(theme::text()));
                                    ui.text_edit_singleline(&mut c.sourcemap_path);
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new("Write now").size(12.0).color(theme::text()))
                                                .fill(if dark { theme::panel_alt() } else { theme::panel() })
                                                .stroke(Stroke::new(1.0, border))
                                                .corner_radius(CornerRadius::same(5)),
                                        )
                                        .clicked()
                                    {
                                        write_map = true;
                                    }
                                });
                                ui.checkbox(&mut c.sourcemap_non_scripts, "Include instances that aren't scripts");
                            });

                        ui.add_space(8.0);
                        egui::CollapsingHeader::new(RichText::new("Ignored files").size(13.5).strong().color(theme::text()))
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new("Glob patterns, one per line (relative to the project folder):")
                                        .size(12.0)
                                        .color(theme::text_dim()),
                                );
                                ui.add(
                                    egui::TextEdit::multiline(&mut d.ignore_text)
                                        .desired_rows(3)
                                        .desired_width(f32::INFINITY)
                                        .hint_text("**/*.spec.luau"),
                                );
                            });

                        ui.add_space(8.0);
                        egui::CollapsingHeader::new(RichText::new("Sync rules").size(13.5).strong().color(theme::text()))
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(
                                        "Tried before the defaults, top first. Pattern matches the file name or its path in the project.",
                                    )
                                    .size(12.0)
                                    .color(theme::text_dim()),
                                );
                                ui.add_space(4.0);
                                let mut remove = None;
                                let mut swap = None;
                                egui::Grid::new("ps_rules").num_columns(6).spacing([6.0, 4.0]).striped(true).show(ui, |ui| {
                                    ui.strong("Pattern");
                                    ui.strong("Becomes");
                                    ui.strong("Name suffix");
                                    ui.strong("Folder init file");
                                    ui.strong("Except");
                                    ui.label("");
                                    ui.end_row();
                                    let n = c.rules.len();
                                    for (i, r) in c.rules.iter_mut().enumerate() {
                                        ui.add(egui::TextEdit::singleline(&mut r.pattern).desired_width(112.0).hint_text("*.server.lua"));
                                        egui::ComboBox::from_id_salt(("ps_kind", i)).selected_text(kind_label(r.kind)).show_ui(ui, |ui| {
                                            for (_, label, k) in KINDS {
                                                ui.selectable_value(&mut r.kind, *k, *label);
                                            }
                                        });
                                        let mut suffix = r.suffix.clone().unwrap_or_default();
                                        if ui.add(egui::TextEdit::singleline(&mut suffix).desired_width(82.0).hint_text("auto")).changed() {
                                            r.suffix = (!suffix.is_empty()).then_some(suffix);
                                        }
                                        let mut child = r.child_pattern.clone().unwrap_or_default();
                                        if ui.add(egui::TextEdit::singleline(&mut child).desired_width(102.0).hint_text("init.server.lua")).changed() {
                                            r.child_pattern = (!child.is_empty()).then_some(child);
                                        }
                                        let mut ex = r.exclude.join(", ");
                                        if ui.add(egui::TextEdit::singleline(&mut ex).desired_width(92.0)).changed() {
                                            r.exclude = ex.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                                        }
                                        ui.horizontal(|ui| {
                                            if ui.add_enabled(i > 0, egui::Button::new("↑").small()).clicked() {
                                                swap = Some((i, i - 1));
                                            }
                                            if ui.add_enabled(i + 1 < n, egui::Button::new("↓").small()).clicked() {
                                                swap = Some((i, i + 1));
                                            }
                                            if ui.small_button(ti::text("x", 12.0)).clicked() {
                                                remove = Some(i);
                                            }
                                        });
                                        ui.end_row();
                                    }
                                });
                                if let Some((a, b)) = swap {
                                    c.rules.swap(a, b);
                                }
                                if let Some(i) = remove {
                                    c.rules.remove(i);
                                }
                                ui.add_space(4.0);
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new("+ Add rule").size(12.0).color(theme::text()))
                                            .fill(if dark { theme::panel_alt() } else { theme::panel() })
                                            .stroke(Stroke::new(1.0, border))
                                            .corner_radius(CornerRadius::same(5)),
                                    )
                                    .clicked()
                                {
                                    c.rules.push(SyncRule {
                                        pattern: String::new(),
                                        kind: Some(FileKind::Module),
                                        child_pattern: None,
                                        exclude: Vec::new(),
                                        suffix: None,
                                    });
                                }
                            });

                        if let Some(e) = &d.error {
                            ui.add_space(10.0);
                            let err_col = theme::error();
                            egui::Frame::new()
                                .fill(err_col.gamma_multiply(if dark { 0.16 } else { 0.10 }))
                                .stroke(Stroke::new(1.0, err_col.gamma_multiply(0.45)))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(e).size(12.0).color(err_col));
                                });
                        }
                    });

                // ── Footer Bar ───────────────────────────────────────────────
                let mut footer_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(footer_rect.shrink2(Vec2::new(18.0, 0.0)))
                        .layout(Layout::left_to_right(Align::Center)),
                );
                footer_ui.add(
                    egui::Label::new(
                        RichText::new("Saves to rustudio.toml & project file")
                            .size(11.5)
                            .color(theme::text_dim()),
                    )
                    .truncate(),
                );
                footer_ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Save & Reload")
                                    .size(13.0)
                                    .color(theme::text_on(accent)),
                            )
                            .fill(accent)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(Vec2::new(124.0, 32.0)),
                        )
                        .clicked()
                    {
                        save = true;
                    }
                    ui.add_space(6.0);
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Cancel").size(13.0).color(theme::text()))
                                .fill(if dark { theme::panel_alt() } else { theme::panel() })
                                .stroke(Stroke::new(1.0, border))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(82.0, 32.0)),
                        )
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });
        if cancel {
            open = false;
        }
        if write_map {
            let doc = &self.game.doc;
            if let Some(st) = self.project.as_mut() {
                let mut tmp = (*st.config).clone();
                tmp.sourcemap = true;
                tmp.sourcemap_path = d.cfg.sourcemap_path.clone();
                tmp.sourcemap_non_scripts = d.cfg.sourcemap_non_scripts;
                let keep = std::mem::replace(&mut st.config, std::sync::Arc::new(tmp));
                st.update_sourcemap(doc);
                st.config = keep;
                let p = st.root.join(&d.cfg.sourcemap_path);
                self.info(format!("Project: wrote {}", p.display()));
            }
        }
        if save {
            d.cfg.ignore_globs = d.ignore_text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
            d.cfg.rules.retain(|r| !r.pattern.trim().is_empty());
            let bad: Vec<String> = d
                .cfg
                .ignore_globs
                .iter()
                .chain(d.cfg.rules.iter().map(|r| &r.pattern))
                .filter(|g| glob::Pattern::new(g).is_err())
                .cloned()
                .collect();
            if !bad.is_empty() {
                d.error = Some(format!("Not a valid glob pattern: {}", bad.join(", ")));
            } else if let Some(file) = self.project.as_ref().map(|p| p.file.clone()) {
                // Edits outside the synced files go to the place first.
                if self.project.as_ref().is_some_and(|p| p.place_dirty) {
                    self.save_project();
                }
                match d.cfg.save(&file) {
                    Ok(()) => {
                        self.open_project(&file);
                        self.info("Project settings saved");
                        return;
                    }
                    Err(e) => d.error = Some(e),
                }
            }
        }
        if open {
            self.project_settings = Some(d);
        }
    }
}
