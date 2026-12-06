use crate::compiler;
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const SDCC_VERSION: &str = "4.6.0";
const SDCC_URL: &str =
    "https://downloads.sourceforge.net/project/sdcc/sdcc-win64/4.6.0/sdcc-4.6.0-x64-setup.exe";
const SEVEN_Z_LATEST_URL: &str = "https://github.com/ip7z/7zip/releases/latest";
const SEVEN_Z_FALLBACK_TAG: &str = "26.06";

pub enum ManagerEvent {
    Progress(String),
    Finished(Result<String, String>),
}

pub struct ToolchainStatus {
    pub isolated_installed: bool,
    pub isolated_dir: PathBuf,
    pub isolated_version: Option<String>,
    pub external_sdcc: Option<String>,
    pub registry_tracked: bool,
}

fn silent_cmd(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn app_data_dir() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .map(|base| PathBuf::from(base).join("C2Hex"))
        .unwrap_or_else(|| PathBuf::from("C2Hex"))
}

pub fn temp_dir() -> PathBuf {
    env::temp_dir().join("C2Hex")
}

pub fn inspect_status() -> ToolchainStatus {
    let isolated_dir = compiler::isolated_sdcc_dir()
        .unwrap_or_else(|| app_data_dir().join("toolchain").join("sdcc"));
    let sdcc_exe = isolated_dir.join("bin").join("sdcc.exe");
    let packihx_exe = isolated_dir.join("bin").join("packihx.exe");

    let mut isolated_installed = false;
    let mut isolated_version = None;

    if sdcc_exe.exists() && packihx_exe.exists() {
        if let Ok(out) = silent_cmd(&sdcc_exe).arg("--version").output() {
            if out.status.success() {
                isolated_installed = true;
                let first_line = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .next()
                    .unwrap_or("SDCC Ready")
                    .trim()
                    .to_string();
                isolated_version = Some(first_line);
            }
        }
    }

    let external_sdcc = check_external_sdcc();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let registry_tracked = hkcu.open_subkey("Software\\C2Hex").is_ok();

    ToolchainStatus {
        isolated_installed,
        isolated_dir,
        isolated_version,
        external_sdcc,
        registry_tracked,
    }
}

fn check_external_sdcc() -> Option<String> {
    if let Some(scoop_root) = env::var_os("SCOOP")
        .map(PathBuf::from)
        .or_else(|| env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join("scoop")))
    {
        let scoop_exe = scoop_root
            .join("apps")
            .join("sdcc")
            .join("current")
            .join("bin")
            .join("sdcc.exe");
        if scoop_exe.exists() {
            return Some(format!("Scoop ({})", scoop_exe.display()));
        }
    }

    if let Ok(out) = silent_cmd(Path::new("where")).arg("sdcc").output() {
        if out.status.success() {
            if let Some(line) = String::from_utf8_lossy(&out.stdout).lines().next() {
                let p = line.trim();
                if !p.is_empty() {
                    return Some(format!("System PATH ({p})"));
                }
            }
        }
    }

    None
}

fn find_system_7z() -> Option<PathBuf> {
    if let Ok(out) = silent_cmd(Path::new("where")).arg("7z").output() {
        if out.status.success() {
            if let Some(line) = String::from_utf8_lossy(&out.stdout).lines().next() {
                let p = PathBuf::from(line.trim());
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }

    if let Some(scoop_root) = env::var_os("SCOOP")
        .map(PathBuf::from)
        .or_else(|| env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join("scoop")))
    {
        let p = scoop_root
            .join("apps")
            .join("7zip")
            .join("current")
            .join("7z.exe");
        if p.exists() {
            return Some(p);
        }
    }

    for candidate in [
        r"C:\Program Files\7-Zip\7z.exe",
        r"C:\Program Files (x86)\7-Zip\7z.exe",
    ] {
        let p = PathBuf::from(candidate);
        if p.exists() {
            return Some(p);
        }
    }

    None
}

fn cleanup_empty_dirs(install_dir: &Path) {
    let _ = fs::remove_dir_all(install_dir);
    if let Some(toolchain_parent) = install_dir.parent() {
        let _ = fs::remove_dir(toolchain_parent);
    }
    let _ = fs::remove_dir(app_data_dir());
}

fn validate_pe_binary(path: &Path, min_bytes: u64) -> Result<(), String> {
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let mut header = [0u8; 2];
    let got_mz = fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut header))
        .map(|_| &header == b"MZ")
        .unwrap_or(false);

    if size >= min_bytes && got_mz {
        Ok(())
    } else {
        Err(format!(
            "Downloaded file invalid ({size} bytes, header {:02X} {:02X}).",
            header[0], header[1]
        ))
    }
}

