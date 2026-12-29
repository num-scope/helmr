import type { ReactNode } from "react";
import { DocsRoot } from "../docs-root";

export { metadata } from "../docs-root";

export default function Layout({ children }: { children: ReactNode }) {
  return <DocsRoot lang="zh-CN">{children}</DocsRoot>;
}
