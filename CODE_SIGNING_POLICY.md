# 代码签名策略

[简体中文](CODE_SIGNING_POLICY.md) · [English](CODE_SIGNING_POLICY.en.md)

免费代码签名由 [SignPath.io](https://about.signpath.io/) 提供，证书由 [SignPath Foundation](https://signpath.org/) 签发。

本策略适用于本项目在 GitHub Releases 上发布的 Windows 二进制文件。

## 签名范围

只有由本项目团队从本仓库源码、通过 CI 自动构建出的产物才会被签名：

| 产物 | 说明 |
| --- | --- |
| `Minima.exe` | Windows GUI 主程序，由 `.github/workflows/release.yml` 构建 |
| `MinimaSetup.exe` | 安装包，由仓库内 `scripts/package.ps1` 从主程序与 `installer/` 组装 |

安装包内会包含以下**上游未签名二进制**，它们不会被签名，也不代表 SignPath Foundation 的背书：

- `assets/WebView2Loader.dll` — Microsoft WebView2 可分发组件
- `PresentMon.exe` — Intel PresentMon 2.6.1（MIT），编译期嵌入主程序、运行时释放到本地工具目录

除此之外，签名产物不包含任何非开源或由维护者私有的组件。

## 团队角色

单人维护项目，各角色由同一人担任：

| 角色 | 职责 | 成员 |
| --- | --- | --- |
| Authors（提交者） | 可直接修改源码 | [@swszzs](https://github.com/swszzs) |
| Reviewers（评审者） | 评审非提交者的 Pull Request | [@swszzs](https://github.com/swszzs) |
| Approvers（批准者） | 逐次批准签名请求 | [@swszzs](https://github.com/swszzs) |

所有角色成员均已为 GitHub 与 SignPath 账号启用多因素认证（MFA）。

## 签名流程

1. 合并到 `main` 或推送 `v*` 标签触发 GitHub Actions
2. CI 在 `windows-latest` 上从源码构建：`npm ci && npm run build` → `cargo build --release`
3. 构建产物提交给 SignPath，由 Approver **人工逐次审批**后才执行签名
4. 签名后的产物与 SHA-256 校验值一并发布到 GitHub Releases

每次发布都需要人工批准，不存在自动签名。

## 如何校验

```powershell
# 校验文件签名与时间戳
Get-AuthenticodeSignature .\Minima.exe | Format-List Status, SignerCertificate, TimeStamperCertificate

# 校验下载完整性
Get-FileHash .\Minima.exe -Algorithm SHA256
```

`Status` 应为 `Valid`，`SignerCertificate.Subject` 中的组织应为 **SignPath Foundation**。

## 签名意味着什么，不意味着什么

- ✅ 该二进制由本仓库源码在 CI 中构建，未被第三方篡改
- ✅ 该版本由项目维护者审阅并批准发布
- ❌ 不代表代码经过安全审计，也不构成任何适用性担保

## 隐私

见 [PRIVACY.md](PRIVACY.md)。

## 变更

本策略随代码一同评审与提交；任何修改都会出现在仓库历史中。