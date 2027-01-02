<div align="center">

# Minima 控制台

**Windows 11 性能与系统优化工具 · Rust + WebView2 原生窗口 · 每一次改动都可还原**

[![Version](https://img.shields.io/badge/version-0.1.18-3fb950?style=flat-square)](https://github.com/swszzs/Minima-control)
[![Platform](https://img.shields.io/badge/platform-Windows%2011%20x64-0078D4?style=flat-square&logo=windows11&logoColor=white)](https://github.com/swszzs/Minima-control)
[![Rust](https://img.shields.io/badge/Rust-2021-000000?style=flat-square&logo=rust&logoColor=white)](https://github.com/swszzs/Minima-control)
[![React](https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=black)](https://github.com/swszzs/Minima-control)
[![Vite](https://img.shields.io/badge/Vite-6-646CFF?style=flat-square&logo=vite&logoColor=white)](https://github.com/swszzs/Minima-control)
[![License](https://img.shields.io/badge/license-MIT-2ea44f?style=flat-square)](LICENSE)
[![Build](https://img.shields.io/github/actions/workflow/status/swszzs/Minima-control/build.yml?style=flat-square&label=build)](https://github.com/swszzs/Minima-control/actions/workflows/build.yml)

**简体中文** · [English](README.en.md)

[**下载**](https://github.com/swszzs/Minima-control/releases/latest) · [功能特性](#功能特性) · [快速开始](#快速开始) · [打包与发布](#打包与发布) · [常见问题](#常见问题)

</div>

> [!IMPORTANT]
> **代码签名**：免费代码签名由 [SignPath.io](https://about.signpath.io/) 提供，证书由 [SignPath Foundation](https://signpath.org/) 签发。<br>
> 各角色分工见 [代码签名策略](CODE_SIGNING_POLICY.md)（[English](CODE_SIGNING_POLICY.en.md)），数据处理方式见 [隐私政策](PRIVACY.md)（[English](PRIVACY.en.md)），第三方组件见 [第三方组件声明](THIRD_PARTY_NOTICES.md)（[English](THIRD_PARTY_NOTICES.en.md)），许可条款见 [MIT License](LICENSE)。

> 把「看性能」「清垃圾」「关后台」「调显卡」「改网络」「管更新」这些散落在任务管理器、注册表、组策略和各家驱动面板里的操作，收拢到一个原生窗口里 —— 并且对每一次系统写入都留下备份与还原记录。

---

## 目录

- [项目简介](#项目简介)
- [功能特性](#功能特性)
- [技术栈](#技术栈)
- [仓库结构](#仓库结构)
- [文档](#文档)
- [环境要求](#环境要求)
- [快速开始](#快速开始)
- [打包与发布](#打包与发布)
- [数据与配置](#数据与配置)
- [自动更新](#自动更新)
- [安全设计](#安全设计)
- [权限、自启与自动更新](#权限自启与自动更新)
- [第三方组件](#第三方组件)
- [常见问题](#常见问题)
- [版本信息](#版本信息)
- [免责声明](#免责声明)
- [许可与合规](#许可与合规)

## 项目简介

Minima 是一个面向 Windows 11 的本地系统调优控制台，纯本地运行、不上报任何数据。仅有的两类出站请求是「检查更新」与「同步游戏识别规则」，细节见 [隐私政策](PRIVACY.md)。

三个设计原则贯穿整个实现：

| 原则 | 落地方式 |
| :--- | :--- |
| **能还原** | 注册表、服务、电源方案、启动项的每次修改都写入 `changes` 表，保留 `before` / `after`，可逐项或一键恢复 |
| **不越界** | 内置页面启用严格 CSP、导航白名单与 IPC 来源校验；调用系统程序统一走 `System32` 绝对路径，不生成临时提权脚本 |
| **不打扰** | 托盘常驻、单实例唤醒；游戏模式自动切换策略，退出时按**原优先级**还原每个进程 |

## 功能特性

### 指挥中心

| 页面 | 能力 |
| :--- | :--- |
| **系统总览** | 系统健康评分（启动项 / 服务 / 隐私 / 性能四维加权）、实时 CPU·GPU·内存·磁盘·网络曲线、场景状态与待还原提醒 |
| **性能监控** | 秒级指标采集、进程级 CPU / 内存排行、FPS 与温度（接 PresentMon）、桌面悬浮窗（位置 / 指标 / 透明度可配，多屏不同缩放比自适应） |
| **游戏模式** | 一键切换：后台进程切 EcoQoS 效率模式、后台内存管控（降低第三方后台进程内存优先级并回收工作集，不挂起不结束进程，退出时恢复原内存优先级）、电源方案切高性能、暂停自动维护、静音通知、前台进程提权；自动识别游戏进程，退出时按原优先级还原 |

### 系统调校

| 页面 | 能力 |
| :--- | :--- |
| **启动管理** | 枚举启动项、自启动服务与驱动，标注风险等级，可切换启停 |
| **系统清理** | 按类别统计并清理临时文件、更新缓存、崩溃转储等；对目录联接（Junction）做越界保护，删除失败如实上报 |
| **精简瘦身** | 卸载 / 禁用预装 UWP 应用（关键组件命中黑名单直接拒绝）；6 项推荐隐私保护：遥测、广告 ID、活动历史、开始菜单推荐、锁屏广告、传递优化 P2P |
| **显卡管理** | 多适配器信息、HAGS 硬件加速 GPU 计划（需重启）、厂商控制面板入口、按程序设置 GPU 偏好、禁用全屏优化（FSO） |
| **内存管理** | 内存占用与提交量、Top 进程、工作集修剪与待机列表清理、磁盘容量概览 |
| **网络优化** | 网卡状态与实测延迟 / 丢包、DNS 预设一键切换（含 IPv6）、TCP 栈调优项（标注风险与是否需要管理员） |
| **更新管理** | 将 Windows 更新暂停至 9999 年并自动续期，Windows 10 / 旧版 Windows 11 额外写入兼容策略；可一键恢复更新并还原原设置 |

### 控制台

| 页面 | 能力 |
| :--- | :--- |
| **软件更新** | 检查更新清单、展示更新说明、下载后校验 SHA-256 与文件大小、安装后启动健康检查，初始化失败自动回滚 |
| **设置还原** | 模块开关（关掉的页面直接从导航隐藏）、开机自启、启动页、危险操作二次确认、自动更新、自动维护周期、规则库与本地数据管理、全部更改的还原管理 |

## 技术栈

```text
后端  Rust 2021
      ├─ wry + tao        直接驱动 WebView2 窗口（不依赖 Tauri 运行时）
      ├─ rusqlite         本地 SQLite（bundled，免装依赖）
      ├─ sysinfo          硬件与进程指标采集
      ├─ windows-sys      直接调 Win32 API（EcoQoS / 服务 / 注册表 / 电源）
      └─ include_dir      把前端产物编译进 exe

前端  React 19 + TypeScript + Vite 6
      ├─ Minima Glyph     自绘双色线性图标集（components/icons.tsx，无第三方图标库）
      └─ 自绘 CSS         无 UI 框架，零运行时样式依赖

打包  embed-resource      管理员清单 + 图标嵌入
      scripts/package.ps1 单文件自解压安装包 + 更新清单
```

## 仓库结构

> 约定：文档中所有路径均以仓库根目录为基准；`path` — 一句话职责说明，与源码内模块注释保持一致。

```text
├─ src/                       Rust 后端（23 个模块）
│  ├─ main.rs                 程序入口：窗口、消息循环、IPC 路由、单实例
│  ├─ commands.rs             IPC 命令分发、事件推送与健康评分
│  ├─ core.rs                 应用配置模型（模块开关 / 悬浮窗 / 游戏策略）与能力探测
│  ├─ state.rs                运行时共享状态
│  ├─ events.rs               应用事件定义与后台事件转发
│  ├─ metrics.rs              性能指标采集（CPU / 内存 / 磁盘 / 网络 / 温度）
│  ├─ processes.rs            进程扫描、EcoQoS 效率模式与后台内存管控接管
│  ├─ game.rs                 游戏识别、游戏模式切换与帧率采集
│  ├─ overlay.rs              桌面悬浮窗
│  ├─ gpu.rs                  显卡信息、HAGS、FSO、GPU 偏好
│  ├─ memory.rs               内存占用、工作集修剪与待机列表清理
│  ├─ network.rs              网卡、DNS 预设与 TCP 栈调优
│  ├─ startup.rs              启动项、服务与驱动管理
│  ├─ cleanup.rs              清理规则与安全删除
│  ├─ debloat.rs              预装应用卸载与隐私项
│  ├─ winupdate.rs            Windows 更新暂停与恢复
│  ├─ update.rs               软件更新检查、校验与回滚
│  ├─ rules.rs                规则库加载、云端同步与本地缓存
│  ├─ endpoints.rs            内置私有端点（编码保存，运行时解码；不在文档或界面出现）
│  ├─ db.rs                   本地 SQLite：设置、更改记录、会话、日志
│  ├─ tray.rs                 托盘图标与单实例唤醒
│  ├─ winreg.rs               注册表读写封装
│  └─ util.rs                 路径、注册表、HTTP、提权等公共工具
├─ ui/                        前端
│  ├─ index.html              开发入口页
│  ├─ package.json            前端依赖与脚本（dev / build）
│  ├─ tsconfig.json           TypeScript 配置
│  ├─ vite.config.ts          Vite 配置（产物输出到 ui/web，并预压缩生成 ui/web-embed）
│  ├─ src/
│  │  ├─ main.tsx             React 入口
│  │  ├─ App.tsx              根组件：导航、页面路由与全局状态
│  │  ├─ api.ts               前端调用后端的 IPC 封装
│  │  ├─ ctx.ts               React 上下文
│  │  ├─ format.ts            格式化工具
│  │  ├─ mock.ts              浏览器预览用的模拟后端
│  │  ├─ types.ts             前后端共享类型定义
│  │  ├─ styles.css           全局样式
│  │  ├─ components/          通用组件（Logo / 图标集 / 图表 / UI 基础件；图标为自绘 icons.tsx）
│  │  └─ pages/               12 个功能页面
│  ├─ web/                    前端构建产物，供预览 / 调试（由 npm run build 生成）
│  └─ web-embed/              预压缩的前端产物（.z），被 include_dir 嵌入 exe（构建时自动生成）
├─ rules/                     示例规则集（apps.json / games.json / services.json；运行时规则从云端同步）
├─ assets/                    minima.ico、PresentMon.exe、WebView2Loader.dll
├─ installer/
│  ├─ stub.rs                 自解压安装器 stub
│  └─ uninstall.ps1           卸载脚本（清理自启任务、快捷方式、注册表项与用户数据）
├─ scripts/
│  ├─ package.ps1             打包脚本：构建前端与后端、生成安装包与更新清单
│  ├─ release_notes.txt       更新说明（每行一条）
│  ├─ gen_icon.py             生成应用图标 assets/minima.ico
│  └─ theme_replace.py        界面配色替换工具
├─ .github/workflows/
│  ├─ build.yml               CI：推送 / PR 时构建并校验版本元数据
│  └─ release.yml             CI：推送 v* 标签时构建、提交签名并发布 Release
├─ .githooks/pre-commit       提交前敏感信息检查钩子（启用：git config core.hooksPath .githooks）
├─ .gitignore                 忽略 target / dist / release / node_modules / 日志 / 本地数据库等
├─ build.rs                   编译期嵌入管理员清单、图标与版本资源
├─ Cargo.toml / Cargo.lock    Rust 依赖与版本定义
├─ LICENSE                    MIT 许可
├─ README.md / README.en.md   项目说明（中文 / English）
├─ PRIVACY.md / .en.md        隐私政策（中文 / English）
├─ CODE_SIGNING_POLICY.md / .en.md  代码签名策略（中文 / English）
└─ THIRD_PARTY_NOTICES.md / .en.md  第三方组件声明（中文 / English）
```

## 文档

每种文档提供中文（默认文件）与英文（`*.en.md`）两个版本，内容一一对应：

| 文档 | 中文 | English | 内容 |
| :--- | :--- | :--- | :--- |
| 项目说明 | [README.md](README.md) | [README.en.md](README.en.md) | 功能、构建、打包与权限说明 |
| 隐私政策 | [PRIVACY.md](PRIVACY.md) | [PRIVACY.en.md](PRIVACY.en.md) | 出站请求与本地数据说明 |
| 代码签名策略 | [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) | [CODE_SIGNING_POLICY.en.md](CODE_SIGNING_POLICY.en.md) | 签名范围、角色与校验方法 |
| 第三方组件 | [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) | [THIRD_PARTY_NOTICES.en.md](THIRD_PARTY_NOTICES.en.md) | 第三方组件、版本与许可 |
| 许可 | [LICENSE](LICENSE) | — | MIT 许可 |

## 环境要求

| 依赖 | 版本 / 说明 |
| :--- | :--- |
| Windows 11 x64 | 目标系统（Win10 未适配） |
| Rust | stable 工具链，GNU 或 MSVC 均可 |
| MinGW-w64 | GNU 工具链需要 `gcc.exe`；脚本自动探测 `~/.tools/mingw64`、`C:\msys64\mingw64` 等位置 |
| Node.js | 18 及以上，用于构建前端 |
| WebView2 Runtime | Windows 11 一般已内置 |

## 快速开始

```powershell
# 1. 前端依赖
cd ui
npm install
npm run dev          # http://127.0.0.1:5183 ，浏览器里用 mock 数据预览界面

# 2. 后端（管理员终端，构建期需写注册表与 WebView2 资源）
cd ..
cargo build
cargo run
```

> [!IMPORTANT]
> `ui` 的 `npm run build` 会先跑 `tsc --noEmit` 再 `vite build`，输出到 `ui/web`，并自动预压缩为 `ui/web-embed`；Rust 侧通过 `include_dir` 内嵌压缩产物、请求时解压返回。**改完前端必须重新 `cargo build`**，只刷新窗口是看不到变化的。

## 打包与发布

```powershell
# 完整流程：构建前端 → 构建 Rust → 生成安装包 → 生成更新清单
powershell -ExecutionPolicy Bypass -File scripts\package.ps1

# 指定版本与更新包地址前缀（前缀由维护者私有保存，不写入仓库）
powershell -ExecutionPolicy Bypass -File scripts\package.ps1 `
  -Version 0.1.18 `
  -VersionCode 20322 `
  -PkgUrlBase <更新包地址前缀>

# 只重新打包，复用已有产物
powershell -ExecutionPolicy Bypass -File scripts\package.ps1 -SkipBuild
```

产物输出到 `dist/`（已在 `.gitignore` 中忽略）：

| 文件 | 用途 |
| :--- | :--- |
| `Minima_<版本>.exe` | 更新包，供客户端在线更新下载 |
| `MinimaSetup.exe` | 自解压安装包（stub + 负载 + `MINIMAPKG1` 页脚） |
| `latest.json` | 更新清单：`version`、`version_code`、`pkg_url`、`sha256`、`size`、`release_time`、`notes` |

正式版本只从 [GitHub Releases](https://github.com/swszzs/Minima-control/releases) 分发，仓库内不提交任何 `dist` 产物。分发文件说明：

| 文件 | 说明 |
| :--- | :--- |
| `MinimaSetup.exe` | 安装包（自解压，含卸载脚本） |
| `Minima_<版本>.exe` | 主程序，也是自动更新的下载对象（运行时需与安装目录中的 `WebView2Loader.dll` 同目录） |
| `latest.json` | 更新清单，客户端启动时读取 |
| `SHA256SUMS.txt` | 上述文件的 SHA-256 校验值 |

安装与升级前建议先核对哈希与签名：

```powershell
Get-FileHash .\Minima_0.1.18.exe -Algorithm SHA256
Get-AuthenticodeSignature .\Minima_0.1.18.exe | Format-List Status, SignerCertificate
```

签名由 CI 从本仓库源码构建后提交 [SignPath](https://signpath.org/) 逐版本人工审批签发；未通过签名的构建不会发布。详见 [代码签名策略](CODE_SIGNING_POLICY.md)。

## 数据与配置

| 路径 | 内容 |
| :--- | :--- |
| `%LOCALAPPDATA%\Minima\` | 本地 SQLite（设置、更改记录、游戏会话、日志） |
| `%LOCALAPPDATA%\Minima\rules\` | `game.json` / `apps.json` / `services.json`，首次启动自动从云端下载，可在「设置还原 → 规则库与本地数据」管理 |

从旧版升级时，若 `Minima\` 不存在，会自动把 `%LOCALAPPDATA%\NexusControl\` 的内容复制过来。

## 自动更新

```text
启动
 └─ 静默拉取更新清单（HTTPS，同域）
     └─ version_code > 本机 APP_VERSION_CODE ? 有新版本
         ├─ 下载更新包 → 校验 size + SHA-256 → 安装
         └─ 重启后启动健康检查 → 界面初始化失败则自动回滚到上一版本
```

- 版本比较用独立的 `version_code`，与语义化版本号解耦
- 更新清单地址与校验值都在后端读取，**不接受界面传入的地址或哈希**
- 只有用户显式开启「自动更新」才会自动下载安装，否则仅在界面提示

## 安全设计

| 面向 | 措施 |
| :--- | :--- |
| 权限 | 默认 `requireAdministrator` 清单；构建期可用 `MINIMA_TEST_NO_MANIFEST=1` 临时降为 `asInvoker`（仅测试）。提权必要性、自启任务与关闭方式见 [权限、自启与自动更新](#权限自启与自动更新) |
| 界面 | 严格 CSP、导航白名单、IPC 来源校验，不加载任何远程内容 |
| 系统调用 | 统一走 `System32` 绝对路径，不落地临时提权脚本 |
| 数据 | 所有写入本地 SQLite，不联网上报；仅更新检查与游戏规则同步为出站请求 |
| 地址 | 更新源、规则同步源、下载前缀均编码保存在 `src/endpoints.rs`，不在源码注释、文档、界面或日志中以明文出现 |

## 权限、自启与自动更新

这一节把程序会以高权限做的**全部**事情列清楚，包括默认值和关闭方法。没有隐藏行为：除下表所列，Minima 不会创建服务、不会驻留后台驱动、不会预装卸载器之外的其他组件。

### 为什么需要管理员权限

Minima 修改的是**机器级**设置，这些位置普通权限写不了：

| 操作 | 需要提权的目标位置 |
| :--- | :--- |
| 电源方案、核心停放、处理器性能 | `HKLM\SYSTEM\CurrentControlSet\Control\Power` |
| 启动项、服务启停与启动类型 | `HKLM\SYSTEM\CurrentControlSet\Services`、计划任务库 |
| 预装应用移除、系统清理范围判定 | 系统组件目录与 `HKLM` 软件配置单元 |
| 网络参数（TCP 全局参数、DNS） | `HKLM\SYSTEM\CurrentControlSet\Services\Tcpip` |
| 显卡相关注册表项 | `HKLM\SYSTEM\CurrentControlSet\Control\Class` |
| Windows 更新暂停 | `HKLM\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings`、`HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU` |

因此可执行文件的清单声明 `requireAdministrator`，**从资源管理器或安装包首次启动时一定会弹出 UAC**，没点「是」程序不运行。

### 行为清单（含默认值）

| 行为 | 触发条件 | 默认状态 | 如何关闭 / 撤销 |
| :--- | :--- | :--- | :--- |
| 请求管理员权限（UAC 弹窗） | 每次手动启动 | 必有 | 无法关闭，程序必须提权才能工作 |
| 登录自启：计划任务 `Minima`（`RunLevel=Highest`，`LogonType=Interactive`） | 用户登录时 | **开启** | 设置页关闭「开机自启」（任务会被删除）；或手动在「任务计划程序」删除名为 `Minima` 的任务 |
| 以最高权限静默启动（自启任务带来的效果，**不再弹 UAC**） | 由上一行的任务触发 | 随自启开启 | 关闭开机自启即消除 |
| 检查更新（`HTTPS GET` 单一固定地址） | 启动后 | 开启（仅检查并提示，不自动安装） | 断网使用即可避免该请求；自动下载安装默认关闭，可在「软件更新」页开启 |
| 同步游戏识别规则（`HTTPS GET` 单一内置固定地址） | 启动后及每 6 小时 | 开启（仅当云端 `version` 更高时覆盖内置规则，保留自定义规则） | 断网使用即可避免该请求；也可在「设置还原 → 规则库」手动点击「检查规则更新」 |
| 下载更新包并替换自身 | 用户手动点「安装」；或用户主动开启「自动更新」后 | **关闭**（默认只提示有新版本） | 保持关闭即可，更新需手动确认 |
| 释放并运行 `PresentMon.exe` 采集帧率 | 打开游戏页并开始采集时 | 按需 | 关闭帧率采集；文件位于 `%LOCALAPPDATA%\Minima\tools\`，可随时删除 |
| 修改系统设置 | 用户点击具体优化项 | — | 每项都有确认弹窗；所有改动写入 `changes` 表，可逐项或一键还原 |

> [!NOTE]
> 关于「不隐瞒程序行为」：自启任务以最高权限静默启动，是 Minima 权限模型里最需要透明的一条。如果你不需要登录即启动，请在设置页关掉「开机自启」，任务会被直接删除，不留残余。

### 更新包如何校验

更新链路的四道检查（顺序执行，任一不过即中止）：

1. **清单走 HTTPS**：内置私有固定地址（编码保存在后端，不在源码、文档或界面明文出现），经 TLS 传输，**不接受界面或清单传入的新地址**
2. **字段白名单校验**：`version` / `version_code` / `pkg_url` 必须存在；`sha256` 必须是 64 位十六进制；`size` 必须落在 1 B – 256 MB
3. **同域限制**：更新包的域名必须与清单域名完全一致，清单指向 `example.com` 之类的外部地址会直接拒绝
4. **完整性校验**：下载后先比字节数，再比 SHA-256；不一致即中止，绝不执行

替换过程同样可回滚：旧程序先备份为 `Minima.exe.bak`，新版本启动后必须写出健康探针文件，否则自动回滚到旧版本；更新目录 `%LOCALAPPDATA%\Minima\updates\` 在成功后清理。全程用内存中的 `EncodedCommand` 执行，不落地可被预写的 `.ps1` 脚本。

**当前保证的边界（如实说明）**：现阶段的校验是「TLS + 同域 + 尺寸 + SHA-256」，**尚不包含 Authenticode 签名验证**，清单本身也未做数字签名。也就是说，信任锚点目前是你的设备和内置更新服务域名。取得 SignPath 证书后，更新器会增加「更新包签名者必须是 SignPath Foundation 签发的预期主体」这一道校验，届时本段会同步更新。

## 第三方组件

| 组件 | 用途 | 说明 |
| :--- | :--- | :--- |
| `assets/PresentMon.exe` | 采集游戏帧率与呈现延迟 | Intel PresentMon 2.6.1，MIT |
| `assets/WebView2Loader.dll` | WebView2 加载器 | Microsoft 可分发组件（Microsoft WebView2 SDK） |

版本、许可与分发方式（含 Rust / npm 依赖）的完整清单见 [第三方组件声明](THIRD_PARTY_NOTICES.md)。上述上游二进制不在本项目签名范围内。

## 常见问题

<details>
<summary><b>编译在链接阶段失败 / 报 GNU 链接器错误</b></summary>

项目路径含中文或空格时，GNU 链接器可能失败。打包脚本已把 `CARGO_TARGET_DIR` 指向纯 ASCII 路径，手动构建时建议同样设置：

```powershell
$env:CARGO_TARGET_DIR = "$env:USERPROFILE\.cache\minima-target"
```
</details>

<details>
<summary><b>提示缺少 WebView2Loader.dll</b></summary>

它在 `assets/` 中，安装时随 exe 释放到同目录。单独把 `Minima.exe` 拷到别处会启动失败。
</details>

<details>
<summary><b>窗口最小 1180×740，小屏放不下</b></summary>

窗口会按主屏尺寸与 DPI 动态计算初始尺寸并居中，1366×768 与高缩放环境同样可用；1180×740 是下限保护。
</details>

<details>
<summary><b>点了关闭但进程还在</b></summary>

关闭按钮是隐藏到托盘。要真正退出，用托盘菜单里的「退出 Minima」，或在「设置还原」中关闭开机自启后重启。
</details>

<details>
<summary><b>改了前端，客户端里没变化</b></summary>

前端产物被编译进 `Minima.exe`，需要重新 `cargo build`（或直接跑 `scripts\package.ps1`）才会更新。
</details>

## 版本信息

| 项目 | 值 |
| :--- | :--- |
| 应用版本 | `0.1.18` |
| 版本代码 | `20322` |
| 最低系统 | Windows 11 x64 |

## 免责声明

本工具会修改系统注册表、服务、电源方案与网络配置。所有更改都保留还原记录，但仍建议在操作前创建系统还原点，并先在非生产环境验证。使用本工具造成的系统异常与数据损失由使用者自行承担。

## 许可与合规

| 文档 | 内容 |
| :--- | :--- |
| [LICENSE](LICENSE) | MIT 许可 |
| [PRIVACY.md](PRIVACY.md) | 隐私政策：出站请求仅为更新检查与游戏规则同步 |
| [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) | 代码签名策略、团队角色、产物校验方法 |
| [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) | 第三方组件与许可 |

卸载方式：优先在 Windows「已安装的应用」中卸载（会调用程序目录下的 `uninstall.ps1`，自动清理自启计划任务、快捷方式、卸载注册表项与用户数据）。若手动删除安装目录，请同时删除计划任务 `Minima` 与 `%LOCALAPPDATA%\Minima`。