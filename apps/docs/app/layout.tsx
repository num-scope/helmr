import type { Metadata } from "next";
import type { ReactNode } from "react";
import { DocsLayout } from "fumadocs-ui/layouts/notebook";
import { RootProvider } from "fumadocs-ui/provider/next";
import icon from "../../landing/public/assets/helmr.svg";
import { source } from "../lib/source";
import { Brand, Search } from "./navigation";
import { translations } from "../lib/zh";
import "./global.css";

export const metadata: Metadata = {
  title: { default: "Helmr 使用文档", template: "%s · Helmr 使用文档" },
  icons: { icon: icon.src },
};

export default function Layout({ children }: { children: ReactNode }) {
  return (
    <html lang="zh-CN" suppressHydrationWarning>
      <body>
        <RootProvider i18n={{ translations }} search={{ SearchDialog: Search }}>
          <DocsLayout
            tree={source.getPageTree()}
            nav={{ mode: "top" }}
            slots={{ navTitle: Brand }}
            githubUrl="https://github.com/num-scope/helmr"
          >
            {children}
          </DocsLayout>
        </RootProvider>
      </body>
    </html>
  );
}
