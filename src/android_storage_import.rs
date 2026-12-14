//! Foreground Android import staging, review and per-file results.
use super::{Document, Editor, PathBuf};
use rbx_dom_weak::{InstanceBuilder, WeakDom};
use rustudio_core::asset_import::{self, TargetKind};
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(serde::Deserialize)]
struct Entry {
    name: String,
    path: Option<String>,
    status: String,
}

pub(super) struct ImportPlan {
    root: PathBuf,
    document: u64,
    entries: Vec<Entry>,
    base: Option<usize>,
    started: bool,
    next: usize,
    working: Option<(usize, Receiver<Result<WeakDom, String>>)>,
    done: bool,
    notice: String,
}

fn extension(path: &str) -> String {
    std::path::Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}
fn is_place(path: &str) -> bool {
    matches!(extension(path).as_str(), "rbxl" | "rbxlx")
}
fn staged_path(root: &std::path::Path, relative: &str) -> Result<PathBuf, String> {
    let path = std::path::Path::new(relative);
    if path.is_absolute()
        || !path
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        return Err("Caminho de importação inválido".into());
    }
    let file = root.join(path).canonicalize().map_err(|e| e.to_string())?;
    if !file.starts_with(root) || !file.is_file() {
        return Err("Arquivo fora da área de importação".into());
    }
    if file.metadata().map_err(|e| e.to_string())?.len() > 64 * 1024 * 1024 {
        return Err(
            "O arquivo excede o limite de 64 MiB por arquivo do importador Android.".into(),
        );
    }
    Ok(file)
}

fn import_dom(path: &std::path::Path, target: TargetKind) -> Result<WeakDom, String> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Nome inválido")?;
    if matches!(extension(name).as_str(), "lua" | "luau") {
        let source = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Script");
        let (class, label) = if let Some(n) = stem.strip_suffix(".client") {
            ("LocalScript", n)
        } else if let Some(n) = stem.strip_suffix(".module") {
            ("ModuleScript", n)
        } else {
            ("Script", stem.strip_suffix(".server").unwrap_or(stem))
        };
        let mut builder = InstanceBuilder::new(class)
            .with_name(label)
            .with_property("Source", source);
        if class != "ModuleScript" {
            builder = builder.with_property("Disabled", true);
        }
        let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
        let root = dom.root_ref();
        dom.insert(root, builder);
        return Ok(dom);
    }
    let mut dom = asset_import::import_local_file(path, target)?;
    let scripts: Vec<_> = dom
        .descendants()
        .filter(|i| matches!(i.class.as_str(), "Script" | "LocalScript"))
        .map(|i| i.referent())
        .collect();
    for id in scripts {
        if let Some(instance) = dom.get_by_ref_mut(id) {
            instance.properties.insert("Disabled".into(), true.into());
        }
    }
    Ok(dom)
}

