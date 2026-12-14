#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod icon;

use eframe::egui::{self, Color32, RichText};
use metaforge::{
    engine::{self, Change, Report},
    export::{self, Format},
    naming, preferences, preview, tools,
};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
};

fn main() -> eframe::Result {
    let mut paths = Vec::new();
    let mut theme = String::new();
    let mut lang = "en".to_owned();
    let mut args = std::env::args_os().skip(1);
    let mut positional = false;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--") if !positional => positional = true,
            Some("--theme") if !positional => {
                if let Some(v) = args.next() {
                    theme = v.to_string_lossy().into_owned();
                }
            }
            Some("--lang") if !positional => {
                if let Some(v) = args.next() {
                    lang = v.to_string_lossy().into_owned();
                }
            }
            Some("--version") if !positional => {
                println!("MetaForge {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(egui::IconData {
                rgba: icon::rgba(),
                width: icon::SIZE,
                height: icon::SIZE,
            })
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([1000.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "MetaForge",
        options,
        Box::new(move |cc| {
            let mut app = App::new(theme, lang);
            app.apply_theme(&cc.egui_ctx);
            app.add_paths(paths, &cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Inspector,
    Editor,
    Batch,
    Privacy,
    Compare,
    History,
    Settings,
}
impl Page {
    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Inspector => "Inspector",
            Self::Editor => "Editor",
            Self::Batch => "Batch tools",
            Self::Privacy => "Privacy cleaner",
            Self::Compare => "Compare",
            Self::History => "History",
            Self::Settings => "Settings",
        }
    }
}

struct Entry {
    path: PathBuf,
    report: Option<Report>,
    error: Option<String>,
}
enum Event {
    Inspected(usize, Result<Report, String>),
    Copied(PathBuf, Result<Report, String>),
    NamedCopy(PathBuf, Result<PathBuf, String>),
    Previewed(PathBuf, Result<preview::Preview, String>),
    Notice(String),
    Done,
}
struct Job {
    receiver: Receiver<Event>,
    cancel: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    total: usize,
    complete: usize,
}
#[derive(Clone)]
struct Pending {
    paths: Vec<(PathBuf, PathBuf)>,
    changes: Vec<Change>,
    naming: bool,
}

struct App {
    page: Page,
    entries: Vec<Entry>,
    selected: Option<usize>,
    theme: String,
    lang: String,
    filter: String,
    draft_field: usize,
    draft_value: String,
    remove_field: bool,
    privacy: BTreeSet<String>,
    compare_a: usize,
    compare_b: usize,
    only_different: bool,
    export_format: Format,
    history: Vec<String>,
    status: String,
    job: Option<Job>,
    pending: Option<Pending>,
    retry_plan: Option<Pending>,
    batch_filter: String,
    name_field: usize,
    image_preview: Option<(PathBuf, egui::TextureHandle, [u32; 2])>,
    preview_error: Option<String>,
    prefs: preferences::Preferences,
    prefs_dirty: bool,
}

impl App {
    fn new(theme: String, lang: String) -> Self {
        let result = preferences::path()
            .ok_or("No local configuration directory".to_owned())
            .and_then(|path| preferences::load(&path));
        let (prefs, status) = match result {
            Ok(prefs) => (
                prefs,
                "Ready. Open files to inspect metadata locally.".to_owned(),
            ),
            Err(error) => (
                preferences::Preferences::default(),
                format!("Settings not loaded: {error}"),
            ),
        };
        let theme = if matches!(theme.as_str(), "light" | "dark" | "black" | "system") {
            theme
        } else {
            prefs.theme.clone()
        };
        let history = if prefs.remember_history {
            prefs.history.clone()
        } else {
            Vec::new()
        };
        Self {
            page: Page::Overview,
            entries: Vec::new(),
            selected: None,
            theme,
            lang,
            filter: String::new(),
            draft_field: 0,
            draft_value: String::new(),
            remove_field: false,
            privacy: BTreeSet::new(),
            compare_a: 0,
            compare_b: 1,
            only_different: true,
            export_format: Format::Json,
            history,
            status,
            job: None,
            pending: None,
            retry_plan: None,
            batch_filter: String::new(),
            name_field: 0,
            image_preview: None,
            preview_error: None,
            prefs,
            prefs_dirty: false,
        }
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        let mut visuals = match self.theme.as_str() {
            "dark" | "black" => egui::Visuals::dark(),
            "system" => match ctx.style().visuals.dark_mode {
                true => egui::Visuals::dark(),
                false => egui::Visuals::light(),
            },
            _ => egui::Visuals::light(),
        };
        if self.theme == "black" {
            visuals.panel_fill = Color32::BLACK;
        }
        visuals.selection.bg_fill = Color32::from_rgb(40, 105, 185);
        visuals.selection.stroke.color = Color32::WHITE;
        ctx.set_visuals(visuals);
    }

    fn message(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.status = text.clone();
        self.history.push(text);
        if self.history.len() > 1000 {
            self.history.remove(0);
        }
        if self.prefs.remember_history {
            self.prefs_dirty = true;
        }
    }

    fn save_preferences(&mut self) {
        self.prefs.history = if self.prefs.remember_history {
            self.history
                .iter()
                .rev()
                .take(200)
                .cloned()
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect()
        } else {
            Vec::new()
        };
        self.prefs_dirty = false;
        let result = preferences::path()
            .ok_or("No local configuration directory".to_owned())
            .and_then(|path| preferences::save(&path, &self.prefs));
        if let Err(error) = result {
            self.status = format!(
                "Settings/history could not be saved or cleared: {error}. Previous disk data may remain."
            );
        }
    }

    fn selected_report(&self) -> Option<&Report> {
        self.entries.get(self.selected?)?.report.as_ref()
    }

    fn select(&mut self, index: usize) {
        if self.selected != Some(index) {
            self.selected = Some(index);
            self.image_preview = None;
            self.preview_error = None;
            self.privacy.clear();
            self.draft_value.clear();
            self.remove_field = false;
        }
    }

    fn start<F>(&mut self, ctx: &egui::Context, total: usize, f: F)
    where
        F: FnOnce(Arc<AtomicBool>, Arc<AtomicBool>, Sender<Event>, egui::Context) + Send + 'static,
    {
        if self.job.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let signal = cancel.clone();
        let paused = Arc::new(AtomicBool::new(false));
        let pause_signal = paused.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            f(signal, pause_signal, sender.clone(), ctx.clone());
            let _ = sender.send(Event::Done);
            ctx.request_repaint();
        });
        self.job = Some(Job {
            receiver,
            cancel,
            paused,
            total,
            complete: 0,
        });
    }

    fn inspect_indices(&mut self, indices: Vec<usize>, ctx: &egui::Context) {
        if self.job.is_some() || indices.is_empty() {
            return;
        }
        let tasks: Vec<_> = indices
            .into_iter()
            .filter_map(|i| {
                let entry = self.entries.get_mut(i)?;
                entry.error = None;
                Some((i, entry.path.clone()))
            })
            .collect();
        self.status = format!("Inspecting {} file(s)...", tasks.len());
        self.start(ctx, tasks.len(), move |cancel, paused, sender, ctx| {
            for (index, path) in tasks {
                if !await_next_file(&cancel, &paused) {
                    break;
                }
                let result = engine::inspect(&path, &cancel);
                if sender.send(Event::Inspected(index, result)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>, ctx: &egui::Context) {
        if self.job.is_some() || paths.is_empty() {
            return;
        }
        let mut indices = Vec::new();
        for path in paths {
            let path = match engine::source(&path) {
                Ok(path) => path,
                Err(e) => {
                    self.message(format!("{}: {e}", path.display()));
                    continue;
                }
            };
            if self.entries.iter().any(|e| e.path == path) {
                continue;
            }
            let index = self.entries.len();
            self.entries.push(Entry {
                path,
                report: None,
                error: None,
            });
            indices.push(index);
        }
        if let Some(&index) = indices.first() {
            self.select(index);
            self.page = Page::Inspector;
        }
        self.inspect_indices(indices, ctx);
    }

    fn open(&mut self, ctx: &egui::Context) {
        if let Some(paths) = rfd::FileDialog::new().pick_files() {
            self.add_paths(paths, ctx);
        }
    }

    fn batch_matches(&self, entry: &Entry) -> bool {
        let query = self.batch_filter.trim().to_lowercase();
        query.is_empty()
            || entry.path.to_string_lossy().to_lowercase().contains(&query)
            || entry
                .report
                .as_ref()
                .is_some_and(|report| report.format.to_lowercase().contains(&query))
    }

    fn prepare(&mut self, changes: Vec<Change>, batch: bool) {
        if let Err(e) = engine::validate(&changes) {
            self.message(e);
            return;
        }
        let mut paths = Vec::new();
        for (i, entry) in self.entries.iter().enumerate() {
            if !batch && self.selected != Some(i) {
                continue;
            }
            if batch && self.page == Page::Batch && !self.batch_matches(entry) {
                continue;
            }
            if let Some(report) = &entry.report {
                match engine::copy_destination(&report.path) {
                    Ok(output) => paths.push((report.path.clone(), output)),
                    Err(e) => {
                        self.status = e;
                        return;
                    }
                }
            }
        }
        if paths.is_empty() {
            self.message("Inspect files first.");
            return;
        }
        self.pending = Some(Pending {
            paths,
            changes,
            naming: false,
        });
    }

    fn prepare_naming(&mut self) {
        let field = naming::NAME_FIELDS[self.name_field];
        let mut paths = Vec::new();
        let mut used = BTreeSet::new();
        let mut notices = Vec::new();
        for entry in &self.entries {
            if !self.batch_matches(entry) {
                continue;
            }
            if let Some(report) = &entry.report {
                match naming::destination(report, field) {
                    Ok(destination) => {
                        let key = destination.to_string_lossy().to_lowercase();
                        if used.insert(key) {
                            paths.push((report.path.clone(), destination));
                        } else {
                            notices.push(format!(
                                "Naming skipped: {} — duplicate destination",
                                report.path.display()
                            ));
                        }
                    }
                    Err(e) => {
                        notices.push(format!("Naming skipped: {} — {e}", report.path.display()))
                    }
                }
            }
        }
        for notice in notices {
            self.message(notice);
        }
        if paths.is_empty() {
            self.message("No usable, non-conflicting metadata filenames. See History.");
            return;
        }
        self.pending = Some(Pending {
            paths,
            changes: Vec::new(),
            naming: true,
        });
    }

    fn load_preview(&mut self, ctx: &egui::Context, media: Option<bool>) {
        let Some(path) = self.selected_report().map(|r| r.path.clone()) else {
            return;
        };
        self.image_preview = None;
        self.preview_error = None;
        self.start(ctx, 1, move |cancel, _paused, sender, ctx| {
            let result = match media {
                Some(video) => preview::media(&path, video, &cancel),
                None => preview::load(&path, &cancel),
            };
            let _ = sender.send(Event::Previewed(path, result));
            ctx.request_repaint();
        });
    }

    fn preview_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        Self::heading(ui, "Preview", "Local image and media previews");
        let Some(report) = self.selected_report() else {
            ui.label("Select an inspected file.");
            return;
        };
        let is_image = matches!(report.format.as_str(), "JPEG" | "PNG");
        let is_media = preview::media_demuxers(&report.format).is_some();
        let filename = report
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let format = report.format.clone();
        ui.strong(filename);
        ui.label(format);
        ui.separator();
        if !is_image && !is_media {
            ui.label("Preview is not supported for this format.");
            return;
        }
        if let Some((_, texture, original_size)) = &self.image_preview {
            let size = texture.size_vec2();
            let scale = (ui.available_width() / size.x).min(1.0);
            ui.image((texture.id(), size * scale));
            ui.label(format!(
                "{} × {} pixels",
                original_size[0], original_size[1]
            ));
            ui.label(
                RichText::new(if is_image {
                    "Raw image orientation; metadata rotation may differ."
                } else {
                    "Generated preview dimensions, not source dimensions."
                })
                .weak()
                .small(),
            );
        }
        if let Some(error) = &self.preview_error {
            ui.label(error);
        }
        if is_image {
            if ui
                .button(if self.image_preview.is_some() {
                    "Reload preview"
                } else {
                    "Load preview"
                })
                .clicked()
            {
                self.load_preview(ctx, None);
            }
        } else {
            ui.label("Media previews require FFmpeg; playback requires FFplay.");
            if ui.button("Video frame / artwork").clicked() {
                self.load_preview(ctx, Some(true));
            }
            if ui.button("Audio waveform (10 sec)").clicked() {
                self.load_preview(ctx, Some(false));
            }
            if ui.button("Play local clip (30 sec)").clicked() {
                if let Some(path) = self.selected_report().map(|r| r.path.clone()) {
                    self.start(ctx, 1, move |cancel, _paused, sender, ctx| {
                        let result = preview::play(&path, &cancel);
                        let _ = sender.send(Event::Notice(match result {
                            Ok(()) => "Playback finished.".into(),
                            Err(e) => format!("Playback ended: {e}"),
                        }));
                        ctx.request_repaint();
                    });
                }
            }
        }
        ui.separator();
        if ui.button("Edit metadata").clicked() {
            self.page = Page::Editor;
        }
        if ui.button("Inspect privacy").clicked() {
            self.page = Page::Privacy;
        }
    }

    fn run_pending(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        if self.job.is_some() {
            return;
        }
        self.status = "Writing and verifying new copies...".into();
        self.retry_plan = Some(pending.clone());
        self.start(
            ctx,
            pending.paths.len(),
            move |cancel, paused, sender, ctx| {
                for (input, output) in pending.paths {
                    if !await_next_file(&cancel, &paused) {
                        break;
                    }
                    let event = if pending.naming {
                        Event::NamedCopy(input.clone(), naming::copy(&input, &output, &cancel))
                    } else {
                        Event::Copied(
                            input.clone(),
                            engine::edit_copy(&input, &output, &pending.changes, &cancel),
                        )
                    };
                    if sender.send(event).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            },
        );
    }

    fn export_reports(&mut self, all: bool, ctx: &egui::Context) {
        let reports: Vec<_> = if all {
            self.entries
                .iter()
                .filter(|e| self.page != Page::Batch || self.batch_matches(e))
                .filter_map(|e| e.report.clone())
                .collect()
        } else {
            self.selected_report().cloned().into_iter().collect()
        };
        if reports.is_empty() {
            self.message("No inspected files to export.");
            return;
        }
        let format = self.export_format;
        let extension = match format {
            Format::Json => "json",
            Format::Csv => "csv",
            Format::Text => "txt",
            Format::Markdown => "md",
        };
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("metadata.{extension}"))
            .add_filter("Report", &[extension])
            .save_file()
        else {
            return;
        };
        self.start(ctx, 1, move |cancel, _paused, sender, ctx| {
            let result = export::encode(&reports, format).and_then(|bytes| {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Cancelled".into());
                }
                engine::write_new(&path, &bytes)
            });
            let _ = sender.send(Event::Notice(match result {
                Ok(()) => format!("Exported {}", path.display()),
                Err(e) => format!("Export failed: {e}"),
            }));
            ctx.request_repaint();
        });
    }

    fn export_comparison(
        &mut self,
        before: PathBuf,
        after: PathBuf,
        differences: Vec<engine::Difference>,
        ctx: &egui::Context,
    ) {
        let format = self.export_format;
        let ext = format.extension();
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("comparison.{ext}"))
            .add_filter("Report", &[ext])
            .save_file()
        else {
            return;
        };
        self.start(ctx, 1, move |cancel, _paused, sender, ctx| {
            let result = export::encode_comparison(&before, &after, &differences, format).and_then(
                |bytes| {
                    if cancel.load(Ordering::Relaxed) {
                        return Err("Cancelled".into());
                    }
                    engine::write_new(&path, &bytes)
                },
            );
            let _ = sender.send(Event::Notice(match result {
                Ok(()) => format!("Exported {}", path.display()),
                Err(e) => format!("Export failed: {e}"),
            }));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let mut events = Vec::new();
        let mut finished = false;
        if let Some(job) = &mut self.job {
            loop {
                match job.receiver.try_recv() {
                    Ok(Event::Done) => {
                        finished = true;
                        break;
                    }
                    Ok(event) => {
                        job.complete += 1;
                        events.push(event);
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        events.push(Event::Notice("Worker disconnected unexpectedly.".into()));
                        finished = true;
                        break;
                    }
                }
            }
        }
        for event in events {
            match event {
                Event::Inspected(index, result) => {
                    if let Some(entry) = self.entries.get_mut(index) {
                        let msg = match result {
                            Ok(report) => {
                                let count = report.fields.len();
                                entry.report = Some(report);
                                entry.error = None;
                                format!("Inspected {} — {count} fields", entry.path.display())
                            }
                            Err(e) => {
                                entry.report = None;
                                entry.error = Some(e.clone());
                                format!("Inspection failed: {} — {e}", entry.path.display())
                            }
                        };
                        self.message(msg);
                    }
                }
                Event::Copied(path, result) => match result {
                    Ok(report) => {
                        if let Some(plan) = &mut self.retry_plan {
                            plan.paths.retain(|(src, _)| *src != path);
                        }
                        let name = report.path.display().to_string();
                        self.entries.push(Entry {
                            path: report.path.clone(),
                            report: Some(report),
                            error: None,
                        });
                        self.message(format!("Verified new copy: {name}"));
                    }
                    Err(e) => self.message(format!("Copy failed: {} — {e}", path.display())),
                },
                Event::NamedCopy(input, result) => match result {
                    Ok(path) => {
                        if let Some(plan) = &mut self.retry_plan {
                            plan.paths.retain(|(src, _)| *src != input);
                        }
                        if !self.entries.iter().any(|e| e.path == path) {
                            self.entries.push(Entry {
                                path: path.clone(),
                                report: None,
                                error: None,
                            });
                        }
                        self.message(format!("SHA-256 verified named copy: {}", path.display()));
                    }
                    Err(e) => self.message(format!("Naming failed: {} — {e}", input.display())),
                },
                Event::Previewed(path, result) => {
                    if self
                        .selected_report()
                        .is_some_and(|report| report.path == path)
                    {
                        match result {
                            Ok(image) => {
                                let color = egui::ColorImage::from_rgba_unmultiplied(
                                    [image.width as usize, image.height as usize],
                                    &image.rgba,
                                );
                                let texture = ctx.load_texture(
                                    "selected-file-preview",
                                    color,
                                    egui::TextureOptions::LINEAR,
                                );
                                self.image_preview = Some((path, texture, image.original_size));
                                self.preview_error = None;
                            }
                            Err(error) => self.preview_error = Some(error),
                        }
                    }
                }
                Event::Notice(message) => self.message(message),
                Event::Done => {}
            }
        }
        if finished {
            if let Some(job) = self.job.take() {
                self.message(format!(
                    "Operation ended: {} of {} task(s) returned results. See History for outcomes.",
                    job.complete, job.total
                ));
            }
        }
    }

    fn heading(ui: &mut egui::Ui, title: &str, subtitle: &str) {
        ui.heading(title);
        ui.label(RichText::new(subtitle).weak());
        ui.add_space(12.0);
    }

    fn export_selector(&mut self, ui: &mut egui::Ui) {
        egui::ComboBox::from_id_salt("export-format")
            .selected_text(format!("{:?}", self.export_format))
            .show_ui(ui, |ui| {
                for format in [Format::Json, Format::Csv, Format::Text, Format::Markdown] {
                    ui.selectable_value(&mut self.export_format, format, format!("{format:?}"));
                }
            });
    }

    fn file_list(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("FILES").strong().small());
        egui::ScrollArea::vertical()
            .id_salt("files")
            .show(ui, |ui| {
                let mut chosen = None;
                for (i, entry) in self.entries.iter().enumerate() {
                    let name = entry.path.file_name().unwrap_or_default().to_string_lossy();
                    let mark = if entry.error.is_some() {
                        "!"
                    } else if entry.report.is_some() {
                        "✓"
                    } else {
                        "…"
                    };
                    if ui
                        .selectable_label(self.selected == Some(i), format!("{mark}  {name}"))
                        .on_hover_text(entry.path.display().to_string())
                        .clicked()
                    {
                        chosen = Some(i);
                    }
                }
                if let Some(i) = chosen {
                    self.select(i);
                }
            });
    }

    fn inspector(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        Self::heading(
            ui,
            "Inspector",
            "Actual file properties and embedded metadata",
        );
        if self.selected_report().is_none() {
            if let Some(entry) = self.selected.and_then(|i| self.entries.get(i)) {
                ui.label(
                    entry
                        .error
                        .as_deref()
                        .unwrap_or("Inspection has not completed."),
                );
                if ui.button("Inspect selected file").clicked() {
                    if let Some(i) = self.selected {
                        self.inspect_indices(vec![i], ctx);
                    }
                }
            } else {
                ui.label("Choose a file or drop one into the window.");
            }
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Filter");
            ui.text_edit_singleline(&mut self.filter);
            self.export_selector(ui);
            if ui.button("Export").clicked() {
                self.export_reports(false, ctx);
            }
        });
        let report = self.selected_report().expect("selection exists");
        ui.label(RichText::new(report.path.display().to_string()).strong());
        ui.label(format!(
            "{} • {} observed fields",
            report.format,
            report.fields.len()
        ));
        for warning in &report.warnings {
            ui.label(RichText::new(warning).color(Color32::from_rgb(190, 120, 20)));
        }
        ui.separator();
        let query = self.filter.to_lowercase();
        let groups: BTreeSet<_> = report
            .fields
            .keys()
            .map(|k| k.split(':').next().unwrap_or("Other"))
            .collect();
        egui::ScrollArea::vertical()
            .id_salt("properties")
            .show(ui, |ui| {
                for group in groups {
                    let entries: Vec<_> = report
                        .fields
                        .iter()
                        .filter(|(k, v)| {
                            k.split(':').next() == Some(group)
                                && (k.to_lowercase().contains(&query)
                                    || v.to_string().to_lowercase().contains(&query))
                        })
                        .collect();
                    if entries.is_empty() {
                        continue;
                    }
                    egui::CollapsingHeader::new(format!("{group}  ({})", entries.len()))
                        .default_open(true)
                        .show(ui, |ui| {
                            egui::Grid::new(("metadata", group))
                                .striped(true)
                                .num_columns(2)
                                .show(ui, |ui| {
                                    for (field, value) in entries {
                                        ui.label(RichText::new(field).strong());
                                        ui.label(
                                            value
                                                .as_str()
                                                .map(str::to_owned)
                                                .unwrap_or_else(|| value.to_string()),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });
                }
            });
    }

    fn edit_form(&mut self, ui: &mut egui::Ui, batch: bool) {
        ui.label("Verified copies only. Images use ExifTool; FLAC, simple MP3 ID3 and Office use native parsers.");
        let format = self
            .selected_report()
            .map(|r| r.format.clone())
            .unwrap_or_default();
        let supported: Vec<_> = engine::EDIT_FIELDS
            .iter()
            .enumerate()
            .filter(|(_, field)| batch || engine::field_supported(&format, field))
            .collect();
        if supported.is_empty() {
            ui.label("No writable fields for this file format.");
            return;
        }
        if !supported
            .iter()
            .any(|(index, _)| *index == self.draft_field)
        {
            self.draft_field = supported[0].0;
            self.draft_value.clear();
        }
        let field = engine::EDIT_FIELDS[self.draft_field];
        egui::ComboBox::from_id_salt("edit-field")
            .selected_text(field)
            .show_ui(ui, |ui| {
                for (index, name) in supported {
                    if ui
                        .selectable_value(&mut self.draft_field, index, *name)
                        .changed()
                    {
                        self.draft_value.clear();
                    }
                }
            });
        let field = engine::EDIT_FIELDS[self.draft_field];
        if !batch {
            let old = self
                .selected_report()
                .and_then(|r| r.fields.get(field))
                .map(ToString::to_string)
                .unwrap_or_else(|| "Not observed (may be absent or unsupported)".into());
            ui.label(format!("Observed value: {old}"));
        }
        ui.checkbox(&mut self.remove_field, "Remove this field");
        ui.add_enabled_ui(!self.remove_field, |ui| {
            ui.text_edit_multiline(&mut self.draft_value);
        });
        if ui
            .button(if batch {
                "Preview batch changes"
            } else {
                "Preview changes"
            })
            .clicked()
        {
            let value = if self.remove_field {
                None
            } else {
                Some(self.draft_value.clone())
            };
            self.prepare(
                vec![Change {
                    field: field.into(),
                    value,
                }],
                batch,
            );
        }
    }

    fn privacy(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        Self::heading(
            ui,
            "Privacy cleaner",
            "Inspect observed sensitive fields and remove selected tags from a new copy.",
        );
        let Some(report) = self.selected_report() else {
            ui.label("Inspect a file first.");
            return;
        };
        let candidates: Vec<_> = engine::privacy_candidates(report)
            .into_iter()
            .map(|field| {
                let value = report
                    .fields
                    .get(&field)
                    .map(ToString::to_string)
                    .unwrap_or_default();
                (field, value)
            })
            .collect();
        ui.label("Location, identity, camera and timestamp information can disclose private details. A clean scan does not prove anonymity.");
        if candidates.is_empty() {
            ui.label("No supported sensitive fields observed. Other private data may remain.");
        }
        ui.horizontal(|ui| {
            if ui.button("Select observed fields").clicked() {
                self.privacy = candidates.iter().map(|(field, _)| field.clone()).collect();
            }
            if ui.button("Clear selection").clicked() {
                self.privacy.clear();
            }
        });
        egui::ScrollArea::vertical()
            .max_height(350.0)
            .show(ui, |ui| {
                for (field, value) in &candidates {
                    let mut selected = self.privacy.contains(field);
                    if ui.checkbox(&mut selected, field).changed() {
                        if selected {
                            self.privacy.insert(field.clone());
                        } else {
                            self.privacy.remove(field);
                        }
                    }
                    ui.label(RichText::new(value).weak());
                }
            });
        if ui.button("Preview removal").clicked() {
            let changes = self
                .privacy
                .iter()
                .map(|field| Change {
                    field: field.clone(),
                    value: None,
                })
                .collect();
            self.prepare(changes, false);
        }
        if ui
            .button("Preview selected removals across inspected files")
            .clicked()
        {
            let changes = self
                .privacy
                .iter()
                .map(|field| Change {
                    field: field.clone(),
                    value: None,
                })
                .collect();
            self.prepare(changes, true);
        }
        self.export_selector(ui);
        if ui.button("Export privacy scan").clicked() {
            let format = self.export_format;
            let ext = format.extension();
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name(format!("privacy-scan.{ext}"))
                .add_filter("Report", &[ext])
                .save_file()
            {
                let Some(report) = self.selected_report().cloned() else {
                    return;
                };
                self.start(ctx, 1, move |cancel, _paused, sender, ctx| {
                    let result = export::encode_privacy(&report, format).and_then(|bytes| {
                        if cancel.load(Ordering::Relaxed) {
                            return Err("Cancelled".into());
                        }
                        engine::write_new(&path, &bytes)
                    });
                    let _ = sender.send(Event::Notice(match result {
                        Ok(()) => format!("Exported {}", path.display()),
                        Err(e) => format!("Export failed: {e}"),
                    }));
                    ctx.request_repaint();
                });
            }
        }
    }

    fn compare(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        Self::heading(
            ui,
            "Compare",
            "Compare inspected files, including missing and changed fields.",
        );
        let names: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.report.is_some())
            .map(|(i, e)| (i, e.path.display().to_string()))
            .collect();
        if names.len() < 2 {
            ui.label("Inspect two files to compare.");
            return;
        }
        if !names.iter().any(|(i, _)| *i == self.compare_a) {
            self.compare_a = names[0].0;
        }
        if !names.iter().any(|(i, _)| *i == self.compare_b) {
            self.compare_b = names[1].0;
        }
        for (label, selected) in [
            ("Before", &mut self.compare_a),
            ("After", &mut self.compare_b),
        ] {
            let name = names
                .iter()
                .find(|(i, _)| *i == *selected)
                .map(|(_, n)| n.as_str())
                .unwrap_or("");
            egui::ComboBox::from_id_salt(label)
                .selected_text(name)
                .show_ui(ui, |ui| {
                    for (index, name) in &names {
                        ui.selectable_value(selected, *index, name);
                    }
                });
        }
        let a = self.entries[self.compare_a]
            .report
            .as_ref()
            .expect("inspected");
        let b = self.entries[self.compare_b]
            .report
            .as_ref()
            .expect("inspected");
        let differences = engine::compare(a, b);
        let before = a.path.clone();
        let after = b.path.clone();
        ui.checkbox(
            &mut self.only_different,
            "Only changed, newly observed and no longer observed fields",
        );
        self.export_selector(ui);
        if ui.button("Export comparison").clicked() {
            self.export_comparison(before, after, differences.clone(), ctx);
        }
        egui::ScrollArea::both().show(ui, |ui| {
            egui::Grid::new("comparison")
                .striped(true)
                .num_columns(3)
                .show(ui, |ui| {
                    ui.strong("Field");
                    ui.strong("Before");
                    ui.strong("After");
                    ui.end_row();
                    for d in differences {
                        if self.only_different && d.before == d.after {
                            continue;
                        }
                        ui.label(d.field);
                        ui.label(
                            d.before
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| "Not observed".into()),
                        );
                        ui.label(
                            d.after
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| "Not observed".into()),
                        );
                        ui.end_row();
                    }
                });
        });
    }

    fn confirmation(&mut self, ctx: &egui::Context) {
        if self.pending.is_none() {
            return;
        }
        let mut confirmed = false;
        let mut dismissed = false;
        egui::Window::new("Confirm new copies").collapsible(false).resizable(true).show(ctx, |ui| {
            let pending = self.pending.as_ref().expect("pending");
            ui.label("Originals and existing output files will not be overwritten.");
            ui.label("An unsupported format or failed verification is reported per file; other files continue.");
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for (source, destination) in &pending.paths {
                    ui.strong(source.display().to_string());
                    ui.label(format!("New copy: {}", destination.display()));
                }
                ui.separator();
                if pending.naming {
                    ui.label("Create byte-for-byte copies with names derived from observed metadata. Original names remain unchanged.");
                } else {
                    for change in &pending.changes {
                        ui.label(format!("{} → {}", change.field, change.value.as_deref().unwrap_or("[remove]")));
                    }
                }
            });
            ui.horizontal(|ui| {
                confirmed = ui.button("Create verified copies").clicked();
                dismissed = ui.button("Cancel").clicked();
            });
        });
        if confirmed {
            self.run_pending(ctx);
        }
        if dismissed {
            self.pending = None;
        }
    }
}

fn await_next_file(cancel: &AtomicBool, paused: &AtomicBool) -> bool {
    while paused.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    !cancel.load(Ordering::Relaxed)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        if let Some(job) = &self.job {
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                job.cancel.store(true, Ordering::Relaxed);
                self.status =
                    "Cancelling work before exit. Close again when the operation ends.".into();
            }
        }
        if self.job.is_none() && self.pending.is_none() {
            let dropped = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect()
            });
            self.add_paths(dropped, ctx);
        }
        let busy = self.job.is_some() || self.pending.is_some();
        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.heading("MetaForge");
                ui.label(
                    RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                        .weak()
                        .small(),
                );
                ui.separator();
                if ui
                    .add_enabled(!busy, egui::Button::new("Open files…"))
                    .clicked()
                {
                    self.open(ctx);
                }
                if ui
                    .add_enabled(!busy, egui::Button::new("Clear workspace"))
                    .clicked()
                {
                    self.entries.clear();
                    self.selected = None;
                    self.retry_plan = None;
                    self.privacy.clear();
                    self.image_preview = None;
                    self.preview_error = None;
                    self.message("Workspace cleared.");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new("LOCAL ONLY").strong().small());
                });
            });
            ui.add_space(8.0);
        });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                if let Some(job) = &self.job {
                    let progress = job.complete as f32 / job.total.max(1) as f32;
                    ui.add(
                        egui::ProgressBar::new(progress)
                            .desired_width(100.0)
                            .show_percentage(),
                    );
                    if job.total > 1 {
                        let paused = job.paused.load(Ordering::Relaxed);
                        if ui
                            .button(if paused {
                                "Resume queue"
                            } else {
                                "Pause queue"
                            })
                            .on_hover_text("Pause between files; the current operation finishes.")
                            .clicked()
                        {
                            job.paused.store(!paused, Ordering::Relaxed);
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        job.cancel.store(true, Ordering::Relaxed);
                    }
                }
            });
        });
        egui::SidePanel::left("navigation")
            .resizable(false)
            .exact_width(158.0)
            .show(ctx, |ui| {
                ui.add_space(14.0);
                ui.label(RichText::new("WORKSPACE").weak().small());
                for page in [
                    Page::Overview,
                    Page::Inspector,
                    Page::Editor,
                    Page::Batch,
                    Page::Privacy,
                    Page::Compare,
                    Page::History,
                    Page::Settings,
                ] {
                    if ui
                        .selectable_label(self.page == page, page.label())
                        .clicked()
                    {
                        self.page = page;
                    }
                    ui.add_space(5.0);
                }
                ui.separator();
                ui.label(RichText::new("Local metadata toolkit").weak().small());
            });
        if matches!(self.page, Page::Inspector | Page::Editor | Page::Privacy) {
            egui::SidePanel::left("file-list")
                .default_width(230.0)
                .min_width(150.0)
                .show(ctx, |ui| self.file_list(ui));
        }
        if self.page == Page::Inspector {
            egui::SidePanel::right("preview")
                .default_width(245.0)
                .min_width(175.0)
                .show(ctx, |ui| {
                    ui.add_enabled_ui(!busy, |ui| self.preview_panel(ui, ctx));
                });
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_enabled_ui(!busy, |ui| match self.page {
                Page::Overview => {
                    Self::heading(ui, "Your metadata workspace", "Understand every file. Control every detail.");
                    ui.horizontal(|ui| {
                        ui.group(|ui| { ui.heading(self.entries.len().to_string()); ui.label("Files loaded"); });
                        ui.group(|ui| { ui.heading(self.entries.iter().filter(|e| e.report.is_some()).count().to_string()); ui.label("Inspected"); });
                        ui.group(|ui| { ui.heading(self.entries.iter().filter(|e| e.error.is_some()).count().to_string()); ui.label("Errors"); });
                    });
                    ui.add_space(14.0);
                    if ui.button("Open files").clicked() { self.open(ctx); }
                    ui.label("Drag files anywhere into this window. Embedded metadata requires ExifTool; media stream inspection uses ffprobe.");
                    ui.separator();
                    ui.heading("Recent activity");
                    for event in self.history.iter().rev().take(8) { ui.label(event); }
                }
                Page::Inspector => self.inspector(ui, ctx),
                Page::Editor => {
                    Self::heading(ui, "Editor", "Edit supported image, FLAC, MP3 and Office properties without altering the original.");
                    if self.selected_report().is_some() { self.edit_form(ui, false); }
                    else { ui.label("Inspect a file and select it in the file list."); }
                }
                Page::Batch => {
                    Self::heading(ui, "Batch tools", "Inspect, export or apply verified copy operations to matching files.");
                    ui.horizontal(|ui| {
                        ui.label("Filter by filename or format");
                        ui.text_edit_singleline(&mut self.batch_filter);
                        if ui.button("Clear").clicked() { self.batch_filter.clear(); }
                    });
                    let matched = self.entries.iter().filter(|e| self.batch_matches(e)).count();
                    ui.label(format!("{matched} of {} files match. Batch operations use this filter.", self.entries.len()));
                    ui.horizontal(|ui| {
                        if ui.button("Inspect matching").clicked() {
                            let indices = self.entries.iter().enumerate().filter(|(_, e)| self.batch_matches(e)).map(|(i, _)| i).collect();
                            self.inspect_indices(indices, ctx);
                        }
                        if ui.button("Retry errors / unfinished").clicked() {
                            let indices = self.entries.iter().enumerate().filter(|(_, e)| self.batch_matches(e) && (e.report.is_none() || e.error.is_some())).map(|(i, _)| i).collect();
                            self.inspect_indices(indices, ctx);
                        }
                        self.export_selector(ui);
                        if ui.button("Export matching").clicked() { self.export_reports(true, ctx); }
                    });
                    egui::ScrollArea::vertical().max_height(200.0).id_salt("batch-list").show(ui, |ui| {
                        for e in self.entries.iter().filter(|e| self.batch_matches(e)) {
                            let status = if e.error.is_some() { "Failed" } else if e.report.is_some() { "Inspected" } else { "Pending" };
                            ui.label(format!("{status} — {}", e.path.display()));
                            if let Some(error) = &e.error { ui.label(error); }
                        }
                    });
                    ui.separator();
                    if let Some(plan) = &self.retry_plan {
                        if !plan.paths.is_empty() && ui.button(format!("Retry {} failed / unfinished copy operations", plan.paths.len())).clicked() {
                            self.pending = Some(plan.clone());
                        }
                    }
                    self.edit_form(ui, true);
                    ui.separator();
                    ui.heading("Metadata-based naming");
                    ui.label("Copy files with names derived from a real observed text tag.");
                    egui::ComboBox::from_id_salt("naming-field")
                        .selected_text(naming::NAME_FIELDS[self.name_field])
                        .show_ui(ui, |ui| {
                            for (index, field) in naming::NAME_FIELDS.iter().enumerate() {
                                ui.selectable_value(&mut self.name_field, index, *field);
                            }
                        });
                    if ui.button("Preview named copies").clicked() { self.prepare_naming(); }
                }
                Page::Privacy => self.privacy(ui, ctx),
                Page::Compare => self.compare(ui, ctx),
                Page::History => {
                    Self::heading(ui, "History", if self.prefs.remember_history { "Local persistence enabled; up to 200 recent messages are stored." } else { "Current session only; persistent history is disabled." });
                    if ui.button("Clear history").clicked() { self.history.clear(); self.save_preferences(); }
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for event in self.history.iter().rev() { ui.label(event); ui.separator(); }
                    });
                }
                Page::Settings => {
                    Self::heading(ui, "Settings", "Appearance, local tools, and application information.");
                    ui.horizontal(|ui| {
                        for theme in ["light", "dark", "black", "system"] {
                            if ui.selectable_value(&mut self.theme, theme.to_owned(), theme).clicked() {
                                self.prefs.theme = self.theme.clone();
                                self.apply_theme(ctx);
                                self.save_preferences();
                            }
                        }
                    });
                    ui.separator();
                    ui.strong("Privacy and local history");
                    if ui.checkbox(&mut self.prefs.remember_history, "Remember operation messages locally (may include filenames and errors)").changed() {
                        self.save_preferences();
                    }
                    ui.label("Off by default. Disabling this option clears the saved history, but not the current session.");
                    if ui.button("Clear current and saved history").clicked() { self.history.clear(); self.save_preferences(); }
                    ui.separator();
                    ui.strong("Metadata tools");
                    for tool in ["exiftool", "ffprobe", "ffmpeg", "ffplay"] {
                        let value = tools::locate(tool).map(|p| p.display().to_string()).unwrap_or_else(|| "Not found".into());
                        ui.label(format!("{tool}: {value}"));
                    }
                    ui.label("Install trusted tools on PATH, or in the application's tools folder. No automatic downloads.");
                    ui.separator();
                    ui.label("Save policy: verified new copies only. Originals are retained as backups.");
                    ui.label(format!("Host requested language: {}. The initial interface is English.", self.lang));
                    ui.label("No accounts, telemetry, or cloud uploads. MIT license.");
                    ui.label(format!("MetaForge {}", env!("CARGO_PKG_VERSION")));
                    ui.hyperlink_to("Source code", "https://github.com/KBRDevUz/MetaForge");
                }
            });
        });
        self.confirmation(ctx);
        if self.job.is_none() && self.prefs_dirty {
            self.save_preferences();
        }
        if self.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}
