/// <reference types="vitest/config" />
import { svelte } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { readdirSync, readFileSync } from "node:fs";
import { readFile, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { promisify } from "node:util";
import { brotliCompress, constants as zlibConstants, gzip } from "node:zlib";
import { defineConfig, type Plugin } from "vite";

const brotliCompressInPool = promisify(brotliCompress);
const gzipInPool = promisify(gzip);

// `npm run dev` proxies the API and the gateway to a local instance, so the browser sees one
// origin, as in production where the server binary serves this client itself (ADR-0019).
const DEVELOPMENT_INSTANCE = process.env.MELLOW_DEV_INSTANCE ?? "http://127.0.0.1:18080";
const DEVELOPMENT_PORT = 5173;
const DEVELOPMENT_ORIGINS = new Set([
  `http://127.0.0.1:${DEVELOPMENT_PORT}`,
  `http://localhost:${DEVELOPMENT_PORT}`,
]);

/** Only this dev server's own pages are presented as the instance's origin; other sites keep theirs. */
function presentDevelopmentPagesAsTheInstance(request: { getHeader(name: string): unknown; setHeader(name: string, value: string): void }): void {
  const origin = request.getHeader("origin");
  if (typeof origin === "string" && DEVELOPMENT_ORIGINS.has(origin)) {
    request.setHeader("origin", DEVELOPMENT_INSTANCE);
  }
}

// The server binary embeds `dist` and serves these siblings by content negotiation (ADR-0019), so
// it never compresses at runtime. PNG and WOFF2 are already compressed.
const PRECOMPRESSED_EXTENSIONS = [".js", ".css", ".html", ".svg", ".json", ".webmanifest", ".wasm"];
/** A sibling is kept only when it saves more than this share of the original's bytes. */
const MAXIMUM_PRECOMPRESSED_SIZE_RATIO = 0.9;
const GZIP_MAXIMUM_LEVEL = 9;
/**
 * The faces every first screen draws (body text, names and titles, the sign-in card's heading and
 * button): preloaded, they arrive with the stylesheet instead of after the first paint, where
 * swapping them in shifted the layout. Medium, ExtraBold, the italics and code load when shown.
 */
const PRELOADED_FONT_SOURCE_NAMES = ["MPLUSRounded1c-Regular.woff2", "MPLUSRounded1c-Bold.woff2", "Baloo2[wght].woff2"];

function listFilesRecursively(directory: string): string[] {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const path = join(directory, entry.name);
    return entry.isDirectory() ? listFilesRecursively(path) : [path];
  });
}

/** Writes `name.br` and `name.gz` next to each compressible file of the build. */
function precompressBuildOutput(): Plugin {
  let outputDirectory = "";
  return {
    name: "mellow-precompress-build-output",
    apply: "build",
    configResolved(config) {
      outputDirectory = resolve(config.root, config.build.outDir);
    },
    // On the thread pool, all files at once: compressing them one after another took most of the build.
    async closeBundle() {
      const compressibleFiles = listFilesRecursively(outputDirectory).filter((path) =>
        PRECOMPRESSED_EXTENSIONS.some((extension) => path.endsWith(extension)),
      );
      await Promise.all(
        compressibleFiles.map(async (path) => {
          const original = await readFile(path);
          const compressedSiblings = await Promise.all([
            brotliCompressInPool(original, {
              params: {
                [zlibConstants.BROTLI_PARAM_QUALITY]: zlibConstants.BROTLI_MAX_QUALITY,
                [zlibConstants.BROTLI_PARAM_SIZE_HINT]: original.length,
              },
            }).then((compressed) => [".br", compressed] as const),
            gzipInPool(original, { level: GZIP_MAXIMUM_LEVEL }).then((compressed) => [".gz", compressed] as const),
          ]);
          for (const [suffix, compressed] of compressedSiblings) {
            if (compressed.length < original.length * MAXIMUM_PRECOMPRESSED_SIZE_RATIO) {
              await writeFile(path + suffix, compressed);
            }
          }
        }),
      );
    },
  };
}

const STARTUP_GUARD_SOURCE_NAME = "startup-guard.js";
/** The string catalogues, one chunk per language (src/i18n/en.ts, fr.ts). */
const LANGUAGES = ["en", "fr"] as const;
const CATALOGUE_MODULE = /\/src\/i18n\/([a-z]{2})\.ts$/;

/**
 * `startup-guard.js` must run before the modules, as a classic script (the CSP allows no inline
 * script), so a startup file lost on a flaky network reloads instead of leaving a blank page. It is
 * emitted under `assets/` with a content hash: cached for good, never revalidated at launch.
 */
