use std::path::{Path, PathBuf};
use std::process::Command;

pub const BUILD_SHA: &str = env!("TINYDROID_SHA");
const RELEASE_BASE: &str = "https://github.com/Witnull/droidgame/releases/download/latest";
const VERSION_URL: &str = "https://github.com/Witnull/droidgame/releases/download/latest/version.txt";
#[cfg(windows)]
const ASSET: &str = "droidgame-windows-x86_64.zip";
#[cfg(not(windows))]
const ASSET: &str = "droidgame-linux-x86_64.tar.xz";
#[cfg(windows)]
const CURL: &str = "curl.exe";
#[cfg(not(windows))]
const CURL: &str = "curl";
#[cfg(windows)]
const TAR: &str = "tar.exe";
#[cfg(not(windows))]
const TAR: &str = "tar";

fn base_dir() -> Option<PathBuf> { std::env::current_exe().ok()?.parent().map(Path::to_path_buf) }

fn cmd(bin: &str) -> Command {
    let mut c = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

pub fn cleanup_in(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir.join(".update-tmp"));
    let _ = std::fs::remove_dir_all(dir.join("image.old"));
    for name in ["tinydroid.exe.old", "manydroid.exe.old", "tinydroid.old", "manydroid.old"] {
        let _ = std::fs::remove_file(dir.join(name));
    }
}

pub fn cleanup() {
    if let Some(d) = base_dir() { cleanup_in(&d); }
}

pub fn parse_version(text: &str) -> Option<String> {
    let s: String = text.trim().chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    (s.len() >= 7).then(|| s[..7].to_ascii_lowercase())
}

pub fn asset_url(asset: &str) -> String { format!("{RELEASE_BASE}/{asset}") }

pub fn check_now() -> Result<Option<(String, String)>, String> {
    let out = cmd(CURL)
        .args(["-4", "-fsSL", "--max-time", "15", VERSION_URL])
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        if err.contains("404") { return Err("No published release yet (404)".into()); }
        return Err("Could not reach update server".into());
    }
    let body = String::from_utf8_lossy(&out.stdout);
    let Some(sha) = parse_version(&body) else { return Ok(None); };
    if sha.eq_ignore_ascii_case(BUILD_SHA) { Ok(None) } else { Ok(Some((sha, asset_url(ASSET)))) }
}

pub fn check_async(on_found: impl FnOnce(String, String) + Send + 'static) {
    std::thread::spawn(move || {
        if let Ok(Some((sha, url))) = check_now() { on_found(sha, url); }
    });
}

fn find_root(dir: &Path) -> Option<PathBuf> {
    let exe = if cfg!(windows) { "tinydroid.exe" } else { "tinydroid" };
    if dir.join(exe).is_file() && dir.join("image").is_dir() { return Some(dir.to_path_buf()); }
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        if p.is_dir() && p.join(exe).is_file() && p.join("image").is_dir() { return Some(p); }
    }
    None
}

#[cfg(windows)]
fn swap_script() -> &'static str {
    concat!(
        "param([int]$PidToWait, [string]$Src, [string]$Dst, [string]$Tmp)\r\n",
        "try { Wait-Process -Id $PidToWait -Timeout 20 -ErrorAction SilentlyContinue } catch {}\r\n",
        "Start-Sleep -Milliseconds 250\r\n",
        "foreach ($old in @('tinydroid.exe.old','manydroid.exe.old','image.old')) {\r\n",
        "  $p = Join-Path $Dst $old\r\n",
        "  if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Recurse -Force -ErrorAction SilentlyContinue }\r\n",
        "}\r\n",
        "foreach ($b in @('tinydroid.exe','manydroid.exe')) {\r\n",
        "  $s = Join-Path $Src $b; $d = Join-Path $Dst $b\r\n",
        "  if (Test-Path -LiteralPath $s) {\r\n",
        "    for ($i = 0; $i -lt 20; $i++) {\r\n",
        "      try { Move-Item -LiteralPath $s -Destination $d -Force; break } catch { Start-Sleep -Milliseconds 200 }\r\n",
        "    }\r\n",
        "  }\r\n",
        "}\r\n",
        "$si = Join-Path $Src 'image'; $di = Join-Path $Dst 'image'; $oi = Join-Path $Dst 'image.old'\r\n",
        "if (Test-Path -LiteralPath $si) {\r\n",
        "  for ($i = 0; $i -lt 20; $i++) {\r\n",
        "    try {\r\n",
        "      if (Test-Path -LiteralPath $di) { Move-Item -LiteralPath $di -Destination $oi -Force }\r\n",
        "      Move-Item -LiteralPath $si -Destination $di -Force\r\n",
        "      if (Test-Path -LiteralPath $oi) { Remove-Item -LiteralPath $oi -Recurse -Force -ErrorAction SilentlyContinue }\r\n",
        "      break\r\n",
        "    } catch { Start-Sleep -Milliseconds 250 }\r\n",
        "  }\r\n",
        "}\r\n",
        "Remove-Item -LiteralPath $Tmp -Recurse -Force -ErrorAction SilentlyContinue\r\n",
        "Start-Process -FilePath (Join-Path $Dst 'tinydroid.exe') -WorkingDirectory $Dst\r\n",
    )
}

