# Helmr

**English** · [简体中文](./README.zh-CN.md)

Helmr is a native desktop app for managing coding agents on macOS, Windows, and Linux. Work locally or over SSH, organize chats by Git worktree, and review changes and approval requests in one window.

[Download](https://github.com/num-scope/helmr/releases) · [Website](https://helmr.wu-clan.cc/) · [Documentation](https://helmr.wu-clan.cc/docs/en/) · [Helmr Core](https://github.com/num-scope/helmr-core)

## Get started

1. Install Helmr. The desktop package includes the [`helmr` CLI](https://helmr.wu-clan.cc/docs/en/cli/) and background service.
2. Set up Git and at least one agent (Codex, [Claude Code](https://code.claude.com/docs/en/quickstart), [Antigravity CLI](https://antigravity.google/docs/ide/extensions/acp/), Grok, or Pi) on the machine that will run your tasks.
3. Choose **Chats** in the sidebar to start without a project. To work in an existing project, choose **Spaces** and add its folder.

When you send the first message, Helmr creates `Helmr/YYYY-MM-DD` in the execution host’s Documents folder. Chats started on the same day share that directory. Change the root in **Settings → General → Non-project chat folder**. Existing chats keep their original directories.

Type `@` to reference files, `/` to browse commands and skills, or `/resume` to pick up a terminal session. Tasks keep running after you quit the app.

## Run from source

Install [rustup](https://rustup.rs/) and clone [helmr-core](https://github.com/num-scope/helmr-core) alongside this repository. Run both commands from the `helmr` directory.

```sh
cargo build --locked --manifest-path ../helmr-core/Cargo.toml
cargo run --locked
```

Linux builds require WebKitGTK 4.1 development files (`libwebkit2gtk-4.1-dev` on Ubuntu). Playback uses the system’s GStreamer codecs on Linux and WebView2 on Windows.

On macOS, `./scripts/dev-macos.sh` enables automatic reloading. Packaging uses ad hoc signing by default and requires no developer certificate. To use an existing code signing identity from your keychain, set `HELMR_MACOS_SIGN_IDENTITY`.

## Local previews

- **Desktop scenes** — Run `pnpm scenes` and open `target/previews/scenes/index.html` in your browser. Add `--reuse` if you already have all the screenshots.
- **Website and [docs](./apps/docs/content/en)** — With Node.js 22.19+ and pnpm 11, run `pnpm install`, then `pnpm dev:landing`. Open [localhost:5174](http://localhost:5174/). The demo uses [sample conversations](./scenes/featured.mjs) and never runs agent commands.
- **Refresh website and docs screenshots** — Run `pnpm scenes --website` to render and replace the English and Chinese Spaces, Agents, and Bots screenshots using isolated sample data.

[MIT license](./LICENSE) · Cloud artwork from [Pix](https://github.com/num-scope/pix/tree/main/apps/landing)

## Community Outreach

[LinuxDo](https://linux.do)
