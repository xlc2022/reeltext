mod preferences;
use super::*;
use eframe::egui::{self, Color32, RichText};
use preferences::Preferences;
use rfd::FileDialog;
use std::{path::PathBuf, sync::mpsc, thread};

#[derive(Default)]
struct Draft {
    times: Vec<String>,
    original: Vec<String>,
    english: Vec<String>,
}
enum Done {
    Configured(Box<Settings>),
    Downloaded(String),
    ModelList(Vec<String>),
    Report(String),
    Ready(Draft, bool),
    Saved(PathBuf),
    Exported(PathBuf),
}
#[derive(Default)]
struct Studio {
    config: Settings,
    preferences: Option<Preferences>,
    input: Option<PathBuf>,
    source: Option<PathBuf>,
    lang: usize,
    draft: Draft,
    search: String,
    burn: bool,
    dirty: bool,
    status: String,
    task: Option<mpsc::Receiver<Result<Done>>>,
}

pub fn run() -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1080., 720.])
            .with_min_inner_size([800., 520.]),
        ..Default::default()
    };
    eframe::run_native(
        "Reeltext",
        options,
        Box::new(|cc| {
            let ctx = &cc.egui_ctx;
            ctx.set_visuals(egui::Visuals::dark());
            ctx.style_mut(|s| {
                s.spacing.item_spacing = egui::vec2(10., 9.);
                s.spacing.button_padding = egui::vec2(12., 7.);
                s.visuals.panel_fill = Color32::from_rgb(22, 26, 34);
                s.visuals.selection.bg_fill = Color32::from_rgb(28, 110, 106);
            });
            let paths = [
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                "C:/Windows/Fonts/msyh.ttc",
                "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
            ];
            if let Some(bytes) = env::var_os("REELTEXT_FONT")
                .map(PathBuf::from)
                .into_iter()
                .chain(paths.map(PathBuf::from))
                .find_map(|p| fs::read(p).ok())
            {
                let mut fonts = egui::FontDefinitions::default();
                fonts
                    .font_data
                    .insert("cjk".into(), egui::FontData::from_owned(bytes).into());
                fonts
                    .families
                    .get_mut(&egui::FontFamily::Proportional)
                    .unwrap()
                    .push("cjk".into());
                ctx.set_fonts(fonts);
            }
            let mut studio = Studio::default();
            match Settings::load() {
                Ok(cfg) => {
                    studio.burn = cfg.export.burn;
                    studio.config = cfg;
                }
                Err(e) => studio.status = format!("Cannot load settings. {e:#}"),
            }
            Ok(Box::new(studio))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}

fn generate(config: Settings, input: PathBuf, source: Option<PathBuf>, lang: &str) -> Result<Done> {
    let host = Translator::new(&config)?;
    let s = match source {
        Some(path) => fs::read_to_string(path)?,
        None => Transcriber::new(&config)?.transcribe(&input, lang)?,
    };
    let (times, original) = parse(&s)?;
    let (_, english) = parse(&subtitles(&s, |lines| host.translate(lines))?)?;
    Ok(Done::Ready(
        Draft {
            times,
            original,
            english,
        },
        true,
    ))
}

fn discard() -> bool {
    rfd::MessageDialog::new()
        .set_title("Reeltext")
        .set_description("Discard unsaved subtitle edits?")
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}

impl Studio {
    fn start(
        &mut self,
        ctx: &egui::Context,
        label: &str,
        job: impl FnOnce() -> Result<Done> + Send + 'static,
    ) {
        let (send, recv) = mpsc::channel();
        self.task = Some(recv);
        self.status = label.into();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = send.send(job());
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) {
        let Some(rx) = &self.task else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(anyhow::anyhow!("Worker stopped")),
        };
        self.task = None;
        if let Some(p) = self.preferences.as_mut() {
            p.finished(None);
        }
        self.status = match result {
            Ok(Done::Configured(config)) => {
                self.config = *config;
                self.burn = self.config.export.burn;
                self.preferences = None;
                "Settings saved.".into()
            }
            Ok(Done::ModelList(ids)) => {
                if let Some(p) = self.preferences.as_mut() {
                    p.ids = ids;
                }
                "Select a chat model or enter its ID.".into()
            }
            Ok(Done::Downloaded(path)) => {
                if let Some(p) = self.preferences.as_mut() {
                    p.finished(Some(path));
                }
                "Verified model selected. Save settings to keep this choice.".into()
            }
            Ok(Done::Report(message)) => message,
            Ok(Done::Ready(draft, dirty)) => {
                self.draft = draft;
                self.search.clear();
                self.dirty = dirty;
                "Review the English lines before exporting.".into()
            }
            Ok(Done::Saved(path)) => {
                self.dirty = false;
                format!("Saved {}", path.display())
            }
            Ok(Done::Exported(path)) => format!("Exported {}", path.display()),
            Err(e) => format!("{e:#}"),
        }
    }

    fn choose(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("Reeltext");
            if ui.button("Settings…").clicked() {
                self.status.clear();
                self.preferences = Some(Preferences::new(self.config.clone()));
            }
            ui.separator();
            if ui.button("Choose video…").clicked() {
                if let Some(path) = FileDialog::new().pick_file() {
                    if !self.dirty || discard() {
                        *self = Self {
                            config: self.config.clone(),
                            burn: self.config.export.burn,
                            input: Some(path),
                            ..Default::default()
                        };
                    }
                }
            }
            if let Some(path) = &self.input {
                ui.strong(path.file_name().unwrap_or_default().to_string_lossy())
                    .on_hover_text(path.display().to_string());
            }
        });
        let Some(input) = self.input.clone() else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("language").show_index(ui, &mut self.lang, 3, |i| {
                ["Auto detect", "Japanese", "Chinese"][i]
            });
            if ui.button("Source SRT…").clicked() {
                if let Some(p) = FileDialog::new()
                    .add_filter("Subtitles", &["srt"])
                    .pick_file()
                {
                    self.source = Some(p);
                }
            }
            if let Some(path) = &self.source {
                if ui
                    .button(format!(
                        "{} ×",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    ))
                    .clicked()
                {
                    self.source = None;
                }
            }
            if ui.button("Translate to English").clicked() && (!self.dirty || discard()) {
                let lang = ["auto", "ja", "zh"][self.lang];
                let source = self.source.clone();
                let config = self.config.clone();
                self.start(ui.ctx(), "Preparing English subtitles…", move || {
                    generate(config, input, source, lang)
                });
            } else if ui.button("Open English draft…").clicked() {
                if let Some(path) = FileDialog::new()
                    .add_filter("Subtitles", &["srt"])
                    .pick_file()
                {
                    if !self.dirty || discard() {
                        let source = self.source.clone();
                        self.start(ui.ctx(), "Opening draft…", move || {
                            let (times, english) = parse(&fs::read_to_string(path)?)?;
                            let original = if let Some(p) = source {
                                let (t, lines) = parse(&fs::read_to_string(p)?)?;
                                ensure!(
                                    t == times,
                                    "Source timing differs. Clear the source SRT and reopen."
                                );
                                lines
                            } else {
                                vec![String::new(); times.len()]
                            };
                            Ok(Done::Ready(
                                Draft {
                                    times,
                                    english,
                                    original,
                                },
                                false,
                            ))
                        });
                    }
                }
            }
        });
    }

    fn output(&mut self, ui: &mut egui::Ui) {
        if self.draft.times.is_empty() {
            return;
        }
        let input = self.input.clone().unwrap();
        ui.horizontal_wrapped(|ui| {
            let save = ui.button("Save draft as…").clicked();
            ui.separator();
            ui.radio_value(&mut self.burn, false, "Selectable English track");
            ui.radio_value(&mut self.burn, true, "Burn into video");
            let export = ui
                .add(
                    egui::Button::new(RichText::new("Export MKV…").strong())
                        .fill(Color32::from_rgb(20, 110, 99)),
                )
                .clicked();
            if save || export {
                let ext = if save { "srt" } else { "mkv" };
                let default = input.with_extension(format!("en.{ext}"));
                let srt = match video::render(&self.draft.times, &self.draft.english) {
                    Ok(s) => s,
                    Err(e) => {
                        self.status = e.to_string();
                        return;
                    }
                };
                let options = self.config.export.clone();
                let folder = if options.directory.is_empty() {
                    input.parent().unwrap()
                } else {
                    Path::new(&options.directory)
                };
                let dialog = FileDialog::new()
                    .set_directory(folder)
                    .set_file_name(default.file_name().unwrap().to_string_lossy())
                    .add_filter(ext, &[ext]);
                if let Some(mut out) = dialog.save_file() {
                    if out.extension().is_none() {
                        out.set_extension(ext);
                    }
                    if !out.extension().is_some_and(|x| x.eq_ignore_ascii_case(ext)) {
                        self.status = format!("Choose a .{ext} filename");
                        return;
                    }
                    let burn = self.burn;
                    self.start(
                        ui.ctx(),
                        if save {
                            "Saving…"
                        } else {
                            "Exporting video…"
                        },
                        move || {
                            if save {
                                video::save(&out, &srt)?;
                                Ok(Done::Saved(out))
                            } else {
                                video::export(&input, &out, &srt, burn, &options)?;
                                Ok(Done::Exported(out))
                            }
                        },
                    );
                }
            }
        });
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        if self.draft.times.is_empty() {
            ui.add_space(80.);
            ui.vertical_centered(|ui| {
                ui.heading("English subtitles for your video");
                ui.label("Choose a video, then translate its audio or load a subtitle file.");
                ui.weak("Review each line here before exporting a new copy.");
            });
            return;
        }
        let d = &mut self.draft;
        ui.horizontal(|ui| {
            ui.heading("Review");
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Find dialogue"));
            if ui.button("Clear").clicked() {
                self.search.clear();
            }
            if self.dirty {
                ui.weak("Unsaved draft");
            }
        });
        let q = self.search.to_lowercase();
        let rows: Vec<_> = (0..d.times.len())
            .filter(|&i| {
                q.is_empty()
                    || ui.memory(|m| m.has_focus(egui::Id::new(("cue", i))))
                    || d.original[i].to_lowercase().contains(&q)
                    || d.english[i].to_lowercase().contains(&q)
            })
            .collect();
        let width = (ui.available_width() - 190.) / 2.;
        ui.horizontal(|ui| {
            ui.add_sized(
                [135., 20.],
                egui::Label::new(format!("{} cues", rows.len())),
            );
            ui.add_sized([width, 20.], egui::Label::new("Original dialogue"));
            ui.strong("English translation");
        });
        egui::ScrollArea::vertical().show_rows(ui, 84., rows.len(), |ui, range| {
            for &i in &rows[range] {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        ui.allocate_ui(egui::vec2(135., 84.), |ui| {
                            ui.strong(format!("#{}", i + 1));
                            ui.monospace(d.times[i].replace(" --> ", "\n"));
                        });
                        ui.add_sized([width, 80.], egui::Label::new(&d.original[i]).truncate())
                            .on_hover_text(&d.original[i]);
                        let response = ui.add_sized(
                            [width, 80.],
                            egui::TextEdit::multiline(&mut d.english[i])
                                .id(egui::Id::new(("cue", i)))
                                .desired_rows(3),
                        );
                        self.dirty |= response.changed();
                    });
                });
            }
        });
    }
}