impl Editor {
    pub(crate) fn start_android_storage_import(&mut self) {
        if self.app_suspended
            || self.game.play.is_some()
            || self.storage_import.is_some()
            || self.dialogs.busy()
        {
            return;
        }
        if !self.dialogs.start_android_storage_import(self.game.doc.id) {
            self.warn("Não foi possível abrir o importador");
        }
    }
    pub(super) fn receive_android_storage_import(
        &mut self,
        manifest: &std::path::Path,
        document: u64,
    ) {
        let result = (|| -> Result<ImportPlan, String> {
            let home =
                rustudio_core::android_ffi::files_dir().ok_or("Armazenamento indisponível")?;
            let staging = home
                .join("storage-imports")
                .canonicalize()
                .map_err(|e| e.to_string())?;
            let manifest = manifest.canonicalize().map_err(|e| e.to_string())?;
            let root = manifest.parent().ok_or("Manifesto inválido")?.to_path_buf();
            if root.parent() != Some(staging.as_path())
                || manifest.file_name().and_then(|s| s.to_str()) != Some("manifest.json")
                || manifest.metadata().map_err(|e| e.to_string())?.len() > 2 * 1024 * 1024
            {
                return Err("Manifesto inválido".into());
            }
            let entries: Vec<Entry> =
                serde_json::from_slice(&std::fs::read(&manifest).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            if entries.len() > 256 {
                return Err("Muitos arquivos".into());
            }
            Ok(ImportPlan {
                root,
                document,
                entries,
                base: None,
                started: false,
                next: 0,
                working: None,
                done: false,
                notice: String::new(),
            })
        })();
        match result {
            Ok(plan) => self.storage_import = Some(plan),
            Err(e) => self.error(format!("Importação: {e}")),
        }
    }

    pub(super) fn android_storage_import_tick(&mut self, ctx: &egui::Context) {
        let Some(mut plan) = self.storage_import.take() else {
            return;
        };
        let mut close = false;
        let mut start = false;
        if !plan.started {
            egui::Modal::new(egui::Id::new("android_storage_import_review")).show(ctx, |ui| {
                ui.set_max_width((ctx.content_rect().width()-40.0).clamp(180.0,520.0));
                ui.heading("Importar arquivos / ZIP");
                ui.label("Limites: 64 MiB por arquivo, 128 MiB por ZIP e 256 MiB no total. A cópia é feita em blocos, com progresso.");
                ui.label("Revise os arquivos. Scripts novos ficam desativados. Não publica assets automaticamente. Se estiver em Team Create, as inserções alteram o mapa compartilhado.");
                ui.radio_value(&mut plan.base, None, "Manter mapa atual");
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    for (i,e) in plan.entries.iter().enumerate() {
                        if e.path.as_deref().is_some_and(is_place) {
                            ui.radio_value(&mut plan.base, Some(i), format!("Abrir mapa: {}",e.name));
                        } else { ui.label(format!("{} — {}",e.name,e.status)); }
                    }
                });
                if plan.base.is_some() { ui.label("Para abrir um mapa, salve/feche antes o projeto atual e saia do Team Create."); }
                ui.label(&plan.notice);
                ui.horizontal(|ui| {
                    start = ui.button("Importar").clicked();
                    close = ui.button("Cancelar").clicked();
                });
            });
            if start {
                if self.app_suspended
                    || self.game.play.is_some()
                    || self.game.doc.id != plan.document
                {
                    plan.notice =
                        "Documento mudou ou Play está ativo. Cancele e selecione novamente.".into();
                } else if let Some(index) = plan.base {
                    if !self.start.visible
                        && self.leave_check() != crate::cloud_ui::live_status::Leave::Free
                        || self.live_session_open()
                    {
                        plan.notice = "Salve/feche o documento e encerre o Team Create antes de abrir outro mapa.".into();
                    } else {
                        let opened = plan.entries[index]
                            .path
                            .as_deref()
                            .ok_or("Arquivo indisponível".to_string())
                            .and_then(|p| staged_path(&plan.root, p))
                            .and_then(|p| Document::open(&p));
                        match opened {
                            Ok(mut doc) => {
                                let ids: Vec<_> = doc
                                    .dom
                                    .descendants()
                                    .filter(|i| {
                                        matches!(i.class.as_str(), "Script" | "LocalScript")
                                    })
                                    .map(|i| i.referent())
                                    .collect();
                                for id in ids {
                                    if let Some(i) = doc.dom.get_by_ref_mut(id) {
                                        i.properties.insert("Disabled".into(), true.into());
                                    }
                                }
                                // No app-private temporary path becomes the user's save target.
                                doc.path = None;
                                self.set_document(doc);
                                self.start.visible = false;
                                plan.document = self.game.doc.id;
                                plan.entries[index].status = "Importado — mapa aberto".into();
                                plan.started = true;
                            }
                            Err(e) => {
                                plan.entries[index].status = format!("Falha: {e}");
                                plan.notice =
                                    "Mapa não aberto. Escolha outro ou mantenha o atual.".into();
                            }
                        }
                    }
                } else if self.start.visible {
                    plan.notice = "Abra ou crie um mapa antes de importar assets.".into();
                } else {
                    plan.started = true;
                }
            }
        } else {
            if !plan.done && (self.game.doc.id != plan.document || self.game.play.is_some()) {
                for e in &mut plan.entries {
                    if e.status == "Preparado" {
                        e.status = "Cancelado — documento mudou ou Play iniciou".into();
                    }
                }
                plan.working = None;
                plan.done = true;
            }
            if !self.app_suspended && !plan.done {
                if let Some((index, rx)) = plan.working.take() {
                    match rx.try_recv() {
                        Ok(Ok(dom)) => {
                            let parent = self.game.doc.default_parent();
                            let refs = self.game.doc.try_paste_dom(dom, parent, "Android import");
                            plan.entries[index].status = if refs.is_empty() {
                                "Falha — nenhum objeto inserido".into()
                            } else {
                                format!("Importado — {} objeto(s)", refs.len())
                            };
                            if !refs.is_empty() {
                                self.select(refs);
                            }
                        }
                        Ok(Err(e)) => plan.entries[index].status = format!("Falha: {e}"),
                        Err(TryRecvError::Disconnected) => {
                            plan.entries[index].status = "Falha — processamento interrompido".into()
                        }
                        Err(TryRecvError::Empty) => plan.working = Some((index, rx)),
                    }
                }
                if plan.working.is_none() {
                    while plan.next < plan.entries.len() {
                        let index = plan.next;
                        plan.next += 1;
                        let e = &mut plan.entries[index];
                        if e.status != "Preparado" {
                            continue;
                        }
                        let Some(rel) = e.path.as_deref() else {
                            continue;
                        };
                        if is_place(rel) {
                            e.status = "Ignorado — mapa não selecionado".into();
                            continue;
                        }
                        if matches!(extension(rel).as_str(), "mtl" | "bin") {
                            e.status =
                                "Dependência preparada — não é um objeto independente".into();
                            continue;
                        }
                        match staged_path(&plan.root, rel) {
                            Ok(path) => {
                                let (tx, rx) = mpsc::channel();
                                match std::thread::Builder::new()
                                    .name("android-asset-import".into())
                                    .spawn(move || {
                                        let _ = tx.send(import_dom(&path, TargetKind::Workspace));
                                    }) {
                                    Ok(_) => {
                                        plan.working = Some((index, rx));
                                        break;
                                    }
                                    Err(err) => e.status = format!("Falha: {err}"),
                                }
                            }
                            Err(err) => e.status = format!("Falha: {err}"),
                        }
                    }
                    if plan.next == plan.entries.len() && plan.working.is_none() {
                        plan.done = true;
                    }
                }
            }
            egui::Modal::new(egui::Id::new("android_storage_import_results")).show(ctx, |ui| {
                ui.set_max_width((ctx.content_rect().width() - 40.0).clamp(180.0, 520.0));
                let ok = plan
                    .entries
                    .iter()
                    .filter(|e| e.status.starts_with("Importado"))
                    .count();
                ui.heading(if plan.done {
                    "Resultado da importação"
                } else {
                    "Importando arquivos…"
                });
                ui.label(format!(
                    "{ok} importado(s) / {} entrada(s)",
                    plan.entries.len()
                ));
                egui::ScrollArea::vertical()
                    .max_height(220.0)
                    .show(ui, |ui| {
                        for e in &plan.entries {
                            ui.label(format!("{} — {}", e.name, e.status));
                        }
                    });
                if plan.done {
                    close = ui.button("Fechar").clicked();
                } else {
                    ui.label("Importando um arquivo por vez.");
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
            });
        }
        if close {
            // Only a validated fresh private staging directory, never source files.
            if let Err(e) = std::fs::remove_dir_all(&plan.root) {
                self.warn(format!("Limpeza da importação: {e}"));
            }
        } else {
            self.storage_import = Some(plan);
        }
    }
}