pub fn apply(url: &str) -> Result<Option<PathBuf>, String> {
    let dir = base_dir().ok_or("Cannot find install directory")?;
    let tmp = dir.join(".update-tmp");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("new")).map_err(|e| format!("mkdir: {e}"))?;
    let pkg = tmp.join(ASSET);
    let st = cmd(CURL)
        .args(["-4", "-fsSL", "--max-time", "120", "-o"])
        .arg(&pkg)
        .arg(url)
        .status()
        .map_err(|e| { let _ = std::fs::remove_dir_all(&tmp); format!("download: {e}") })?;
    if !st.success() { let _ = std::fs::remove_dir_all(&tmp); return Err("Update download failed".into()); }
    let st = cmd(TAR)
        .args(["-xf"])
        .arg(&pkg)
        .arg("-C")
        .arg(tmp.join("new"))
        .status()
        .map_err(|e| { let _ = std::fs::remove_dir_all(&tmp); format!("extract: {e}") })?;
    if !st.success() { let _ = std::fs::remove_dir_all(&tmp); return Err("Update extract failed".into()); }
    let src = find_root(&tmp.join("new")).ok_or_else(|| { let _ = std::fs::remove_dir_all(&tmp); "Invalid update archive".to_string() })?;
    #[cfg(windows)]
    {
        let script = tmp.join("swap.ps1");
        std::fs::write(&script, swap_script()).map_err(|e| format!("swap script: {e}"))?;
        cmd("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
            .arg(&script)
            .arg(std::process::id().to_string())
            .arg(&src)
            .arg(&dir)
            .arg(&tmp)
            .spawn()
            .map_err(|e| format!("launch updater: {e}"))?;
        Ok(None)
    }
    #[cfg(not(windows))]
    {
        cleanup_in(&dir);
        let bins = ["tinydroid", "manydroid"];
        for b in bins {
            let cur = dir.join(b);
            let nxt = src.join(b);
            if nxt.is_file() {
                if cur.exists() { let _ = std::fs::rename(&cur, dir.join(format!("{b}.old"))); }
                std::fs::rename(&nxt, &cur).map_err(|e| format!("replace {b}: {e}"))?;
            }
        }
        let cur_img = dir.join("image");
        let nxt_img = src.join("image");
        if nxt_img.is_dir() {
            if cur_img.exists() { let _ = std::fs::rename(&cur_img, dir.join("image.old")); }
            std::fs::rename(&nxt_img, &cur_img).map_err(|e| format!("replace image: {e}"))?;
        }
        let _ = std::fs::remove_dir_all(&tmp);
        Ok(Some(dir.join(bins[0])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_version_and_asset_url() {
        assert_eq!(parse_version("70E2A12\n"), Some("70e2a12".into()));
        assert_eq!(parse_version("  b17eea91b4cb\r\n"), Some("b17eea9".into()));
        assert_eq!(parse_version("short"), None);
        assert_eq!(parse_version("<html>404</html>"), None);
        assert!(asset_url("droidgame-windows-x86_64.zip").ends_with("/latest/droidgame-windows-x86_64.zip"));
    }

    #[test]
    fn find_root_handles_flat_and_nested_archives() {
        let d = std::env::temp_dir().join(format!("tinydroid-root-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let exe = if cfg!(windows) { "tinydroid.exe" } else { "tinydroid" };
        let nested = d.join("droidgame-windows-x86_64");
        std::fs::create_dir_all(nested.join("image/system")).unwrap();
        std::fs::write(nested.join(exe), b"bin").unwrap();
        assert_eq!(find_root(&d), Some(nested.clone()));
        assert_eq!(find_root(&nested), Some(nested));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn cleanup_removes_all_old_residue() {
        let d = std::env::temp_dir().join(format!("tinydroid-upd-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(".update-tmp/new")).unwrap();
        std::fs::create_dir_all(d.join("image.old/system")).unwrap();
        std::fs::write(d.join("tinydroid.exe.old"), b"old").unwrap();
        std::fs::write(d.join("manydroid.exe.old"), b"old").unwrap();
        std::fs::write(d.join("tinydroid.exe"), b"keep").unwrap();
        cleanup_in(&d);
        assert!(!d.join(".update-tmp").exists());
        assert!(!d.join("image.old").exists());
        assert!(!d.join("tinydroid.exe.old").exists());
        assert!(!d.join("manydroid.exe.old").exists());
        assert!(d.join("tinydroid.exe").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
