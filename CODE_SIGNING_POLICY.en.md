# Code Signing Policy

[简体中文](CODE_SIGNING_POLICY.md) · **English**

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

This policy applies to the Windows binaries released by this project on GitHub Releases.

## Signing scope

Only artifacts built automatically by CI from this repository's source by the project team are signed:

| Artifact | Description |
| --- | --- |
| `Minima.exe` | Windows GUI main program, built by `.github/workflows/release.yml` |
| `MinimaSetup.exe` | Installer, assembled by `scripts/package.ps1` from the main program and `installer/` |

The installer bundles the following **upstream unsigned binaries**. They are not signed and do not imply any endorsement by SignPath Foundation:

- `assets/WebView2Loader.dll` — Microsoft WebView2 redistributable
- `PresentMon.exe` — Intel PresentMon 2.6.1 (MIT), embedded into the main program at compile time and extracted to the local tools directory at runtime

Apart from these, the signed artifacts contain no proprietary or maintainer-private components.

## Team roles

Single-maintainer project; all roles are held by the same person:

| Role | Responsibility | Member |
| --- | --- | --- |
| Authors | Can modify source directly | [@swszzs](https://github.com/swszzs) |
| Reviewers | Review pull requests from non-committers | [@swszzs](https://github.com/swszzs) |
| Approvers | Approve each signing request | [@swszzs](https://github.com/swszzs) |

All role members have multi-factor authentication (MFA) enabled on both GitHub and SignPath accounts.

## Signing process

1. Merging to `main` or pushing a `v*` tag triggers GitHub Actions
2. CI builds from source on `windows-latest`: `npm ci && npm run build` → `cargo build --release`
3. Artifacts are submitted to SignPath and signed only after the Approver **manually approves each request**
4. Signed artifacts are published to GitHub Releases together with SHA-256 checksums

Every release requires manual approval; there is no automatic signing.

## How to verify

```powershell
# Verify signature and timestamp
Get-AuthenticodeSignature .\Minima.exe | Format-List Status, SignerCertificate, TimeStamperCertificate

# Verify download integrity
Get-FileHash .\Minima.exe -Algorithm SHA256
```

`Status` should be `Valid` and the organization in `SignerCertificate.Subject` should be **SignPath Foundation**.

## What signing does and does not mean

- ✅ The binary was built by CI from this repository's source and was not tampered with by a third party
- ✅ The release was reviewed and approved by the project maintainer
- ❌ It does not mean the code has been security-audited, nor does it constitute any warranty of fitness

## Privacy

See [PRIVACY.en.md](PRIVACY.en.md).

## Changes

This policy is reviewed and committed together with the code; any change is visible in the repository history.