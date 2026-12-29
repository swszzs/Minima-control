# 隐私政策

> **English summary** — Minima Console runs entirely on the local device. It does not collect telemetry. The only network requests are an update check and a game-rules sync against built-in private HTTPS endpoints (not published in source, docs, or UI), which transmit no personal data (only the standard HTTPS request headers, including your IP address, as with any network request). No account, no analytics, no crash reporting, no advertising SDK.

Minima 在本地运行。除下列明确说明的唯一一种情况外，程序**不会把任何信息传输到其他联网系统**。

## 唯一的出站请求

程序启动后会自动发起 `HTTPS GET`，用于检查新版本与同步游戏识别规则。请求地址为内置的私有固定地址（编码保存在程序中，不在源码、文档或界面中明文展示）：

- 传输内容：仅标准 HTTP 请求头（包含你的 IP 地址，这是任何联网请求都无法避免的）
- 不包含：设备名、用户名、硬件信息、使用习惯、安装的软件列表、任何遥测或统计 ID
- 承载它的服务器只会看到一次普通文件请求，不做跨请求的画像

这两个请求分别是「检查更新」与「游戏识别规则自动更新」功能本身的需要（规则同步仅当云端 `version` 高于本地时覆盖内置规则，并保留用户自定义规则）；若直接断网使用，程序不会产生任何网络流量。

## 不上传的内容

以下数据全部只写入本机 `%LOCALAPPDATA%\Minima\`，不离开你的电脑：

- 系统健康评分与性能采样历史
- 进程、启动项、服务、驱动清单
- 对注册表、服务、电源方案所做的更改及备份（用于还原）
- 游戏会话记录
- 运行日志

## 不收集的内容

本项目**没有**：账号体系、遥测上报、崩溃自动上报、广告 SDK、统计埋点、用户画像。

## 第三方组件

程序内置 `PresentMon.exe`（Intel，MIT 许可）用于采集帧率。该工具本身不联网。它会在本地启动，读取系统的帧呈现事件，结果通过本地进程管道回传给主程序。

安装包内含 `WebView2Loader.dll`（Microsoft），仅用于加载系统已安装的 WebView2 运行时。

## 联系方式

如对隐私处理有疑问，请在仓库提 Issue：<https://github.com/swszzs/Minima-control/issues>
