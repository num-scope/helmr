# Helmr

Helmr 是一款面向多项目开发的原生桌面应用。你可以在同一窗口与多个智能体对话，跟进本机和远程主机上的任务。

- **空间** 将相关项目放在一起，按项目和工作树管理对话。
- **智能体** 集中查看所有会话的进度，处理审批和提问。
- **机器人** 保存常用指令，绑定项目和模型，安排定时任务。

## 开始对话

1. 在执行任务的主机上配置你要使用的智能体。使用远程项目时，从侧栏左下角连接 SSH 主机。
2. 在「空间」视图添加项目目录，选中项目或工作树，按 ⌘N 新建对话。
3. 点击「选择模型」，直接从列表中选择模型，也可用左侧的星标或智能体图标筛选。输入消息后按 Enter 发送。

模型列表来自各智能体的现有配置，Helmr 不会修改这些配置。退出应用后，后台任务和定时任务继续运行，未发送的草稿不会保留。

### 引用文件和调用技能

- 在消息中输入 `@`，按文件名或路径搜索当前项目，选中后插入相对路径。引用文件不会上传文件内容。
- 在消息开头输入 `/`，搜索当前智能体可用的命令和技能。选中技能会自动填入对应的调用写法。输入 `/技能` 可以快速查找技能。
- 用 ↑ 和 ↓ 选择，按 Enter 或 Tab 填入，也可以点击候选项。填入后可以继续补充说明，按 Esc 关闭候选列表。

远程项目的候选项由远端主机提供。使用补全需要执行任务的主机运行支持该功能的 `helmr-core`。

## CLI 与后台更新

`helmr-core` 管理本机后台进程，`helmrctl` 用于查询智能体、管理会话和连接远程主机。两者都随 macOS 正式版打包，位于 `Helmr.app/Contents/MacOS/`，默认不会加入 `PATH`。

**使用已安装的正式版**，先安装新版应用，在终端指定应用内的 CLI 目录。如果应用装在其他位置，请相应修改路径。

```sh
bin="/Applications/Helmr.app/Contents/MacOS"
"$bin/helmr-core" status
```

**从源码开发**，在 `helmr` 仓库根目录用最新源码构建两个 CLI。以下命令假设 `helmr-core` 仓库位于同级目录。

```sh
(cd ../helmr-core && cargo build --release --locked -p helmr-daemon -p helmr-cli)
bin=../helmr-core/target/release
"$bin/helmr-core" status
```

### 遇到「请更新此主机上的 Helmr 后台」

更新应用或重新编译后，旧后台可能仍在运行。**停止后台会中断任务。** 先保存草稿，退出连接该后台的桌面端，再检查 `status`。确认 `running` 为 `0` 且没有需要保留的活动会话后，在上面设置了 `bin` 的终端里依次执行以下命令。如果提示 `daemon not running`，跳过 `stop`。

```sh
"$bin/helmr-core" stop
"$bin/helmr-core" daemon --detach
"$bin/helmr-core" status
"$bin/helmrctl" providers
```

看到 `"completions":true` 后，重新打开 Helmr 即可使用 `@` 和 `/`。开发版和正式版默认共用本机后台，同一版本号的不同构建也可能支持不同功能。

如果只有远程项目提示更新，用 `"$bin/helmrctl" --host build-server providers` 检查远端能力，将 `build-server` 换成 SSH 别名。需要在远端主机更新并重启后台，再重新连接。仅重启本机后台不会更新远端。

### 常用命令

```sh
"$bin/helmrctl" --help
"$bin/helmrctl" sessions
"$bin/helmrctl" models codex "$PWD"
"$bin/helmrctl" --host build-server status
```

## macOS 开发与打包

安装 macOS 命令行开发工具，按 `rust-toolchain.toml` 准备工具链，并按 `Cargo.toml` 中的相对路径放置本地依赖。以下命令在仓库根目录运行。

### 开发模式

首次运行若缺少文件监听工具，按脚本提示安装后重新运行。

```sh
./scripts/dev-macos.sh
```

保存桌面端源码或资源后，Helmr 会增量编译，成功后自动重开窗口。编译失败时保留原窗口。有未发送的文字或附件时，重载会等到草稿发出或清空。打开的对话框也会暂缓重载。退出应用即停止监听，后台任务继续运行。

### 打包应用

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin \
  aarch64-unknown-linux-musl x86_64-unknown-linux-musl
./scripts/package-macos.sh
open target/release/Helmr.app
```

首次打开应用时，Helmr 会自动连接本机后台服务。若服务尚未运行，应用会自动启动它。

## 产品落地页

[apps/landing](./apps/landing) 使用 pnpm 工作区和 Vite。开发落地页需要 Node.js 22.19 或更高版本和 pnpm 11.15.1。桌面应用的开发与打包仍使用上面的 Rust 脚本。

在仓库根目录安装依赖并启动[开发服务器](http://localhost:5174/)。

```sh
pnpm install
pnpm dev:landing
```

构建并[预览生产版本](http://127.0.0.1:4174/)。部署时发布 `apps/landing/dist` 目录。

```sh
pnpm build:landing
pnpm preview:landing
```

首屏云景来自同组织的 [Pix 落地页](https://github.com/num-scope/pix/tree/main/apps/landing)，产品截图由 Helmr 使用示例数据渲染。
