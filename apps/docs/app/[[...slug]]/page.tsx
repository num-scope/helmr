import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { DocsBody, DocsDescription, DocsPage, DocsTitle } from "fumadocs-ui/layouts/notebook/page";
import components, { createRelativeLink } from "fumadocs-ui/mdx";
import { source } from "../../lib/source";
import { Screenshot } from "../screenshot";

type Props = { params: Promise<{ slug?: string[] }> };

export function generateStaticParams() {
  return source.generateParams();
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const page = source.getPage((await params).slug);
  if (!page) notFound();
  return { title: page.data.title, description: page.data.description };
}

export default async function Page({ params }: Props) {
  const page = source.getPage((await params).slug);
  if (!page) notFound();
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
