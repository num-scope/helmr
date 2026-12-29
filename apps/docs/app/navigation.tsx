"use client";

import type { ComponentProps } from "react";
import { usePathname } from "next/navigation";
import { Globe } from "lucide-react";
import { useStaticSearch } from "fumadocs-core/search/client";
import type { SharedProps } from "fumadocs-ui/contexts/search";
import {
  SearchDialog, SearchDialogClose, SearchDialogContent, SearchDialogHeader,
  SearchDialogIcon, SearchDialogInput, SearchDialogList, SearchDialogOverlay,
} from "fumadocs-ui/components/dialog/search";

function useDocsPath() {
  const path = usePathname();
  const en = /^\/en(\/|$)/.test(path);
  return { en, slug: en ? path.slice(3) : path };
}

export function Brand(props: ComponentProps<"a">) {
  const { en, slug } = useDocsPath();
  const other = en ? "zh-CN" : "en";
  return (
    <>
      <a {...props} href={en ? "/en/" : "/"} aria-label={en ? "Helmr home" : "返回 Helmr 首页"}>
        <span className="brand-mark" />
        <span className="wordmark">Helmr</span>
        <span className="section-name">{en ? "Docs" : "使用文档"}</span>
      </a>
      <a className="language" href={`/docs${en ? "" : "/en"}${slug || "/"}?lang=${en ? "zh" : "en"}`}
         lang={other} hrefLang={other}>
        <Globe size={15} />{en ? "简体中文" : "English"}
      </a>
    </>
  );
}

export function Search(props: SharedProps) {
  const { en } = useDocsPath();
  const prefix = en ? "/en" : "";
  const search = useStaticSearch({ from: `/docs${prefix}/search.json` });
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
          { type: "page", id: "install", content: en ? "Install and update" : "安装与更新", url: prefix + "/install" },
          { type: "page", id: "remote", content: en ? "SSH hosts" : "连接 SSH 主机", url: prefix + "/remote" },
          { type: "page", id: "cli", content: en ? "Command line" : "命令行工具", url: prefix + "/cli" },
        ]} />
      </SearchDialogContent>
    </SearchDialog>
  );
}
