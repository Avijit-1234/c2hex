use crate::config::SyntaxMode;
use crate::keil;
use crate::toolchain;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct ToolchainBins {
    pub sdcc: PathBuf,
    pub packihx: PathBuf,
    pub bin_dir: PathBuf,
    pub source_label: String,
}

pub struct CompileOutput {
    pub hex_path: PathBuf,
    pub warnings: String,
}

fn silent_cmd(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn isolated_sdcc_dir() -> Option<PathBuf> {
    env::var_os("LOCALAPPDATA").map(|base| {
        PathBuf::from(base)
            .join("C2Hex")
            .join("toolchain")
            .join("sdcc")
    })
}

fn scoop_sdcc_exe() -> Option<PathBuf> {
    let scoop_root = env::var_os("SCOOP")
        .map(PathBuf::from)
        .or_else(|| env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join("scoop")))?;
    let exe = scoop_root
        .join("apps")
        .join("sdcc")
        .join("current")
        .join("bin")
        .join("sdcc.exe");
    exe.exists().then_some(exe)
}

fn resolve_from_where() -> Option<PathBuf> {
    let out = silent_cmd(Path::new("where")).arg("sdcc").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        let candidate = PathBuf::from(line.trim());
        if !candidate.exists() {
            continue;
        }
        let shim = candidate.with_extension("shim");
        if shim.exists() {
            if let Ok(text) = fs::read_to_string(&shim) {
                for sline in text.lines() {
                    if let Some(rest) = sline.trim().strip_prefix("path") {
                        if let Some(val) = rest.trim_start().strip_prefix('=') {
                            let target = PathBuf::from(val.trim().trim_matches('"'));
                            if target.exists() {
                                return Some(target);
                            }
                        }
                    }
                }
            }
        }
        return Some(candidate);
    }
    None
}

fn bins_from_sdcc_exe(sdcc: PathBuf, label: &str) -> Option<ToolchainBins> {
    let bin_dir = sdcc.parent()?.to_path_buf();
    let local_packihx = bin_dir.join("packihx.exe");
    let packihx = if local_packihx.exists() {
        local_packihx
    } else {
        PathBuf::from("packihx")
    };
    Some(ToolchainBins {
        sdcc,
        packihx,
        bin_dir,
        source_label: label.to_string(),
    })
}

pub fn find_sdcc() -> Option<ToolchainBins> {
    if let Some(base) = isolated_sdcc_dir() {
        let sdcc = base.join("bin").join("sdcc.exe");
        if sdcc.exists() {
            return bins_from_sdcc_exe(sdcc, "SDCC Ready (Isolated)");
        }
    }

    if let Some(sdcc) = scoop_sdcc_exe() {
        return bins_from_sdcc_exe(sdcc, "SDCC Ready (Scoop)");
    }

    if let Some(sdcc) = resolve_from_where() {
        return bins_from_sdcc_exe(sdcc, "SDCC Ready (System PATH)");
    }

    None
}

fn build_child_path(bin_dir: &Path) -> OsString {
    let mut paths = vec![bin_dir.to_path_buf()];
    if let Some(root) = bin_dir.parent() {
        let libexec = root.join("libexec").join("sdcc");
        if libexec.exists() {
            paths.push(libexec);
        }
    }
    if let Some(existing) = env::var_os("PATH") {
        paths.extend(env::split_paths(&existing));
    }
    env::join_paths(paths).unwrap_or_else(|_| bin_dir.as_os_str().to_os_string())
}