function emitStartupGuard(): Plugin {
  return {
    name: "mellow-startup-guard",
    apply: "build",
    // Before the HTML is written, so the page can name the guard; after the chunks are named, so
    // the guard can name the catalogues it preloads.
    generateBundle: {
      order: "pre",
      handler(_options, bundle) {
        const catalogues: Record<string, string[]> = {};
        for (const output of Object.values(bundle)) {
          const language = output.type === "chunk" ? CATALOGUE_MODULE.exec(output.facadeModuleId ?? "")?.[1] : undefined;
          if (output.type === "chunk" && language !== undefined) {
            catalogues[language] = [output.fileName, ...output.imports].map((fileName) => `/${fileName}`);
          }
        }
        for (const language of LANGUAGES) {
          if (catalogues[language] === undefined) {
            throw new Error(`the build has no ${language} catalogue chunk for the startup guard to preload`);
          }
        }
        this.emitFile({
          type: "asset",
          name: STARTUP_GUARD_SOURCE_NAME,
          originalFileName: STARTUP_GUARD_SOURCE_NAME,
          source: `var MELLOW_CATALOGUES = ${JSON.stringify(catalogues)};
${readFileSync(STARTUP_GUARD_SOURCE_NAME, "utf8")}`,
        });
      },
    },
    transformIndexHtml: {
      order: "post",
      handler(_html, context) {
        const guard = Object.values(context.bundle ?? {}).find(
          (output) => output.type === "asset" && output.originalFileNames.includes(STARTUP_GUARD_SOURCE_NAME),
        );
        if (guard === undefined) {
          throw new Error(`the build has no ${STARTUP_GUARD_SOURCE_NAME}`);
        }
        return [{ tag: "script", attrs: { src: `/${guard.fileName}` }, injectTo: "head-prepend" }];
      },
    },
  };
}

/** The fonts are referenced only from the stylesheet; preloading them starts their download with the CSS. */
function preloadFirstScreenFonts(): Plugin {
  return {
    name: "mellow-preload-first-screen-fonts",
    apply: "build",
    transformIndexHtml: {
      order: "post",
      handler(_html, context) {
        return PRELOADED_FONT_SOURCE_NAMES.map((sourceName) => {
          const font = Object.values(context.bundle ?? {}).find(
            (output) => output.type === "asset" && output.originalFileNames.some((name) => name.endsWith(sourceName)),
          );
          if (font === undefined) {
            throw new Error(`the build has no ${sourceName} to preload`);
          }
          return {
            tag: "link",
            attrs: { rel: "preload", as: "font", type: "font/woff2", href: `/${font.fileName}`, crossorigin: true },
            injectTo: "head",
          };
        });
      },
    },
  };
}

export default defineConfig({
  plugins: [tailwindcss(), svelte(), emitStartupGuard(), preloadFirstScreenFonts(), precompressBuildOutput()],
  server: {
    port: DEVELOPMENT_PORT,
    strictPort: true,
    // The instance accepts the session cookie only from its own origin, so the proxy presents
    // requests as coming from it.
    proxy: {
      "/api": {
        target: DEVELOPMENT_INSTANCE,
        changeOrigin: true,
        configure: (proxy) => proxy.on("proxyReq", presentDevelopmentPagesAsTheInstance),
      },
      "/gateway": {
        target: DEVELOPMENT_INSTANCE,
        changeOrigin: true,
        ws: true,
        configure: (proxy) => proxy.on("proxyReqWs", presentDevelopmentPagesAsTheInstance),
      },
    },
    // The fonts and the Phosphor icons are bundled with the desktop client; the web client reads the same
    // files, the brand marks of design/brands (DESIGN.md 5.4, Link cards) and the ringtones of
    // design/sounds (ADR-0062).
    fs: { allow: [".", "../design/fonts", "../design/icons", "../design/brands", "../design/sounds"] },
  },
  build: {
    target: "es2022",
    sourcemap: false,
    rolldownOptions: {
      output: {
        // The startup code that lazy chunks share runs at every start too: one file instead of the
        // twenty small ones Rolldown splits it into (one per set of chunks sharing them), each a
        // request at launch. The rest stays in the entry, so neither passes Vite's 500 kB warning.
        codeSplitting: { groups: [{ name: "startup", tags: ["$initial"], minShareCount: 2 }] },
      },
      // Rolldown warns when plugins take most of a build over 3 s: here Svelte's compiler and
      // Tailwind always do (precompression now runs on the thread pool), so on a busy machine
      // every build warned about work it cannot skip.
      checks: { bundlerTimings: false },
    },
  },
  test: { setupFiles: ["src/test-setup.ts"] },
});
