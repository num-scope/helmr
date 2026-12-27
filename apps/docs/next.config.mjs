import { createMDX } from "fumadocs-mdx/next";

const withMDX = createMDX();

export default withMDX({
  basePath: "/docs",
  output: "export",
  trailingSlash: true,
  images: { unoptimized: true },
  devIndicators: false,
  agentRules: false,
  experimental: { agentUpgrade: false },
});
