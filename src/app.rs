use crate::compiler;
use eframe::egui;
use std::path::PathBuf;

#[derive(PartialEq, Default)]
enum Tab {
    #[default]
    Compiler,
    SdccManager,
    Settings,
}

enum CompileState {
    Idle,
    Success {
        hex_path: PathBuf,
        warnings: String,
        copied: bool,
    },
    Error(String),
}

pub struct C2HexApp {
    active_tab: Tab,
    dark_mode: bool,
    clean_intermediates: bool,
    selected_file: Option<PathBuf>,
    output_dir: Option<PathBuf>,
    compile_state: CompileState,
    sdcc_status: String,
    sdcc_available: bool,
}

impl Default for C2HexApp {
    fn default() -> Self {
        let (sdcc_available, sdcc_status) = match compiler::find_sdcc() {
            Some(bins) => (true, bins.source_label),
            None => (false, "SDCC Not Installed".to_string()),
        };

        Self {
            active_tab: Tab::Compiler,
            dark_mode: false,
            clean_intermediates: true,
            selected_file: None,
            output_dir: None,
            compile_state: CompileState::Idle,
            sdcc_status,
            sdcc_available,
        }
    }
}

impl eframe::App for C2HexApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.handle_dropped_files(ui);

        egui::Panel::top("top_nav").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading("C2Hex");
                ui.separator();
                ui.selectable_value(&mut self.active_tab, Tab::Compiler, "Compiler");
                ui.selectable_value(&mut self.active_tab, Tab::SdccManager, "SDCC Manager");
                ui.selectable_value(&mut self.active_tab, Tab::Settings, "Settings");
            });
            ui.add_space(4.0);
        });

        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let color = if self.sdcc_available {
                    egui::Color32::from_rgb(0, 150, 70)
                } else {
                    egui::Color32::from_rgb(200, 110, 0)
                };
                ui.label(egui::RichText::new(&self.sdcc_status).color(color).strong());
            });
            ui.add_space(2.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(6.0);
            match self.active_tab {
                Tab::Compiler => self.ui_compiler(ui),
                Tab::SdccManager => self.ui_sdcc_manager(ui),
                Tab::Settings => self.ui_settings(ui),
            }
        });
    }
}

impl C2HexApp {
    fn handle_dropped_files(&mut self, ui: &egui::Ui) {
        let dropped = ui.ctx().input(|i| i.raw.dropped_files.clone());
        if let Some(file) = dropped.first() {
            self.set_source_file(file.path().to_path_buf());
        }
    }

    fn set_source_file(&mut self, path: PathBuf) {
        let is_c = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("c"))
            .unwrap_or(false);

