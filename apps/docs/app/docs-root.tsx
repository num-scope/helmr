import type { Metadata } from "next";
import { readFileSync } from "node:fs";
import type { ReactNode } from "react";
import { DocsLayout } from "fumadocs-ui/layouts/notebook";
import icon from "../../landing/public/assets/helmr.svg";
import { source, english } from "../lib/source";
import { Brand, DocsProvider } from "./navigation";
import "./global.css";

const language = readFileSync("../language.js", "utf8");

export const metadata: Metadata = {
  icons: { icon: icon.src },
};

export function DocsRoot({ lang, children }: { lang: "en" | "zh-CN"; children: ReactNode }) {
  const docs = lang === "en" ? english : source;
  return (
    <html lang={lang} suppressHydrationWarning>
      <head><script dangerouslySetInnerHTML={{ __html: language }} /></head>
      <body>
        <DocsProvider lang={lang}>
          <DocsLayout
            tree={docs.getPageTree()}
            nav={{ mode: "top" }}
            slots={{ navTitle: Brand }}
            githubUrl="https://github.com/num-scope/helmr"
          >
            {children}
          </DocsLayout>
        </DocsProvider>
      </body>
    </html>
  );
}