impl eframe::App for Studio {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        if ctx.input(|i| i.viewport().close_requested())
            && (self.dirty || self.task.is_some())
            && !discard()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        egui::TopBottomPanel::top("input").show(ctx, |ui| {
            ui.add_enabled_ui(self.task.is_none(), |ui| self.choose(ui));
        });
        egui::TopBottomPanel::bottom("export").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if self.task.is_some() {
                    ui.spinner();
                }
                ui.label(&self.status);
            });
            ui.add_enabled_ui(self.task.is_none(), |ui| self.output(ui));
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_enabled_ui(self.task.is_none(), |ui| self.editor(ui));
        });
        self.settings_window(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_filtered_cue() {
        let ctx = egui::Context::default();
        let mut studio = Studio {
            search: "second".into(),
            draft: Draft {
                times: vec![
                    "00:00:00,000 --> 00:00:01,000".into(),
                    "00:00:01,000 --> 00:00:02,000".into(),
                ],
                original: vec!["一".into(), "二".into()],
                english: vec!["First".into(), "Second".into()],
            },
            ..Default::default()
        };
        let mut frame = |events| {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| studio.editor(ui));
                },
            );
        };
        frame(vec![]);
        ctx.memory_mut(|m| m.request_focus(egui::Id::new(("cue", 1usize))));
        frame(vec![egui::Event::Text("!".into())]);
        assert!(studio.dirty);
        assert_eq!(studio.draft.english[0], "First");
        assert!(studio.draft.english[1].contains('!'));
    }
}