fn download_pe_file(url: &str, dest: &Path, min_bytes: u64) -> Result<(), String> {
    // 1. Built-in Windows curl.exe
    let _ = fs::remove_file(dest);
    let curl_out = silent_cmd(Path::new("curl.exe"))
        .args(["-sSfL", "--retry", "2", "-o"])
        .arg(dest)
        .arg(url)
        .output();

    if let Ok(out) = &curl_out {
        if out.status.success() && validate_pe_binary(dest, min_bytes).is_ok() {
            return Ok(());
        }
    }

    // 2. Fallback: Built-in Windows PowerShell
    let _ = fs::remove_file(dest);
    let escaped_dest = dest.display().to_string().replace('\'', "''");
    let ps_cmd = format!(
        "[Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; \
	$ProgressPreference='SilentlyContinue'; \
	Invoke-WebRequest -UseBasicParsing -Uri '{url}' -OutFile '{escaped_dest}' \
	-UserAgent 'Scoop/1.0 (+http://scoop.sh/)'"
    );

    let ps_out = silent_cmd(Path::new("powershell.exe"))
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &ps_cmd,
        ])
        .output()
        .map_err(|e| format!("Fallback download failed to launch: {e}"))?;

    if !ps_out.status.success() {
        let err = String::from_utf8_lossy(&ps_out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Download failed via both curl and PowerShell.".to_string()
        } else {
            err
        });
    }

    validate_pe_binary(dest, min_bytes)
}

fn resolve_latest_7z_urls() -> (String, String) {
    let tag = silent_cmd(Path::new("curl.exe"))
        .args([
            "-sSLI",
            "-o",
            "NUL",
            "-w",
            "%{url_effective}",
            SEVEN_Z_LATEST_URL,
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let url = String::from_utf8_lossy(&o.stdout);
            url.trim()
                .rsplit('/')
                .next()
                .filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == '.'))
                .map(|t| t.to_string())
        })
        .unwrap_or_else(|| SEVEN_Z_FALLBACK_TAG.to_string());

    let compact: String = tag.chars().filter(|c| c.is_ascii_digit()).collect();
    let base = format!("https://github.com/ip7z/7zip/releases/download/{tag}");
    (
        format!("{base}/7zr.exe"),
        format!("{base}/7z{compact}-x64.exe"),
    )
}

fn ensure_unpacker(tmp: &Path, tx: &Sender<ManagerEvent>) -> Result<PathBuf, String> {
    if let Some(existing) = find_system_7z() {
        return Ok(existing);
    }

    let unpacker_dir = tmp.join("unpacker");
    let extracted_dir = unpacker_dir.join("7z");
    fs::create_dir_all(&extracted_dir)
        .map_err(|e| format!("Failed to create temporary unpacker folder: {e}"))?;

    let seven_zr = unpacker_dir.join("7zr.exe");
    let seven_z_sfx = unpacker_dir.join("7z-sfx.exe");

    let _ = tx.send(ManagerEvent::Progress(
        "Preparing portable unpacker (one-time temp download, ~2.3 MB)...".to_string(),
    ));

    let (seven_zr_url, seven_z_sfx_url) = resolve_latest_7z_urls();

    download_pe_file(&seven_zr_url, &seven_zr, 300_000)
        .map_err(|e| format!("Failed to download portable unpacker (7zr): {e}"))?;
    download_pe_file(&seven_z_sfx_url, &seven_z_sfx, 1_000_000)
        .map_err(|e| format!("Failed to download portable unpacker (7z): {e}"))?;

    let bootstrap = silent_cmd(&seven_zr)
        .arg("x")
        .arg(&seven_z_sfx)
        .arg(format!("-o{}", extracted_dir.display()))
        .arg("-y")
        .output()
        .map_err(|e| format!("Failed to run temporary unpacker: {e}"))?;

    if !bootstrap.status.success() {
        let err = String::from_utf8_lossy(&bootstrap.stderr)
            .trim()
            .to_string();
        return Err(format!("Failed to initialize temporary unpacker: {err}"));
    }

    let temp_7z = extracted_dir.join("7z.exe");
    if !temp_7z.exists() {
        return Err("Temporary unpacker initialized, but 7z.exe is missing.".to_string());
    }

    Ok(temp_7z)
}

