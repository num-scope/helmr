# Helmr

[English](./README.md) · **简体中文**

Helmr 是一款原生桌面应用，支持 macOS、Windows 和 Linux。你可以在同一窗口管理本机和 SSH 主机上的智能体，按 Git 工作树组织对话、审查改动并处理审批请求。

[下载](https://github.com/num-scope/helmr/releases) · [官网](https://helmr.wu-clan.cc/) · [使用文档](https://helmr.wu-clan.cc/docs/) · [Helmr Core](https://github.com/num-scope/helmr-core)

## 快速开始

1. 安装 Helmr。桌面安装包已包含 [`helmr` 命令行工具](https://helmr.wu-clan.cc/docs/cli/)和后台服务。
2. 在执行任务的主机上配置 Git 和至少一个智能体（Codex、[Claude Code](https://code.claude.com/docs/en/quickstart)、[Antigravity CLI（反重力）](https://antigravity.google/docs/ide/extensions/acp/)、Grok 或 Pi）。
3. 在左侧选择「聊天」即可开始聊天。要在已有项目中工作，选择「空间」并添加项目文件夹。

第一次发送消息时，Helmr 在执行主机的文档目录下创建 `Helmr/YYYY-MM-DD`。同一天新建的项目外聊天共用这个目录。可在「设置 → 通用 → 项目外聊天文件夹」更改根目录，已有聊天继续使用原目录。

输入 `@` 引用文件，输入 `/` 查看命令和技能，使用 `/resume` 继续终端中的会话。退出桌面端后，正在执行的任务仍会继续。

## 从源码运行

安装 [rustup](https://rustup.rs/)，将 [helmr-core](https://github.com/num-scope/helmr-core) 与本仓库放在同一父目录下。在 `helmr` 目录中运行以下命令。

```sh
cargo build --locked --manifest-path ../helmr-core/Cargo.toml
cargo run --locked
```

Linux 构建需要 WebKitGTK 4.1 开发包（Ubuntu 上为 `libwebkit2gtk-4.1-dev`）。音视频播放在 Linux 上使用系统的 GStreamer 解码器，在 Windows 上使用 WebView2。

macOS 上可用 `./scripts/dev-macos.sh` 开启自动重载。打包默认使用临时签名，无需开发者证书。如果钥匙串中已有代码签名身份，可用 `HELMR_MACOS_SIGN_IDENTITY` 指定。

## 本地预览

- **桌面端场景** — 运行 `pnpm scenes`，用浏览器打开 `target/previews/scenes/index.html`。已有全部截图时可加上 `--reuse` 直接重建预览页。
- **官网和[文档](./apps/docs/content/docs)** — 使用 Node.js 22.19+ 和 pnpm 11，依次运行 `pnpm install` 和 `pnpm dev:landing`，然后访问 [localhost:5174](http://localhost:5174/)。首页交互预览使用[示例对话](./scenes/featured.mjs)，不会执行智能体命令。
- **更新官网和文档截图** — 运行 `pnpm scenes --website`，用隔离的示例数据重新渲染并替换中英文的空间、智能体和机器人截图。

[MIT 许可协议](./LICENSE) · 云景素材来自 [Pix](https://github.com/num-scope/pix/tree/main/apps/landing)

## 社区交流

[LinuxDo](https://linux.do)