        if is_c {
            if self.output_dir.is_none() {
                self.output_dir = path.parent().map(|p| p.to_path_buf());
            }
            self.selected_file = Some(path);
            self.compile_state = CompileState::Idle;
        } else {
            self.compile_state = CompileState::Error("Please drop a valid .c file.".to_string());
        }
    }

    fn reset(&mut self) {
        self.selected_file = None;
        self.output_dir = None;
        self.compile_state = CompileState::Idle;
    }

    fn ui_compiler(&mut self, ui: &mut egui::Ui) {
        ui.heading("Convert 8051 C to HEX");
        ui.label("Drop a .c file below or browse to select one.");
        ui.add_space(8.0);

        let is_hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());

        ui.group(|ui| {
            let width = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(width, 68.0),
                egui::Layout::centered_and_justified(egui::Direction::TopDown),
                |ui| {
                    let msg = if is_hovering {
                        egui::RichText::new("Release to load .c file")
                            .strong()
                            .color(egui::Color32::from_rgb(0, 150, 70))
                    } else if let Some(path) = &self.selected_file {
                        let name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file.c");
                        egui::RichText::new(format!("Loaded: {name}")).strong()
                    } else {
                        egui::RichText::new("Drag & Drop .c file here")
                    };
                    ui.label(msg);
                },
            );
        });

        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Source:").strong());
            let file_text = self
                .selected_file
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "None selected".to_string());
            ui.label(egui::RichText::new(file_text).monospace());
            if ui.button("Browse .c").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("C Source File", &["c"])
                    .pick_file()
                {
                    self.set_source_file(path);
                }
            }
        });

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Output:").strong());
            let out_text = self
                .output_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "Same as source file".to_string());
            ui.label(egui::RichText::new(out_text).monospace());
            if ui.button("Change").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.output_dir = Some(dir);
                }
            }
        });

        ui.add_space(10.0);

        ui.horizontal(|ui| {
            let reset_w = 80.0;
            let spacing = ui.spacing().item_spacing.x;
            let compile_w = (ui.available_width() - reset_w - spacing).max(120.0);

            let can_compile = self.selected_file.is_some();
            let compile_btn = egui::Button::new(
                egui::RichText::new("COMPILE TO HEX").strong().size(14.0),
            )
            .min_size(egui::vec2(compile_w, 34.0));

            if ui.add_enabled(can_compile, compile_btn).clicked() {
                if let Some(c_file) = self.selected_file.clone() {
                    let out_dir = self
                        .output_dir
                        .clone()
                        .or_else(|| c_file.parent().map(|p| p.to_path_buf()))
                        .unwrap_or_else(|| PathBuf::from("."));

                    match compiler::compile_c_to_hex(&c_file, &out_dir, self.clean_intermediates) {
                        Ok(res) => {
                            ui.ctx().copy_text(res.hex_path.display().to_string());
                            self.compile_state = CompileState::Success {
                                hex_path: res.hex_path,
                                warnings: res.warnings,
                                copied: true,
                            };
                        }
                        Err(err) => {
                            self.compile_state = CompileState::Error(err);
                        }
                    }
                }
            }

            let can_reset = self.selected_file.is_some()
                || self.output_dir.is_some()
                || !matches!(self.compile_state, CompileState::Idle);
            let reset_btn = egui::Button::new("Reset").min_size(egui::vec2(reset_w, 34.0));

            if ui.add_enabled(can_reset, reset_btn).clicked() {
                self.reset();
            }
        });

        ui.add_space(10.0);

        match &mut self.compile_state {
            CompileState::Idle => {}
            CompileState::Success {
                hex_path,
                warnings,
                copied,
            } => {
                ui.group(|ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        egui::RichText::new("HEX generated successfully (path copied to clipboard)")
                            .color(egui::Color32::from_rgb(0, 150, 70))
                            .strong(),
                    );
                    ui.label(egui::RichText::new(hex_path.display().to_string()).monospace());
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let copy_label = if *copied { "Copied!" } else { "Copy HEX Path" };
                        if ui.button(copy_label).clicked() {
                            ui.ctx().copy_text(hex_path.display().to_string());
                            *copied = true;
                        }
                        if ui.button("Open Output Folder").clicked() {
                            if let Some(parent) = hex_path.parent() {
                                compiler::open_folder(parent);
                            }
                        }
                    });
                    if !warnings.is_empty() {
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(warnings.as_str()).small().monospace());
                    }
                });
            }
            CompileState::Error(err) => {
                ui.group(|ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        egui::RichText::new("Compilation Failed")
                            .color(egui::Color32::from_rgb(200, 40, 40))
                            .strong(),
                    );
                    egui::ScrollArea::vertical().max_height(80.0).show(ui, |ui| {
                        ui.label(egui::RichText::new(err.as_str()).monospace());
                    });
                });
            }
        }
    }

    fn ui_sdcc_manager(&mut self, ui: &mut egui::Ui) {
        ui.heading("SDCC Manager (User-Level)");
        ui.label("Isolated path: %LOCALAPPDATA%\\C2Hex\\toolchain\\sdcc");
        ui.add_space(12.0);

        ui.horizontal(|ui| {
            let _ = ui.button("Install SDCC");
            let _ = ui.button("Verify / Repair");
            let _ = ui.button("Uninstall SDCC");
        });
    }

    fn ui_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Settings");
        ui.add_space(12.0);

        if ui.checkbox(&mut self.dark_mode, "Dark Mode").changed() {
            if self.dark_mode {
                ui.ctx().set_visuals(egui::Visuals::dark());
            } else {
                ui.ctx().set_visuals(egui::Visuals::light());
            }
        }

        ui.add_space(6.0);
        ui.checkbox(
            &mut self.clean_intermediates,
            "Auto-clean intermediate files (.asm, .lst, .rel, .ihx, etc.)",
        );
    }
}