import { defineConfig } from "fumadocs-mdx/config";

export default defineConfig({
  mdxOptions: {
    // Keep component names and props out of search excerpts in both languages.
    remarkStructureOptions: { types: ["heading", "paragraph", "blockquote", "table"] },
  },
});