pub fn install_or_repair(tx: Sender<ManagerEvent>) {
    let res = run_install(&tx);
    let _ = tx.send(ManagerEvent::Finished(res));
}

fn run_install(tx: &Sender<ManagerEvent>) -> Result<String, String> {
    let install_dir = compiler::isolated_sdcc_dir()
        .ok_or_else(|| "Could not resolve %LOCALAPPDATA%.".to_string())?;
    let tmp = temp_dir();

    let _ = tx.send(ManagerEvent::Progress(
        "Preparing isolated folders in %LOCALAPPDATA%\\C2Hex...".to_string(),
    ));

    if install_dir.exists() {
        fs::remove_dir_all(&install_dir)
            .map_err(|e| format!("Failed to clear old toolchain folder: {e}"))?;
    }
    fs::create_dir_all(&install_dir)
        .map_err(|e| format!("Failed to create toolchain folder: {e}"))?;
    fs::create_dir_all(&tmp).map_err(|e| format!("Failed to create temp folder: {e}"))?;

    let seven_zip = match ensure_unpacker(&tmp, tx) {
        Ok(path) => path,
        Err(err) => {
            let _ = fs::remove_dir_all(&tmp);
            cleanup_empty_dirs(&install_dir);
            return Err(err);
        }
    };

    let archive_path = tmp.join(format!("sdcc-{SDCC_VERSION}-x64-setup.exe"));

    let _ = tx.send(ManagerEvent::Progress(format!(
        "Downloading SDCC {SDCC_VERSION} (~10 MB)..."
    )));

    if let Err(err) = download_pe_file(SDCC_URL, &archive_path, 5_000_000) {
        let _ = fs::remove_dir_all(&tmp);
        cleanup_empty_dirs(&install_dir);
        return Err(format!("Download failed: {err}"));
    }

    let _ = tx.send(ManagerEvent::Progress(
        "Unpacking SDCC into isolated folder (no UAC)...".to_string(),
    ));

    let extract_out = silent_cmd(&seven_zip)
        .arg("x")
        .arg(&archive_path)
        .arg(format!("-o{}", install_dir.display()))
        .arg("-y")
        .output()
        .map_err(|e| format!("Failed to run unpacker: {e}"))?;

    // Removes both the downloaded setup binary and any temporary unpacker
    let _ = fs::remove_dir_all(&tmp);

    if !extract_out.status.success() {
        cleanup_empty_dirs(&install_dir);
        let err = String::from_utf8_lossy(&extract_out.stderr)
            .trim()
            .to_string();
        return Err(format!("Archive extraction failed: {err}"));
    }

    if let Ok(entries) = fs::read_dir(&install_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.starts_with('$') || name.starts_with("uninstall") {
                let p = entry.path();
                if p.is_dir() {
                    let _ = fs::remove_dir_all(p);
                } else {
                    let _ = fs::remove_file(p);
                }
            }
        }
    }

    let _ = tx.send(ManagerEvent::Progress(
        "Verifying sdcc.exe and packihx.exe...".to_string(),
    ));

    let sdcc_exe = install_dir.join("bin").join("sdcc.exe");
    let packihx_exe = install_dir.join("bin").join("packihx.exe");

    if !sdcc_exe.exists() || !packihx_exe.exists() {
        cleanup_empty_dirs(&install_dir);
        return Err("Extraction finished, but sdcc.exe or packihx.exe is missing.".to_string());
    }

    let ver_out = silent_cmd(&sdcc_exe)
        .arg("--version")
        .output()
        .map_err(|e| format!("Failed to verify sdcc.exe: {e}"))?;

    if !ver_out.status.success() {
        cleanup_empty_dirs(&install_dir);
        return Err("sdcc.exe failed verification check.".to_string());
    }

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey("Software\\C2Hex") {
        let _ = key.set_value("ToolchainPath", &install_dir.display().to_string());
        let _ = key.set_value("SdccVersion", &SDCC_VERSION);
    }
    cleanup_owned_uninstall_reg(&install_dir);

    Ok(format!(
        "SDCC {SDCC_VERSION} installed & verified in {}",
        install_dir.display()
    ))
}

