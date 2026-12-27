"use client";

import type { ComponentProps } from "react";
import { useStaticSearch } from "fumadocs-core/search/client";
import type { SharedProps } from "fumadocs-ui/contexts/search";
import {
  SearchDialog, SearchDialogClose, SearchDialogContent, SearchDialogHeader,
  SearchDialogIcon, SearchDialogInput, SearchDialogList, SearchDialogOverlay,
} from "fumadocs-ui/components/dialog/search";

export function Brand(props: ComponentProps<"a">) {
  return (
    <a {...props} href="/" aria-label="返回 Helmr 首页">
      <span className="brand-mark" />
      <span className="wordmark">Helmr</span>
      <span className="section-name">使用文档</span>
    </a>
  );
}

export function Search(props: SharedProps) {
  const search = useStaticSearch({ from: "/docs/search.json" });
  return (
    <SearchDialog {...props} {...search}>
      <SearchDialogOverlay />
      <SearchDialogContent>
        <SearchDialogHeader>
          <SearchDialogIcon />
          <SearchDialogInput />
          <SearchDialogClose />
        </SearchDialogHeader>
        <SearchDialogList defaultItems={[
          { type: "page", id: "install", content: "安装与更新", url: "/install" },
          { type: "page", id: "remote", content: "连接 SSH 主机", url: "/remote" },
          { type: "page", id: "cli", content: "命令行工具", url: "/cli" },
        ]} />
      </SearchDialogContent>
    </SearchDialog>
  );
}
