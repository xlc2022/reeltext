use super::*;
use crate::models::MODELS;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

pub(super) struct Preferences {
    draft: Settings,
    pub(super) ids: Vec<String>,
    tab: usize,
    download: usize,
    progress: Option<Arc<AtomicU64>>,
    remember: bool,
    forget: bool,
}

enum Action {
    Download,
    Benchmark(PathBuf),
    Test,
    Discover,
    Apply,
    Cancel,
}

fn field(ui: &mut egui::Ui, title: &str, value: &mut String, hint: &str) {
    ui.horizontal(|ui| {
        ui.add_sized([100., 24.], egui::Label::new(title));
        ui.add(
            egui::TextEdit::singleline(value)
                .hint_text(hint)
                .desired_width(395.),
        );
    });
}

impl Preferences {
    pub fn new(draft: Settings) -> Self {
        let remember = draft.key.is_empty();
        Self {
            draft,
            ids: Vec::new(),
            tab: 0,
            download: 2,
            progress: None,
            remember,
            forget: false,
        }
    }

    pub fn finished(&mut self, model: Option<String>) {
        self.progress = None;
        if let Some(path) = model {
            self.draft.whisper = path;
        }
    }

    fn transcription(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        let config = &mut self.draft;
        ui.strong("Multilingual Whisper model");
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut config.whisper)
                    .desired_width(390.)
                    .hint_text("Path to a local ggml model"),
            );
            if ui.button("Browse…").clicked() {
                if let Some(path) = FileDialog::new()
                    .add_filter("Whisper model", &["bin"])
                    .pick_file()
                {
                    config.whisper = path.display().to_string();
                }
            }
        });
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("catalog")
                .width(225.)
                .show_index(ui, &mut self.download, MODELS.len(), |i| {
                    let m = &MODELS[i];
                    format!("{}    ·    {} MB", m.name, m.bytes / 1_000_000)
                });
            if ui.button("Download & select").clicked() {
                *action = Some(Action::Download);
            }
        });
        ui.weak("Downloads from Hugging Face. Existing downloads are verified and reused.");
        ui.separator();
        ui.strong("Inference");
        let gpu = transcription::gpu_backend();
        ui.horizontal(|ui| {
            ui.label("Acceleration");
            for (id, name) in [
                ("auto", "Auto"),
                ("cpu", "CPU"),
                ("Vulkan", "Vulkan"),
                ("CUDA", "CUDA"),
                ("Metal", "Metal"),
            ] {
                let available = id == "auto" || id == "cpu" || Some(id) == gpu;
                ui.add_enabled_ui(available, |ui| {
                    ui.selectable_value(&mut config.device, id.into(), name)
                })
                .response
                .on_disabled_hover_text("Requires a build with this backend enabled");
            }
        });
        ui.horizontal(|ui| {
            ui.label("CPU threads");
            ui.add(egui::DragValue::new(&mut config.threads).range(0..=128));
            ui.weak("0 = auto");
            ui.add_enabled_ui(gpu.is_some() && config.device != "cpu", |ui| {
                ui.label("GPU device ID");
                ui.add(egui::DragValue::new(&mut config.gpu).range(0..=63));
            });
        });
        ui.weak(format!(
            "This build supports {}.",
            gpu.map_or("CPU".into(), |name| format!("CPU and {name}"))
        ));
        ui.separator();
        if ui.button("Benchmark a file…").clicked() {
            if let Some(path) = FileDialog::new().pick_file() {
                *action = Some(Action::Benchmark(path));
            }
        }
        ui.weak("Measures local recognition on the first 30 seconds. Choose a clip with speech.");
    }

    fn translation(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        let config = &mut self.draft;
        ui.strong("OpenAI-compatible Chat Completions");
        let old = config.base.clone();
        field(ui, "Base URL", &mut config.base, "http://127.0.0.1:8080/v1");
        if config.base != old {
            self.ids.clear();
            config.key.clear();
            config.use_env_key = false;
            config.allow_http = false;
            self.forget = false;
        }
        field(
            ui,
            "Model ID",
            &mut config.model,
            "Enter the model name served by this endpoint",
        );
        ui.horizontal(|ui| {
            if ui.button("List models").clicked() {
                *action = Some(Action::Discover);
            }
            if !self.ids.is_empty() {
                egui::ComboBox::from_id_salt("model-ids")
                    .width(300.)
                    .selected_text("Choose a model…")
                    .show_ui(ui, |ui| {
                        for id in &self.ids {
                            ui.selectable_value(&mut config.model, id.clone(), id);
                        }
                    });
            } else {
                ui.weak("Optional for servers with a models endpoint.");
            }
        });
        let saved = config.has_saved_key();
        let hint = if saved {
            "Saved in credential manager"
        } else if config.use_env_key {
            "From environment"
        } else {
            "Optional for keyless servers"
        };
        ui.horizontal(|ui| {
            ui.add_sized([100., 24.], egui::Label::new("API key"));
            if ui
                .add(
                    egui::TextEdit::singleline(&mut config.key)
                        .id_salt(("token", &config.base))
                        .password(true)
                        .desired_width(395.)
                        .hint_text(hint),
                )
                .changed()
            {
                self.forget = false;
            }
        });
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!config.key.is_empty(), |ui| {
                ui.checkbox(
                    &mut self.remember,
                    "Remember new key in OS credential manager",
                );
            });
            if saved || config.use_env_key {
                if ui.checkbox(&mut self.forget, "Forget key").changed() && self.forget {
                    config.key.clear();
                }
            }
        });
        if !self.remember && !config.key.is_empty() {
            ui.weak("This key will be used for this session only.");
        }
        ui.horizontal(|ui| {
            ui.strong("Translation instructions");
            if ui.small_button("Reset").clicked() {
                config.prompt = settings::PROMPT.into();
            }
        });
        ui.add(
            egui::TextEdit::multiline(&mut config.prompt)
                .desired_width(f32::INFINITY)
                .desired_rows(3),
        );
        ui.collapsing("Certificate and transport", |ui| {
            ui.horizontal(|ui| {
                ui.label("CA certificate");
                ui.text_edit_singleline(&mut config.ca);
                if ui.button("Browse…").clicked() {
                    if let Some(p) = FileDialog::new().pick_file() {
                        config.ca = p.display().to_string();
                    }
                }
            });
            ui.checkbox(
                &mut config.allow_http,
                "Allow remote HTTP (exposes key and dialogue in transit)",
            );
        });
        ui.horizontal(|ui| {
            if ui.button("Test connection").clicked() {
                *action = Some(Action::Test);
            }
            ui.weak("Sends a sample greeting with these instructions.");
        });
    }

    fn export(&mut self, ui: &mut egui::Ui) {
        let cfg = &mut self.draft.export;
        ui.strong("Default destination");
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut cfg.directory)
                    .desired_width(390.)
                    .hint_text("Beside the input video"),
            );
            if ui.button("Browse…").clicked() {
                if let Some(path) = FileDialog::new().pick_folder() {
                    cfg.directory = path.display().to_string();
                }
            }
        });
        ui.horizontal(|ui| {
            ui.radio_value(&mut cfg.burn, false, "Selectable English track");
            ui.radio_value(&mut cfg.burn, true, "Burn into video");
        });
        ui.separator();
        ui.strong("Burn-in appearance");
        ui.weak("For selectable tracks, the video player controls the appearance.");
        field(ui, "Font family", &mut cfg.font, "Arial");
        ui.horizontal(|ui| {
            ui.label("Size");
            ui.add(egui::DragValue::new(&mut cfg.size).range(6..=100));
            ui.label("Text color");
            ui.color_edit_button_srgb(&mut cfg.color);
            ui.label("Outline");
            ui.add(egui::DragValue::new(&mut cfg.outline).range(0..=10));
        });
        ui.horizontal(|ui| {
            ui.label("Encoder");
            ui.selectable_value(&mut cfg.encoder, "libx264".into(), "H.264");
            ui.selectable_value(&mut cfg.encoder, "libx265".into(), "H.265");
        });
        ui.add(egui::Slider::new(&mut cfg.quality, 0..=51).text("CRF"));
        ui.weak("Lower CRF means higher quality and larger files. Requires the selected FFmpeg encoder.");
    }

    fn show(&mut self, ctx: &egui::Context, busy: bool, status: &str) -> Option<Action> {
        let mut action = None;
        egui::Modal::new("settings".into()).show(ctx, |ui| {
            ui.set_width(570.);
            ui.heading("Settings");
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal(|ui| {
                    for (i, name) in ["Transcription", "Translation", "Export"]
                        .iter()
                        .enumerate()
                    {
                        ui.selectable_value(&mut self.tab, i, *name);
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt(self.tab)
                    .max_height((ctx.screen_rect().height() - 226.).clamp(200., 405.))
                    .show(ui, |ui| match self.tab {
                        0 => self.transcription(ui, &mut action),
                        1 => self.translation(ui, &mut action),
                        _ => self.export(ui),
                    });
            });
            ui.separator();
            if let Some(progress) = &self.progress {
                let fraction =
                    progress.load(Ordering::Relaxed) as f32 / MODELS[self.download].bytes as f32;
                ui.add(egui::ProgressBar::new(fraction).show_percentage());
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
            ui.horizontal_wrapped(|ui| {
                if busy {
                    ui.spinner();
                }
                ui.label(status);
            });
            ui.add_enabled_ui(!busy, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new("Save settings").fill(Color32::from_rgb(20, 110, 99)),
                        )
                        .clicked()
                    {
                        action = Some(Action::Apply);
                    }
                    if ui.button("Cancel").clicked() {
                        action = Some(Action::Cancel);
                    }
                });
            });
        });
        action
    }
}

