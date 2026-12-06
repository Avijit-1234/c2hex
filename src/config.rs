use crate::toolchain;
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SyntaxMode {
    #[default]
    Sdcc,
    Keil,
}

impl SyntaxMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sdcc => "SDCC",
            Self::Keil => "Keil",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sdcc => "sdcc",
            Self::Keil => "keil",
        }
    }

    pub fn from_str(s: &str) -> Self {
        if s.eq_ignore_ascii_case("keil") {
            Self::Keil
        } else {
            Self::Sdcc
        }
    }
}

#[derive(Clone)]
pub struct AppConfig {
    pub dark_mode: bool,
    pub clean_intermediates: bool,
    pub last_output_dir: Option<PathBuf>,
    pub syntax_mode: SyntaxMode,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            dark_mode: false,
            clean_intermediates: true,
            last_output_dir: None,
            syntax_mode: SyntaxMode::Sdcc,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        toolchain::app_data_dir().join("config.json")
    }

    pub fn load() -> Self {
        let mut cfg = Self::default();
        let Ok(content) = fs::read_to_string(Self::config_path()) else {
            return cfg;
        };

        for line in content.lines() {
            let Some((raw_key, raw_val)) = line.split_once(':') else {
                continue;
            };
            let key = raw_key.trim().trim_matches('"');
            let val = raw_val.trim().trim_end_matches(',').trim();

            match key {
                "dark_mode" => cfg.dark_mode = val == "true",
                "clean_intermediates" => cfg.clean_intermediates = val != "false",
                "last_output_dir" => {
                    if val == "null" {
                        cfg.last_output_dir = None;
                    } else if let Some(inner) =
                        val.strip_prefix('"').and_then(|s| s.strip_suffix('"'))
                    {
                        let path = PathBuf::from(unescape_json(inner));
                        if path.exists() {
                            cfg.last_output_dir = Some(path);
                        }
                    }
                }
                "syntax_mode" => {
                    if let Some(inner) = val.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                        cfg.syntax_mode = SyntaxMode::from_str(inner);
                    }
                }
                _ => {}
            }
        }

        cfg
    }

    pub fn save(&self) {
        let dir = toolchain::app_data_dir();
        if fs::create_dir_all(&dir).is_err() {
            return;
        }

        let out_json = match &self.last_output_dir {
            Some(p) => format!("\"{}\"", escape_json(&p.display().to_string())),
            None => "null".to_string(),
        };

        let body = format!(
            "{{\n  \"dark_mode\": {},\n  \"clean_intermediates\": {},\n  \"last_output_dir\": {},\n  \"syntax_mode\": \"{}\"\n}}\n",
            self.dark_mode,
            self.clean_intermediates,
            out_json,
            self.syntax_mode.as_str()
        );

        let _ = fs::write(Self::config_path(), body);
    }
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn unescape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}
