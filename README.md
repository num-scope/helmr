# Helmr

Helmr 是面向多项目开发的原生桌面应用，支持 macOS、Windows 和 Linux。你可以在同一窗口管理本机和 SSH 主机上的项目，按工作树组织对话，集中处理智能体的审批和提问。

[官网](https://helmr.wu-clan.cc/) · [使用文档](https://helmr.wu-clan.cc/docs/) · [下载版本](https://github.com/num-scope/helmr/releases)

## 快速开始

在执行任务的主机上配置 Codex、Grok 或 Pi，打开 Helmr，在「空间」中添加项目文件夹。选中项目或工作树，新建对话并选择模型。

- 输入 `@` 引用项目文件，输入 `/` 查看[命令和技能](https://helmr.wu-clan.cc/docs/chat/)。用 `/resume` 继续终端中的对话。
- 在输入框下方调整[权限和思考强度](https://helmr.wu-clan.cc/docs/models/)。
- [配置命令行](https://helmr.wu-clan.cc/docs/cli/)后，运行 `helmr` 打开桌面应用，`helmr sessions` 查看会话，`helmr daemon restart` 重启会话引擎。使用 `helmr version` 查看本机 Core 版本，正式版可用 `helmr update` 单独升级 Core。安装步骤见[安装与更新](https://helmr.wu-clan.cc/docs/install/)。

## 从源码运行

安装 [Rustup](https://rustup.rs/)，将 [helmr-core](https://github.com/num-scope/helmr-core) 和本仓库放在同一父目录。在 `helmr` 根目录运行以下命令。

```sh
cargo build --locked --manifest-path ../helmr-core/Cargo.toml
cargo run --locked
```

macOS 上可用 `./scripts/dev-macos.sh` 开启自动重载。

## 官网与文档

使用 Node.js 22.19+ 和 pnpm 11，在仓库根目录运行 `pnpm install` 和 `pnpm dev:landing`，即可预览[官网](http://localhost:5174/)和[使用文档](http://localhost:5174/docs/)。

文档源文件位于 [apps/docs/content/docs](./apps/docs/content/docs)。`pnpm build:landing` 将官网和文档一起构建到 `apps/landing/dist`，Cloudflare Pages 另从 [functions](./functions) 部署更新接口。

首屏云景来自 [Pix 落地页](https://github.com/num-scope/pix/tree/main/apps/landing)。首页的交互预览和桌面端场景共用[示例对话](./scenes/featured.mjs)。预览中的输入和操作只在当前页面生效，不会连接智能体或执行命令。

## 对话场景

在仓库根目录运行 `pnpm scenes`，打开生成的 `target/previews/scenes/index.html`。左右方向键切换场景，第二个下拉框查看同一场景的不同状态。按 `D` 切换深浅主题，按 `1` 查看原尺寸，按 `0` 适应窗口。

完整场景使用 [示例数据](./scenes) 和客户端的原生组件在本地离屏渲染，沿用桌面端的构建依赖，无需启动后台服务。已有全部截图时，`pnpm scenes --reuse` 可直接重建浏览页面。
