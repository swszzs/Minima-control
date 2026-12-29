#requires -Version 5.1
<#
.SYNOPSIS
  打包 Minima：构建前端与 Rust 程序，生成 exe、安装包与 latest.json。

.PARAMETER Version
  版本号，默认读取 Cargo.toml。

.PARAMETER VersionCode
  版本代码（用于更新比较），默认读取 src/update.rs 的 APP_VERSION_CODE。

.PARAMETER PkgUrlBase
  更新包下载地址前缀，最终 pkg_url = <PkgUrlBase>/Minima_<Version>.exe。

.PARAMETER OutDir
  输出目录，默认 <项目根目录>\dist。

.PARAMETER SkipBuild
  跳过 npm build 与 cargo build，仅复用已有产物重新打包。

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\package.ps1
  powershell -ExecutionPolicy Bypass -File scripts\package.ps1 -Version 0.1.0 -VersionCode 20304 -PkgUrlBase <更新包地址前缀>
#>
param(
  [string]$Version = "",
  [int]$VersionCode = 0,
  [string]$PkgUrlBase = "",
  [string]$OutDir = "",
  [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $OutDir) { $OutDir = Join-Path $root "dist" }
$OutDir = [IO.Path]::GetFullPath($OutDir)

if (-not $Version) {
  $cargoToml = Get-Content (Join-Path $root "Cargo.toml") -Raw
  if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') { $Version = $Matches[1] } else { throw "无法从 Cargo.toml 读取版本号" }
}
$updateRs = Get-Content (Join-Path $root "src\update.rs") -Raw
$codeFromSrc = 0
if ($updateRs -match 'APP_VERSION_CODE:\s*u64\s*=\s*(\d+)') { $codeFromSrc = [int]$Matches[1] }
if ($VersionCode -le 0) {
  if ($codeFromSrc -le 0) { throw "无法读取 APP_VERSION_CODE" }
  $VersionCode = $codeFromSrc
} elseif ($codeFromSrc -gt 0 -and $VersionCode -ne $codeFromSrc) {
  Write-Warning "参数 VersionCode=$VersionCode 与 src/update.rs 中的 APP_VERSION_CODE=$codeFromSrc 不一致，请确认客户端版本号。"
}

$builtinBase = $false
if (-not $PkgUrlBase) {
  # 私有下载前缀不在此明文保存，按与客户端一致的编码规则解码
  $key = 0x5A, 0x3C, 0x91, 0x27, 0xE4, 0x6B, 0xD2
  $hex = '3257db0aebca47aca7e9629f6c369b971b06a94891a2fb39a38f28e44ae050896ae0be080c'
  $raw = New-Object byte[] ($hex.Length / 2)
  for ($i = 0; $i -lt $raw.Length; $i++) {
    $b = [Convert]::ToByte($hex.Substring($i * 2, 2), 16)
    $raw[$i] = [byte]($b -bxor $key[$i % $key.Length] -bxor (($i * 31) -band 0xFF))
  }
  $PkgUrlBase = [Text.Encoding]::UTF8.GetString($raw)
  $builtinBase = $true
}
$PkgUrlBase = $PkgUrlBase.TrimEnd('/')
Write-Host "== Minima 打包 ==" -ForegroundColor Cyan
Write-Host "版本: $Version (version_code=$VersionCode)"
if ($builtinBase) { Write-Host "更新地址前缀: 内置私有地址（已隐藏）" } else { Write-Host "更新地址前缀: 自定义地址（已隐藏）" }
Write-Host "输出目录: $OutDir"

# 工具链 PATH
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
$mingwCandidates = @(
  (Join-Path $env:USERPROFILE ".tools\mingw64\mingw64\bin"),
  "C:\msys64\mingw64\bin",
  "C:\mingw64\bin",
  "C:\TDM-GCC-64\bin"
)
$mingwBin = $mingwCandidates | Where-Object { Test-Path (Join-Path $_ "gcc.exe") } | Select-Object -First 1
$env:Path = "$cargoBin;" + $(if ($mingwBin) { "$mingwBin;" } else { "" }) + $env:Path
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw "未找到 cargo，请先安装 Rust 工具链" }

# 使用 ASCII 路径作为 target 目录，避免中文路径导致 GNU 链接器失败
# 若外部（如 CI）已指定 CARGO_TARGET_DIR，则沿用，避免产物路径不一致
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $env:USERPROFILE ".cache\minima-target" }
$env:CARGO_TARGET_DIR = $targetDir