pub fn uninstall_thorough(tx: Sender<ManagerEvent>) {
    let res = run_uninstall(&tx);
    let _ = tx.send(ManagerEvent::Finished(res));
}

fn run_uninstall(tx: &Sender<ManagerEvent>) -> Result<String, String> {
    let install_dir = compiler::isolated_sdcc_dir()
        .ok_or_else(|| "Could not resolve %LOCALAPPDATA%.".to_string())?;
    let tmp = temp_dir();

    let _ = tx.send(ManagerEvent::Progress(
        "Removing isolated SDCC binaries and temp files...".to_string(),
    ));

    if install_dir.exists() {
        fs::remove_dir_all(&install_dir)
            .map_err(|e| format!("Could not remove SDCC folder (is a file open?): {e}"))?;
    }

    if let Some(toolchain_parent) = install_dir.parent() {
        let _ = fs::remove_dir(toolchain_parent);
    }
    let _ = fs::remove_dir(app_data_dir());

    if tmp.exists() {
        let _ = fs::remove_dir_all(&tmp);
    }

    let _ = tx.send(ManagerEvent::Progress(
        "Cleaning HKCU registry keys and user PATH entries...".to_string(),
    ));

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hkcu.delete_subkey_all("Software\\C2Hex");
    cleanup_owned_uninstall_reg(&install_dir);
    strip_isolated_from_user_path(&install_dir);

    let folder_gone = !install_dir.exists();
    let reg_gone = hkcu.open_subkey("Software\\C2Hex").is_err();

    if folder_gone && reg_gone {
        Ok(
            "Thorough uninstall complete: isolated files and HKCU registry entries removed."
                .to_string(),
        )
    } else {
        Err("Partial cleanup: some files or registry entries could not be removed.".to_string())
    }
}

fn cleanup_owned_uninstall_reg(install_dir: &Path) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let subkey_path = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\SDCC";
    let is_ours = if let Ok(key) = hkcu.open_subkey_with_flags(subkey_path, KEY_READ) {
        let loc: String = key.get_value("InstallLocation").unwrap_or_default();
        let uninst: String = key.get_value("UninstallString").unwrap_or_default();
        let target = install_dir.display().to_string().to_lowercase();
        (!target.is_empty())
            && (loc.to_lowercase().contains(&target) || uninst.to_lowercase().contains(&target))
    } else {
        false
    };

    if is_ours {
        let _ = hkcu.delete_subkey_all(subkey_path);
    }
}

fn strip_isolated_from_user_path(install_dir: &Path) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(env_key) = hkcu.open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE) {
        if let Ok(current_path) = env_key.get_value::<String, _>("Path") {
            let target = install_dir.display().to_string().to_lowercase();
            let filtered: Vec<&str> = current_path
                .split(';')
                .filter(|entry| !entry.trim().to_lowercase().contains(&target))
                .collect();
            let new_path = filtered.join(";");
            if new_path != current_path {
                let _ = env_key.set_value("Path", &new_path);
            }
        }
    }
}