pub fn compile_c_to_hex(
    c_file: &Path,
    out_dir: &Path,
    clean_intermediates: bool,
    syntax_mode: SyntaxMode,
) -> Result<CompileOutput, String> {
    if !c_file.exists() {
        return Err("Selected .c file no longer exists.".to_string());
    }

    let is_c = c_file
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("c"))
        .unwrap_or(false);

    if !is_c {
        return Err("Please select a valid .c source file.".to_string());
    }

    let bins = find_sdcc()
        .ok_or_else(|| "SDCC not found. Install it from the SDCC Manager tab.".to_string())?;

    fs::create_dir_all(out_dir).map_err(|e| format!("Could not access output folder: {e}"))?;

    let stem = c_file
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Invalid source filename.".to_string())?;

    let abs_c =
        std::path::absolute(c_file).map_err(|e| format!("Failed to resolve source path: {e}"))?;

    let mut temp_keil_file: Option<PathBuf> = None;
    let mut extra_include_dir: Option<PathBuf> = None;

    let source_arg = match syntax_mode {
        SyntaxMode::Sdcc => {
            if c_file.parent().map(|p| p == out_dir).unwrap_or(false) {
                c_file
                    .file_name()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| abs_c.clone())
            } else {
                abs_c.clone()
            }
        }
        SyntaxMode::Keil => {
            let raw_bytes =
                fs::read(c_file).map_err(|e| format!("Failed to read source file: {e}"))?;
            let raw_src = String::from_utf8_lossy(&raw_bytes);
            let translated = keil::translate_keil_to_sdcc(&raw_src);

            let build_dir = toolchain::temp_dir().join("keil_build");
            fs::create_dir_all(&build_dir)
                .map_err(|e| format!("Failed to create temp build folder: {e}"))?;

            let temp_c = build_dir.join(format!("{stem}.c"));
            fs::write(&temp_c, translated)
                .map_err(|e| format!("Failed to write translated Keil source: {e}"))?;

            extra_include_dir = abs_c.parent().map(|p| p.to_path_buf());
            temp_keil_file = Some(temp_c.clone());
            temp_c
        }
    };

    let child_path = build_child_path(&bins.bin_dir);

    let mut sdcc_cmd = silent_cmd(&bins.sdcc);
    sdcc_cmd
        .env("PATH", &child_path)
        .current_dir(out_dir)
        .arg("-mmcs51");

    if let Some(inc_dir) = &extra_include_dir {
        sdcc_cmd.arg("-I").arg(inc_dir);
    }

    let sdcc_out = sdcc_cmd
        .arg(&source_arg)
        .output()
        .map_err(|e| format!("Failed to run SDCC: {e}"));

    if let Some(ref temp_c) = temp_keil_file {
        let _ = fs::remove_file(temp_c);
        if let Some(parent) = temp_c.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    let sdcc_out = sdcc_out?;

    let mut stderr = String::from_utf8_lossy(&sdcc_out.stderr).trim().to_string();
    let mut stdout = String::from_utf8_lossy(&sdcc_out.stdout).trim().to_string();

    if let Some(ref temp_c) = temp_keil_file {
        let temp_str = temp_c.display().to_string();
        let display_name = c_file
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| c_file.display().to_string());
        stderr = stderr.replace(&temp_str, &display_name);
        stdout = stdout.replace(&temp_str, &display_name);
    }

    if !sdcc_out.status.success() {
        let msg = if !stderr.is_empty() { stderr } else { stdout };
        return Err(if msg.is_empty() {
            "Compilation failed with an unknown SDCC error.".to_string()
        } else {
            msg
        });
    }

    let ihx_path = out_dir.join(format!("{stem}.ihx"));
    if !ihx_path.exists() {
        return Err("SDCC succeeded, but no .ihx file was generated.".to_string());
    }

    let pack_out = silent_cmd(&bins.packihx)
        .env("PATH", &child_path)
        .arg(&ihx_path)
        .output()
        .map_err(|e| format!("Failed to run packihx: {e}"))?;

    if !pack_out.status.success() {
        let err = String::from_utf8_lossy(&pack_out.stderr).trim().to_string();
        return Err(format!("packihx failed: {err}"));
    }

    let hex_path = out_dir.join(format!("{stem}.hex"));
    fs::write(&hex_path, &pack_out.stdout).map_err(|e| format!("Failed to save .hex file: {e}"))?;

    if clean_intermediates {
        for ext in ["ihx", "asm", "lst", "rel", "rst", "sym", "lk", "map", "mem"] {
            let _ = fs::remove_file(out_dir.join(format!("{stem}.{ext}")));
        }
    }

    Ok(CompileOutput {
        hex_path,
        warnings: stderr,
    })
}

pub fn open_folder(dir: &Path) {
    let _ = Command::new("explorer").arg(dir).spawn();
}
