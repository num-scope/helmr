import { loader } from "fumadocs-core/source";
import { lucideIconsPlugin } from "fumadocs-core/source/plugins/lucide-icons";
import { defineDocs } from "fumadocs-mdx/macro";

const docs = defineDocs({ dir: "content/docs" });
const en = defineDocs({ dir: "content/en" });

export const source = loader(docs.toFumadocsSource(), {
  baseUrl: "/",
  plugins: [lucideIconsPlugin()],
});

export const english = loader(en.toFumadocsSource(), {
  baseUrl: "/en",
  plugins: [lucideIconsPlugin()],
});
