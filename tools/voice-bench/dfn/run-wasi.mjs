// Runs the DeepFilterNet bench tool built for wasm32-wasip1 under Node's WASI, to measure what
// the model costs as WebAssembly (the web client's case) on this machine.
//   node run-wasi.mjs <tool.wasm> <data dir> <attenuation dB> <input.f32 name> <output.f32 name>
import { readFile } from "node:fs/promises";
import { WASI } from "node:wasi";

const [wasmPath, dataDirectory, attenuation, input, output] = process.argv.slice(2);
const wasi = new WASI({
  version: "preview1",
  args: ["voice-bench-dfn", attenuation, `/data/${input}`, `/data/${output}`],
  preopens: { "/data": dataDirectory },
});
const module = await WebAssembly.compile(await readFile(wasmPath));
const instance = await WebAssembly.instantiate(module, wasi.getImportObject());
process.exitCode = wasi.start(instance);
