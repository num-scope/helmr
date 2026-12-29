import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { DocsBody, DocsDescription, DocsPage, DocsTitle } from "fumadocs-ui/layouts/notebook/page";
import components, { createRelativeLink } from "fumadocs-ui/mdx";
import type { source as docs } from "../lib/source";
import { Screenshot } from "./screenshot";

type Props = { params: Promise<{ slug?: string[] }> };

export function articles(source: typeof docs, site: string) {
  async function load({ params }: Props) {
    const page = source.getPage((await params).slug);
    if (!page) notFound();
    return page;
  }

  async function generateMetadata(props: Props): Promise<Metadata> {
    const { data } = await load(props);
    return { title: `${data.title} · ${site}`, description: data.description };
  }

  async function Page(props: Props) {
    const page = await load(props);
    const { body: Content, toc } = await page.data.load();
    const intro = page.slugs.length === 0;

    return (
      <DocsPage toc={toc} breadcrumb={{ enabled: false }}>
        <div className={intro ? "intro" : "page-heading"}>
          <DocsTitle>{page.data.title}</DocsTitle>
          <DocsDescription>{page.data.description}</DocsDescription>
        </div>
        <DocsBody>
          <Content components={{ ...components, Screenshot, a: createRelativeLink(source, page) }} />
        </DocsBody>
      </DocsPage>
    );
  }

  return { Page, generateMetadata };
}
