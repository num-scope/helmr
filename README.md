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