impl Studio {
    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        let Some(prefs) = self.preferences.as_mut() else {
            return;
        };
        let Some(action) = prefs.show(ctx, self.task.is_some(), &self.status) else {
            return;
        };
        let mut draft = prefs.draft.clone();
        if prefs.forget {
            draft.use_env_key = false;
            draft.key.clear();
            if !matches!(action, Action::Apply) {
                draft.stored_for.clear();
            }
        }
        match action {
            Action::Cancel => {
                self.preferences = None;
                self.status.clear();
            }
            Action::Apply => {
                let (remember, forget) = (prefs.remember, prefs.forget);
                self.start(ctx, "Saving settings…", move || {
                    Ok(Done::Configured(Box::new(draft.save(remember, forget)?)))
                });
            }
            Action::Discover => {
                self.start(ctx, "Requesting available models…", move || {
                    Ok(Done::ModelList(Translator::models(&draft)?))
                });
            }
            Action::Test => {
                self.start(ctx, "Testing translation…", move || {
                    let response = Translator::new(&draft)?.translate(&["こんにちは".into()])?;
                    ensure!(
                        response.as_array().is_some_and(|lines| lines.len() == 1
                            && lines[0].as_str().is_some_and(|s| !s.trim().is_empty())),
                        "The server responded but the model did not return one translated line"
                    );
                    Ok(Done::Report(
                        "Connected. The model returned a valid subtitle response.".into(),
                    ))
                });
            }
            Action::Download => {
                let model = &MODELS[prefs.download];
                let progress = Arc::new(AtomicU64::new(0));
                prefs.progress = Some(progress.clone());
                self.start(ctx, "Downloading and verifying model…", move || {
                    Ok(Done::Downloaded(model.download(&progress)?))
                });
            }
            Action::Benchmark(path) => {
                self.start(ctx, "Running local benchmark…", move || {
                    Ok(Done::Report(Transcriber::new(&draft)?.benchmark(&path)?))
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_tabs_show_controls_and_mask_the_key() {
        let ctx = egui::Context::default();
        let mut prefs = Preferences::new(Settings {
            key: "secret123".into(),
            ..Default::default()
        });
        for (tab, expected) in ["Download & select", "Test connection", "Burn-in appearance"]
            .into_iter()
            .enumerate()
        {
            prefs.tab = tab;
            let mut labels = vec![];
            for _ in 0..3 {
                let frame = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1080., 720.),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        prefs.show(ctx, false, "");
                    },
                );
                labels.clear();
                for s in frame.shapes {
                    if let egui::Shape::Text(text) = s.shape {
                        labels.push(text.galley.text().to_owned());
                    }
                }
            }
            assert!(labels.iter().any(|s| s == expected), "{labels:?}");
            assert!(!labels.iter().any(|s| s.contains("secret123")));
        }
    }
}