if (-not $SkipBuild) {
  Write-Host "`n[1/4] 构建前端..." -ForegroundColor Cyan
  $uiDir = Join-Path $root "ui"
  $webDir = Join-Path $uiDir "web"
  if (Test-Path $webDir) {
    & attrib.exe -R "$webDir\*" /S /D 2>$null | Out-Null
    Remove-Item -Recurse -Force $webDir -ErrorAction SilentlyContinue
    if (Test-Path $webDir) {
      # OneDrive 占位文件可能导致旧构建目录无法直接删除，改为重命名后再让 Vite 重新创建
      $staleWeb = Join-Path $uiDir ("web_stale_" + (Get-Date -Format 'yyyyMMddHHmmss'))
      try {
        [IO.Directory]::Move($webDir, $staleWeb)
        Write-Host "旧前端构建目录无法删除，已重命名为 $staleWeb" -ForegroundColor Yellow
      } catch {
        Write-Warning "无法清理旧前端构建目录：$($_.Exception.Message)"
      }
    }
  }
  Push-Location $uiDir
  try {
    & npm run build
    if ($LASTEXITCODE -ne 0) { throw "前端构建失败" }
  } finally {
    Pop-Location
  }

  Write-Host "`n[2/4] 构建 Rust 程序 (release)..." -ForegroundColor Cyan
  Push-Location $root
  try {
    & cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "Rust 构建失败" }
  } finally {
    Pop-Location
  }
} else {
  Write-Host "`n[1-2/4] 跳过前端与 Rust 构建（-SkipBuild）" -ForegroundColor Yellow
}

$builtExe = Join-Path $targetDir "release\Minima.exe"
if (-not (Test-Path $builtExe)) { throw "未找到构建产物：$builtExe" }
$dllPath = Join-Path $root "assets\WebView2Loader.dll"
if (-not (Test-Path $dllPath)) {
  $dllPath = Join-Path $root "release\WebView2Loader.dll"
}
if (-not (Test-Path $dllPath)) { throw "未找到 WebView2Loader.dll" }

Write-Host "`n[3/4] 整理输出与生成安装包..." -ForegroundColor Cyan
if (-not (Test-Path $OutDir)) { New-Item -ItemType Directory -Path $OutDir -Force | Out-Null }
# dist 仅保留更新包、安装包与 latest.json
Get-ChildItem -LiteralPath $OutDir -File -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
$updatePkg = Join-Path $OutDir "Minima_$Version.exe"
Copy-Item $builtExe $updatePkg -Force

# 编译安装器 stub（使用 ASCII 输出目录）
$stubExe = Join-Path $targetDir "minima_setup_stub.exe"
$stubSrc = Join-Path $root "installer\stub.rs"

# 安装包同样要有产品名与版本资源：签名对象缺少元数据会被拒绝
$setupRc = Join-Path $targetDir "minima_setup.rc"
$verNums = @()
foreach ($p in ($Version.Split('.') + @('0', '0', '0', '0'))) {
  if ($verNums.Count -ge 4) { break }
  $n = 0
  [void][int]::TryParse(($p -replace '\D', ''), [ref]$n)
  $verNums += $n
}
$setupRcText = @"
1 VERSIONINFO
FILEVERSION $($verNums -join ',')
PRODUCTVERSION $($verNums -join ',')
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Minima"
      VALUE "FileDescription", "Minima Setup - Windows 11 Performance Console"
      VALUE "FileVersion", "$Version"
      VALUE "InternalName", "MinimaSetup"
      VALUE "LegalCopyright", "MIT License"
      VALUE "OriginalFilename", "MinimaSetup.exe"
      VALUE "ProductName", "Minima Setup"
      VALUE "ProductVersion", "$Version"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"@
Set-Content -LiteralPath $setupRc -Value $setupRcText -Encoding ascii

$hostTriple = ((& rustc -vV | Select-String '^host:').ToString() -split ':', 2)[1].Trim()
$linkArgs = @()
if ($hostTriple -match 'gnu$' -and $mingwBin -and (Test-Path (Join-Path $mingwBin "windres.exe"))) {
  $resObj = Join-Path $targetDir "minima_setup_res.o"
  & (Join-Path $mingwBin "windres.exe") -i $setupRc -o $resObj 2>$null
  if ($LASTEXITCODE -eq 0) { $linkArgs = @("-C", "link-arg=$resObj") } else { Write-Warning "安装包版本资源编译失败，安装包将不带版本信息" }
} elseif ($hostTriple -match 'msvc$') {
  $resFile = Join-Path $targetDir "minima_setup.res"
  # rc.exe 默认不在 PATH 中（VS 开发者环境才会注入），这里依次尝试常见位置
  $rcExe = $null
  $rcCmd = Get-Command rc.exe -ErrorAction SilentlyContinue
  if ($rcCmd) { $rcExe = $rcCmd.Source }
  if (-not $rcExe) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
      $vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
      if ($vsPath) {
        $msvcRoot = Join-Path $vsPath "VC\Tools\MSVC"
        if (Test-Path $msvcRoot) {
          $latest = Get-ChildItem $msvcRoot -Directory | Sort-Object Name -Descending | Select-Object -First 1
          if ($latest) {
            foreach ($arch in @("Hostx64\x64", "Hostx64\x86", "Hostx86\x64")) {
              $cand = Join-Path $latest.FullName ("bin\" + $arch + "\rc.exe")
              if (Test-Path $cand) { $rcExe = $cand; break }
            }
          }
        }
      }
    }
  }
  if (-not $rcExe) {
    $sdkRoot = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
    if (Test-Path $sdkRoot) {
      $sdkVer = Get-ChildItem $sdkRoot -Directory | Where-Object { $_.Name -match '^\d+\.' } | Sort-Object Name -Descending | Select-Object -First 1
      if ($sdkVer) {
        foreach ($arch in @("x64", "x86")) {
          $cand = Join-Path $sdkVer.FullName "$arch\rc.exe"
          if (Test-Path $cand) { $rcExe = $cand; break }
        }
      }
    }
  }
  if ($rcExe) {
    Write-Host "版本资源编译器: $rcExe"
    & $rcExe /nologo /fo $resFile $setupRc 2>&1 | Out-Null
    if ($LASTEXITCODE -eq 0) {
      $linkArgs = @("-C", "link-arg=$resFile")
    } else {
      Write-Warning "rc.exe 编译版本资源失败，安装包将不带版本信息"
    }
  } else {
    Write-Warning "未找到 rc.exe，安装包将不带版本信息"
  }
}

