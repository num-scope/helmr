import { defineConfig } from "vite";

export default defineConfig({
  base: "./",
  server: {
    port: 5174,
    proxy: {
      "^/docs(?:/|$)": { target: "http://127.0.0.1:5175", ws: true },
    },
  },
  preview: { host: "127.0.0.1", port: 4174, proxy: {} },
});
