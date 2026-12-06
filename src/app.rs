use crate::compiler;
use crate::config::{AppConfig, SyntaxMode};
use crate::toolchain::{self, ManagerEvent, ToolchainStatus};
use eframe::egui;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;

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
    syntax_mode: SyntaxMode,
    selected_file: Option<PathBuf>,
    output_dir: Option<PathBuf>,
    compile_state: CompileState,
    sdcc_status: String,
    sdcc_available: bool,
    toolchain_status: ToolchainStatus,
    manager_busy: bool,
    manager_msg: Option<(bool, String)>,
    manager_rx: Option<Receiver<ManagerEvent>>,
}

impl C2HexApp {
    pub fn from_config(cfg: AppConfig) -> Self {
        let (sdcc_available, sdcc_status) = match compiler::find_sdcc() {
            Some(bins) => (true, bins.source_label),
            None => (false, "SDCC Not Installed".to_string()),
        };

        Self {
            active_tab: Tab::Compiler,
            dark_mode: cfg.dark_mode,
            clean_intermediates: cfg.clean_intermediates,
            syntax_mode: cfg.syntax_mode,
            selected_file: None,
            output_dir: cfg.last_output_dir,
            compile_state: CompileState::Idle,
            sdcc_status,
            sdcc_available,
            toolchain_status: toolchain::inspect_status(),
            manager_busy: false,
            manager_msg: None,
            manager_rx: None,
        }
    }

    fn save_config(&self) {
        AppConfig {
            dark_mode: self.dark_mode,
            clean_intermediates: self.clean_intermediates,
            last_output_dir: self.output_dir.clone(),
            syntax_mode: self.syntax_mode,
        }
        .save();
    }

    fn refresh_toolchain_state(&mut self) {
        self.toolchain_status = toolchain::inspect_status();
        match compiler::find_sdcc() {
            Some(bins) => {
                self.sdcc_available = true;
                self.sdcc_status = bins.source_label;
            }
            None => {
                self.sdcc_available = false;
                self.sdcc_status = "SDCC Not Installed".to_string();
            }
        }
    }