$env:MINIMA_VERSION = $Version
& rustc --edition 2021 -O -C panic=abort -C strip=symbols @linkArgs $stubSrc -o $stubExe
if ($LASTEXITCODE -ne 0) { throw "安装器 stub 编译失败" }
Remove-Item Env:\MINIMA_VERSION -ErrorAction SilentlyContinue

# 生成自解压安装包：stub + 文件负载 + 页脚（MAGIC + 负载偏移）
$setupPath = Join-Path $OutDir "MinimaSetup.exe"
$stubBytes = [IO.File]::ReadAllBytes($stubExe)
$payloadFiles = @(
  @{ Name = "Minima.exe"; Path = $builtExe },
  @{ Name = "WebView2Loader.dll"; Path = $dllPath },
  @{ Name = "uninstall.ps1"; Path = (Join-Path $root "installer\uninstall.ps1") }
)
$fs = [IO.File]::Create($setupPath)
$bw = New-Object IO.BinaryWriter($fs)
try {
  $bw.Write($stubBytes)
  $payloadOffset = [uint64]$stubBytes.Length
  $bw.Write([uint32]$payloadFiles.Count)
  foreach ($f in $payloadFiles) {
    $nameBytes = [Text.Encoding]::UTF8.GetBytes($f.Name)
    $data = [IO.File]::ReadAllBytes($f.Path)
    $bw.Write([uint32]$nameBytes.Length)
    $bw.Write($nameBytes)
    $bw.Write([uint32]$data.Length)
    $bw.Write($data)
  }
  $bw.Write([Text.Encoding]::ASCII.GetBytes("MINIMAPKG1"))
  $bw.Write([uint64]$payloadOffset)
  $bw.Flush()
} finally {
  $bw.Close()
  $fs.Close()
}

Write-Host "`n[4/4] 生成更新清单 latest.json..." -ForegroundColor Cyan
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $updatePkg).Hash.ToLowerInvariant()
$size = (Get-Item -LiteralPath $updatePkg).Length
$releaseTime = (Get-Date).ToString("yyyy-MM-ddTHH:mm:sszzz")
$pkgUrl = "$PkgUrlBase/Minima_$Version.exe"
$jsonPath = Join-Path $OutDir "latest.json"

function ConvertTo-JsonString([string]$s) {
  return $s.Replace('\', '\\').Replace('"', '\"').Replace("`r", '').Replace("`n", '\n')
}

$notesFile = Join-Path $root "scripts\release_notes.txt"
$notes = @()
if (Test-Path $notesFile) {
  $notes = @(Get-Content -LiteralPath $notesFile -Encoding UTF8 | ForEach-Object { $_.Trim() } | Where-Object { $_ -ne '' })
}
$notesBlock = "[]"
if ($notes.Count -gt 0) {
  $lines = $notes | ForEach-Object { '    "' + (ConvertTo-JsonString $_) + '"' }
  $notesBlock = "[`n" + ($lines -join ",`n") + "`n  ]"
}

$json = @"
{
  "version": "$Version",
  "version_code": $VersionCode,
  "pkg_url": "$pkgUrl",
  "sha256": "$hash",
  "size": $size,
  "release_time": "$releaseTime",
  "notes": $notesBlock
}
"@
[IO.File]::WriteAllText($jsonPath, $json, (New-Object Text.UTF8Encoding($false)))

Write-Host "`n打包完成：" -ForegroundColor Green
Get-ChildItem $OutDir -File | Sort-Object Name | ForEach-Object {
  "{0,-32} {1,12:N0} bytes" -f $_.Name, $_.Length
}
Write-Host "`nlatest.json:" -ForegroundColor Cyan
Get-Content $jsonPath
Write-Host "`n提示：dist 仅包含 Minima_$Version.exe（更新包）、MinimaSetup.exe（安装包）与 latest.json；将更新包与 latest.json 上传到配置的更新目录即可支持在线更新。"
