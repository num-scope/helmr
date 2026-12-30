"use client";

import type { ComponentProps, ReactNode } from "react";
import { usePathname } from "next/navigation";
import { useStaticSearch } from "fumadocs-core/search/client";
import { RootProvider } from "fumadocs-ui/provider/next";
import { useI18n } from "fumadocs-ui/contexts/i18n";
import type { SharedProps } from "fumadocs-ui/contexts/search";
import {
  SearchDialog, SearchDialogClose, SearchDialogContent, SearchDialogHeader,
  SearchDialogIcon, SearchDialogInput, SearchDialogList, SearchDialogOverlay,
} from "fumadocs-ui/components/dialog/search";
import { translations } from "../lib/zh";

const locales = [
  { locale: "zh-CN", name: "简体中文" },
  { locale: "en", name: "English" },
];

export function DocsProvider({ lang, children }: { lang: "en" | "zh-CN"; children: ReactNode }) {
  const path = usePathname();

  function onLocaleChange(locale: string) {
    if (locale === lang) return;
    const slug = path.replace(/^\/en(?=\/|$)/, "") || "/";
    const url = new URL(window.location.href);
    url.pathname = `/docs${locale === "en" ? "/en" : ""}${slug}`;
    url.hash = ""; // Heading IDs are translated with the article.
    // The landing page and static docs share the preference saved by apps/language.js.
    url.searchParams.set("lang", locale === "en" ? "en" : "zh");
    window.location.assign(url);
  }

  return (
    <RootProvider
      i18n={{ locale: lang, locales, onLocaleChange, translations: lang === "zh-CN" ? translations : {} }}
      search={{ SearchDialog: Search }}
    >
      {children}
    </RootProvider>
  );
}

export function Brand(props: ComponentProps<"a">) {
  const en = useI18n().locale === "en";
  return (
    <a {...props} href={en ? "/en/" : "/"} aria-label={en ? "Helmr home" : "返回 Helmr 首页"}>
      <span className="brand-mark" />
      <span className="wordmark">Helmr</span>
    </a>
  );
}

function Search(props: SharedProps) {
  const en = useI18n().locale === "en";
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
