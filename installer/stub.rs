#![windows_subsystem = "windows"]

use std::env;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const MAGIC: &[u8; 10] = b"MINIMAPKG1";
const VERSION: &str = match option_env!("MINIMA_VERSION") {
    Some(v) => v,
    None => "0.1.0",
};
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, utype: u32) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteW(
        hwnd: isize,
        lpoperation: *const u16,
        lpfiles: *const u16,
        lpparameters: *const u16,
        lpdirectory: *const u16,
        nshowcmd: i32,
    ) -> isize;
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// 使用 System32 绝对路径调用系统 PowerShell，避免路径劫持
fn ps_exe() -> PathBuf {
    if let Some(root) = env::var_os("SystemRoot") {
        let p = PathBuf::from(root).join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe");
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("powershell.exe")
}

fn base64_utf16(script: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// 内联执行 PowerShell（EncodedCommand），不落地可写临时脚本，也不需要 Bypass 执行策略
fn run_ps_inline(script: &str, extra_args: &[&str]) -> Command {
    let encoded = base64_utf16(script);
    let mut cmd = Command::new(ps_exe());
    cmd.args(["-NoLogo", "-NoProfile", "-NonInteractive"]);
    for a in extra_args {
        cmd.arg(a);
    }
    cmd.args(["-EncodedCommand", &encoded]);
    cmd
}

fn msgbox(text: &str) {
    let t = wide(text);
    let c = wide("Minima 安装程序");
    unsafe {
        MessageBoxW(0, t.as_ptr(), c.as_ptr(), 0x10);
    }
}

fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

/// 以管理员身份重新启动安装程序自身（UAC 提权）；成功后当前进程直接退出
fn relaunch_as_admin() -> Result<(), String> {
    let exe = env::current_exe().map_err(|e| format!("无法获取安装程序路径：{e}"))?;
    let op = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let params = wide("");
    let dir = exe.parent().map(|p| wide(&p.to_string_lossy()));
    let dir_ptr = dir.as_ref().map(|v| v.as_ptr()).unwrap_or(core::ptr::null());
    let r = unsafe { ShellExecuteW(0, op.as_ptr(), file.as_ptr(), params.as_ptr(), dir_ptr, 1) };
    if r as isize > 32 {
        Ok(())
    } else {
        Err("安装需要管理员权限，请在 UAC 窗口中选择「是」".into())
    }
}

/// 显示标准安装位置窗口：可编辑路径输入框 + 浏览按钮；取消时返回 None
fn pick_install_folder(initial: &Path) -> Option<PathBuf> {
    // 不在选择阶段创建目录，避免用户取消后留下空目录；确认后再统一创建
    let ps = r#"
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[Console]::OutputEncoding = [Text.Encoding]::UTF8
[System.Windows.Forms.Application]::EnableVisualStyles()
$form = New-Object System.Windows.Forms.Form
$form.Text = 'Minima 安装程序'
$form.ClientSize = New-Object System.Drawing.Size(570, 224)
$form.StartPosition = 'CenterScreen'
$form.FormBorderStyle = 'FixedDialog'
$form.MaximizeBox = $false
$form.MinimizeBox = $false
$form.TopMost = $true
$form.Font = New-Object System.Drawing.Font('Microsoft YaHei UI', 9)
$title = New-Object System.Windows.Forms.Label
$title.Text = '安装 Minima 控制台'
$title.Font = New-Object System.Drawing.Font('Microsoft YaHei UI', 13, [System.Drawing.FontStyle]::Bold)
$title.Location = New-Object System.Drawing.Point(22, 18)
$title.Size = New-Object System.Drawing.Size(520, 30)
$form.Controls.Add($title)
$desc = New-Object System.Windows.Forms.Label
$desc.Text = '请选择安装位置。你可以直接修改下方路径，或点击“浏览”选择其他文件夹。'
$desc.Location = New-Object System.Drawing.Point(24, 58)
$desc.Size = New-Object System.Drawing.Size(520, 24)
$form.Controls.Add($desc)
$lbl = New-Object System.Windows.Forms.Label
$lbl.Text = '安装位置：'
$lbl.Location = New-Object System.Drawing.Point(24, 104)
$lbl.Size = New-Object System.Drawing.Size(70, 22)
$form.Controls.Add($lbl)
$txt = New-Object System.Windows.Forms.TextBox
$txt.Location = New-Object System.Drawing.Point(98, 101)
$txt.Size = New-Object System.Drawing.Size(360, 26)
$txt.Text = $env:MINIMA_DEFAULT_DIR
$form.Controls.Add($txt)
$btnBrowse = New-Object System.Windows.Forms.Button
$btnBrowse.Text = '浏览...'
$btnBrowse.Location = New-Object System.Drawing.Point(466, 100)
$btnBrowse.Size = New-Object System.Drawing.Size(82, 28)
$form.Controls.Add($btnBrowse)
$btnOk = New-Object System.Windows.Forms.Button
$btnOk.Text = '安装'
$btnOk.Location = New-Object System.Drawing.Point(362, 174)
$btnOk.Size = New-Object System.Drawing.Size(90, 32)
$form.Controls.Add($btnOk)
$btnCancel = New-Object System.Windows.Forms.Button
$btnCancel.Text = '取消'
$btnCancel.Location = New-Object System.Drawing.Point(458, 174)
$btnCancel.Size = New-Object System.Drawing.Size(90, 32)
$btnCancel.DialogResult = [System.Windows.Forms.DialogResult]::Cancel
$form.CancelButton = $btnCancel
$form.Controls.Add($btnCancel)
$btnOk.DialogResult = [System.Windows.Forms.DialogResult]::OK
$form.AcceptButton = $btnOk
$btnBrowse.Add_Click({
  $d = New-Object System.Windows.Forms.FolderBrowserDialog
  $d.Description = '选择 Minima 安装位置'
  $cur = $txt.Text.Trim().Trim('"')
  if ($cur -ne '' -and (Test-Path -LiteralPath $cur)) { $d.SelectedPath = $cur }
  else { $d.SelectedPath = $env:MINIMA_DEFAULT_DIR }
  if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    $p = $d.SelectedPath
    if ((Split-Path -Leaf $p) -ne 'Minima') { $p = Join-Path $p 'Minima' }
    $txt.Text = $p
  }
})
$form.Add_Shown({ $txt.Focus(); $txt.SelectAll() })
if ($form.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
  $p = $txt.Text.Trim().Trim('"')
  if ($p -ne '') { [Console]::Out.Write($p) }
}
"#;
    let out = run_ps_inline(ps, &["-Sta"])
        .env("MINIMA_DEFAULT_DIR", initial)
        .env("MINIMA_VERSION", VERSION)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let p = text.trim().trim_start_matches('\u{feff}').trim();
    if p.is_empty() {
        None
    } else {
        Some(PathBuf::from(p))
    }
}

/// 读取已安装版本号（用于阻止低版本覆盖高版本）
fn installed_version() -> Option<String> {
    let ps = r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8; (Get-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Minima' -ErrorAction SilentlyContinue).DisplayVersion"#;
    let out = run_ps_inline(ps, &[])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if out.status.success() {
        let text = String::from_utf8_lossy(&out.stdout);
        let p = text.trim().trim_start_matches('\u{feff}').trim();
        if !p.is_empty() {
            return Some(p.to_string());
        }
    }
    None
}

fn parse_version(s: &str) -> Vec<u64> {
    let core = s.trim().trim_start_matches(['v', 'V']);
    core.split(|c: char| !c.is_ascii_digit() && c != '.')
        .next()
        .unwrap_or("")
        .split('.')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect()
}

/// a < b 时返回 true
fn version_lt(a: &str, b: &str) -> bool {
    let (pa, pb) = (parse_version(a), parse_version(b));
    let n = pa.len().max(pb.len());
    for i in 0..n {
        let x = pa.get(i).copied().unwrap_or(0);
        let y = pb.get(i).copied().unwrap_or(0);
        if x != y {
            return x < y;
        }
    }
    false
}

/// 覆盖安装前结束正在运行的 Minima 进程，避免替换程序文件时提示文件被占用
fn stop_running_app() {
    let ps = "Get-Process -Name 'Minima' -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $PID } | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 500";
    let _ = run_ps_inline(ps, &[])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

/// 写入文件，文件短暂被占用时自动重试
fn write_file_retry(dest: &Path, data: &[u8]) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..20 {
        match fs::write(dest, data) {
            Ok(_) => return Ok(()),
            Err(e) => {
                last = e.to_string();
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
    }
    Err(last)
}

/// 读取已安装版本的安装目录（升级/覆盖安装时沿用原位置）
fn existing_install_dir() -> Option<PathBuf> {
    let ps = r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8; (Get-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Minima' -ErrorAction SilentlyContinue).InstallLocation"#;
    let out = run_ps_inline(ps, &[])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if out.status.success() {
        let text = String::from_utf8_lossy(&out.stdout);
        let p = text.trim().trim_start_matches('\u{feff}').trim();
        if !p.is_empty() {
            let dir = PathBuf::from(p);
            if dir.join("Minima.exe").exists() {
                return Some(dir);
            }
        }
    }
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        let dir = PathBuf::from(local).join("Programs").join("Minima");
        if dir.join("Minima.exe").exists() {
            return Some(dir);
        }
    }
    None
}

fn rd_u32(buf: &[u8], p: &mut usize) -> Result<u32, String> {
    if *p + 4 > buf.len() {
        return Err("安装包数据损坏".into());
    }
    let v = u32::from_le_bytes(buf[*p..*p + 4].try_into().unwrap());
    *p += 4;
    Ok(v)
}

fn create_shortcuts(install_dir: &Path, exe_path: &Path) -> Result<(), String> {
    let ps = r#"
$dir = $env:MINIMA_DIR
$exe = $env:MINIMA_EXE
$ver = $env:MINIMA_VERSION
$ws = New-Object -ComObject WScript.Shell
$desktop = [Environment]::GetFolderPath('Desktop')
$programs = [Environment]::GetFolderPath('Programs')
foreach ($lnkPath in @((Join-Path $desktop 'Minima.lnk'), (Join-Path $programs 'Minima.lnk'))) {
  $sc = $ws.CreateShortcut($lnkPath)
  $sc.TargetPath = $exe
  $sc.WorkingDirectory = $dir
  $sc.IconLocation = ($exe + ',0')
  $sc.Description = 'Minima 控制台'
  $sc.Save()
}
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Minima'
New-Item -Path $key -Force | Out-Null
Set-ItemProperty -Path $key -Name DisplayName -Value 'Minima 控制台'
Set-ItemProperty -Path $key -Name DisplayVersion -Value $ver
Set-ItemProperty -Path $key -Name Publisher -Value '微生 / smallest'
Set-ItemProperty -Path $key -Name InstallLocation -Value $dir
Set-ItemProperty -Path $key -Name DisplayIcon -Value $exe
Set-ItemProperty -Path $key -Name UninstallString -Value (($env:SystemRoot + '\System32\WindowsPowerShell\v1.0\powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "') + (Join-Path $dir 'uninstall.ps1') + '"')
Set-ItemProperty -Path $key -Name NoModify -Value 1 -Type DWord
Set-ItemProperty -Path $key -Name NoRepair -Value 1 -Type DWord
"#;
    let status = run_ps_inline(ps, &[])
        .env("MINIMA_DIR", install_dir)
        .env("MINIMA_EXE", exe_path)
        .env("MINIMA_VERSION", VERSION)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("创建快捷方式失败：{e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("创建快捷方式或卸载信息失败".into())
    }
}

fn run() -> Result<bool, String> {
    let exe = env::current_exe().map_err(|e| format!("无法获取安装包路径：{e}"))?;
    let mut file = File::open(&exe).map_err(|e| format!("无法读取安装包：{e}"))?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    if len < 18 {
        return Err("安装包不完整".into());
    }
    file.seek(SeekFrom::End(-18)).map_err(|e| e.to_string())?;
    let mut tail = [0u8; 18];
    file.read_exact(&mut tail).map_err(|e| e.to_string())?;
    if &tail[..10] != MAGIC {
        return Err("安装包格式无效，请重新下载".into());
    }
    let offset = u64::from_le_bytes(tail[10..18].try_into().unwrap());
    if offset >= len - 18 {
        return Err("安装包数据损坏".into());
    }
    let payload_len = (len - 18 - offset) as usize;
    file.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    let mut payload = vec![0u8; payload_len];
    file.read_exact(&mut payload).map_err(|e| e.to_string())?;

    let mut p = 0usize;
    let count = rd_u32(&payload, &mut p)?;
    // 低版本不允许覆盖安装高版本
    if let Some(installed) = installed_version() {
        if version_lt(VERSION, &installed) {
            msgbox(&format!(
                "已安装更高版本的 Minima 控制台（v{}），\n当前安装包为 v{}，不允许覆盖安装更低版本。",
                installed, VERSION
            ));
            return Ok(false);
        }
    }
    // 首次安装默认推荐当前用户目录；已安装时默认沿用原位置，均可在窗口中修改或浏览选择
    let local = env::var_os("LOCALAPPDATA").ok_or("未找到 LOCALAPPDATA 目录")?;
    let default_dir = PathBuf::from(local).join("Programs").join("Minima");
    let initial = existing_install_dir().unwrap_or(default_dir);
    let install_dir = match pick_install_folder(&initial) {
        Some(p) => p,
        None => return Ok(false),
    };
    fs::create_dir_all(&install_dir).map_err(|e| format!("无法创建安装目录：{e}"))?;

    // 覆盖安装前自动结束正在运行的旧进程，避免提示进程正在运行或文件被占用
    stop_running_app();

    let mut main_exe: Option<PathBuf> = None;
    for _ in 0..count {
        let name_len = rd_u32(&payload, &mut p)? as usize;
        if p + name_len > payload.len() {
            return Err("安装包数据损坏".into());
        }
        let name = String::from_utf8_lossy(&payload[p..p + name_len]).to_string();
        p += name_len;
        let data_len = rd_u32(&payload, &mut p)? as usize;
        if p + data_len > payload.len() {
            return Err("安装包数据损坏".into());
        }
        let data = &payload[p..p + data_len];
        p += data_len;
        let safe: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            .collect();
        if safe.is_empty() || safe.starts_with('.') {
            continue;
        }
        let dest = install_dir.join(&safe);
        write_file_retry(&dest, data).map_err(|e| format!("写入 {safe} 失败：{e}"))?;
        if safe.eq_ignore_ascii_case("Minima.exe") {
            main_exe = Some(dest);
        }
    }
    let exe_path = main_exe.ok_or("安装包缺少 Minima.exe")?;
    create_shortcuts(&install_dir, &exe_path)?;
    Command::new(&exe_path)
        .current_dir(&install_dir)
        .spawn()
        .map_err(|e| format!("启动 Minima 失败：{e}"))?;
    Ok(true)
}

fn main() {
    if !is_admin() {
        match relaunch_as_admin() {
            Ok(()) => return,
            Err(e) => {
                msgbox(&format!("Minima 安装失败：\n\n{e}"));
                return;
            }
        }
    }
    match run() {
        Ok(_) => {}
        Err(e) => msgbox(&format!("Minima 安装失败：\n\n{e}")),
    }
}
