# 第三方组件声明

[简体中文](THIRD_PARTY_NOTICES.md) · [English](THIRD_PARTY_NOTICES.en.md)

本项目自身代码以 [MIT](LICENSE) 许可发布。发布包中同时包含下列第三方组件，其版权归各自作者所有，并遵循各自的许可条款。

| 组件 | 版本 | 用途 | 许可 | 分发方式 |
| --- | --- | --- | --- | --- |
| [PresentMon](https://github.com/GameTechDev/PresentMon)（`assets/PresentMon.exe`） | 2.6.1 (Intel) | 采集帧率与帧呈现延迟 | MIT | 编译期通过 `include_bytes!` 嵌入 `Minima.exe`，运行时释放到 `%LOCALAPPDATA%\Minima\tools\` 并调用 |
| `assets/WebView2Loader.dll` | Microsoft WebView2 SDK | 加载 WebView2 运行时以渲染界面 | Microsoft 可分发组件条款 | 随安装包释放到程序目录 |
| WebView2 Runtime | 系统组件 | Chromium 内核渲染 | Microsoft 条款 | 使用系统已安装的运行时，不随包分发 |

## Rust / npm 依赖

构建时通过 Cargo 与 npm 引入的库（`wry`、`tao`、`rusqlite`、`sysinfo`、`windows-sys`、`serde`、`include_dir`、`embed-resource`、React、Vite 等）**不会以独立文件形式分发**，其代码被静态链接或打包进产物。完整清单及版本见：

- `Cargo.lock`
- `ui/package-lock.json`

各依赖的许可证以对应 crate / package 内声明的为准，绝大多数为 MIT 或 Apache-2.0。

## 关于签名

上述上游二进制**不在本项目签名范围内**，不会被 SignPath Foundation 证书签名，也不代表 SignPath Foundation 对其作出任何背书。详见 [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)。

## 图标与视觉素材

`assets/minima.ico`、品牌标识 `LogoMark` 以及界面图标集（`ui/src/components/icons.tsx`）均为本项目自制，无第三方图标素材。