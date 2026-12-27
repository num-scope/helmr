import { defineConfig } from "vite";

export default defineConfig({
  base: "./",
  server: { port: 5174 },
  preview: { host: "127.0.0.1", port: 4174 },
});