    fn poll_manager(&mut self, ui: &egui::Ui) {
        let mut finished = false;
        if let Some(rx) = &self.manager_rx {
            while let Ok(event) = rx.try_recv() {
                match event {
                    ManagerEvent::Progress(msg) => {
                        self.manager_msg = Some((true, msg));
                    }
                    ManagerEvent::Finished(result) => {
                        finished = true;
                        self.manager_busy = false;
                        match result {
                            Ok(msg) => self.manager_msg = Some((true, msg)),
                            Err(err) => self.manager_msg = Some((false, err)),
                        }
                    }
                }
            }
        }

        if finished {
            self.manager_rx = None;
            self.refresh_toolchain_state();
        } else if self.manager_busy {
            ui.ctx().request_repaint();
        }
    }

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
        self.save_config();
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
                    self.save_config();
                }
            }
        });

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Syntax:").strong());
            let prev_mode = self.syntax_mode;
            egui::ComboBox::from_id_salt("syntax_mode")
                .selected_text(self.syntax_mode.label())
                .width(100.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.syntax_mode, SyntaxMode::Sdcc, "SDCC");
                    ui.selectable_value(&mut self.syntax_mode, SyntaxMode::Keil, "Keil");
                });
            if self.syntax_mode != prev_mode {
                self.save_config();
            }
            if self.syntax_mode == SyntaxMode::Keil {
                ui.label(
                    egui::RichText::new("(Auto-translates Keil C51 syntax for SDCC, experimental)")
                        .small()
                        .weak(),
                );
            }
        });

        ui.add_space(10.0);

        ui.horizontal(|ui| {
            let reset_w = 80.0;
            let spacing = ui.spacing().item_spacing.x;
            let compile_w = (ui.available_width() - reset_w - spacing).max(120.0);

            let can_compile = self.selected_file.is_some();
            let compile_btn =
                egui::Button::new(egui::RichText::new("COMPILE TO HEX").strong().size(14.0))
                    .min_size(egui::vec2(compile_w, 34.0));

            if ui.add_enabled(can_compile, compile_btn).clicked() {
                if let Some(c_file) = self.selected_file.clone() {
                    let out_dir = self
                        .output_dir
                        .clone()
                        .or_else(|| c_file.parent().map(|p| p.to_path_buf()))
                        .unwrap_or_else(|| PathBuf::from("."));

                    match compiler::compile_c_to_hex(
                        &c_file,
                        &out_dir,
                        self.clean_intermediates,
                        self.syntax_mode,
                    ) {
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
                        egui::RichText::new(
                            "HEX generated successfully (path copied to clipboard)",
                        )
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
                    egui::ScrollArea::vertical()
                        .max_height(80.0)
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(err.as_str()).monospace());
                        });
                });
            }
        }
    }

    fn ui_sdcc_manager(&mut self, ui: &mut egui::Ui) {
        ui.heading("SDCC Manager (User-Level Only)");
        ui.label("Manages an isolated SDCC copy inside %LOCALAPPDATA%\\C2Hex without admin rights or touching external installs.");
        ui.add_space(8.0);

        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Isolated Toolchain:").strong());
                if self.toolchain_status.isolated_installed {
                    ui.label(
                        egui::RichText::new("Installed & Verified")
                            .color(egui::Color32::from_rgb(0, 150, 70))
                            .strong(),
                    );
                } else {
                    ui.label(
                        egui::RichText::new("Not Installed")
                            .color(egui::Color32::from_rgb(200, 110, 0))
                            .strong(),
                    );
                }
            });

            if let Some(ver) = &self.toolchain_status.isolated_version {
                ui.label(egui::RichText::new(ver).small().monospace());
            }

            ui.label(
                egui::RichText::new(format!(
                    "Location: {}",
                    self.toolchain_status.isolated_dir.display()
                ))
                .small()
                .monospace(),
            );

            ui.label(
                egui::RichText::new(format!(
                    "HKCU Registry Key: {}",
                    if self.toolchain_status.registry_tracked {
                        "HKCU\\Software\\C2Hex (Present)"
                    } else {
                        "None"
                    }
                ))
                .small()
                .monospace(),
            );

            if let Some(ext) = &self.toolchain_status.external_sdcc {
                ui.add_space(4.0);
                ui.label(format!("External SDCC detected (untouched): {ext}"));
            }
        });

        ui.add_space(10.0);

        ui.horizontal(|ui| {
            let install_label = if self.toolchain_status.isolated_installed {
                "Reinstall / Repair SDCC"
            } else {
                "Install SDCC (Isolated)"
            };

            if ui
                .add_enabled(!self.manager_busy, egui::Button::new(install_label))
                .clicked()
            {
                let (tx, rx) = mpsc::channel();
                self.manager_rx = Some(rx);
                self.manager_busy = true;
                self.manager_msg = Some((true, "Starting SDCC installation...".to_string()));
                thread::spawn(move || toolchain::install_or_repair(tx));
            }

            let can_uninstall = !self.manager_busy
                && (self.toolchain_status.isolated_installed
                    || self.toolchain_status.isolated_dir.exists()
                    || self.toolchain_status.registry_tracked);

            if ui
                .add_enabled(can_uninstall, egui::Button::new("Thorough Uninstall"))
                .clicked()
            {
                let (tx, rx) = mpsc::channel();
                self.manager_rx = Some(rx);
                self.manager_busy = true;
                self.manager_msg =
                    Some((true, "Running thorough user-level cleanup...".to_string()));
                thread::spawn(move || toolchain::uninstall_thorough(tx));
            }

            if ui
                .add_enabled(!self.manager_busy, egui::Button::new("Refresh Status"))
                .clicked()
            {
                self.refresh_toolchain_state();
            }
        });

        if self.manager_busy {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Working in background (do not close)...");
            });
        }

        if let Some((ok, msg)) = &self.manager_msg {
            ui.add_space(8.0);
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                let color = if *ok {
                    egui::Color32::from_rgb(0, 150, 70)
                } else {
                    egui::Color32::from_rgb(200, 40, 40)
                };
                ui.label(egui::RichText::new(msg.as_str()).color(color).monospace());
            });
        }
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
            self.save_config();
        }

        ui.add_space(6.0);
        if ui
            .checkbox(
                &mut self.clean_intermediates,
                "Auto-clean intermediate files (.asm, .lst, .rel, .ihx, etc.)",
            )
            .changed()
        {
            self.save_config();
        }

        ui.add_space(12.0);
        ui.label(
            egui::RichText::new(format!(
                "Config file: {}",
                AppConfig::config_path().display()
            ))
            .monospace(),
        );
    }
}

impl eframe::App for C2HexApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_manager(ui);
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
