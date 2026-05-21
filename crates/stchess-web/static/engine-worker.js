const decoder = new TextDecoder();
const encoder = new TextEncoder();

let wasmExports;

async function loadWasm() {
  if (wasmExports) {
    return wasmExports;
  }

  const url = new URL("./stchess_web.wasm", import.meta.url);
  let instance;
  const imports = {
    env: {
      stchess_now_ms: () => performance.now(),
    },
  };

  try {
    const result = await WebAssembly.instantiateStreaming(fetch(url), imports);
    instance = result.instance;
  } catch {
    const response = await fetch(url);
    const bytes = await response.arrayBuffer();
    const result = await WebAssembly.instantiate(bytes, imports);
    instance = result.instance;
  }

  wasmExports = instance.exports;
  return wasmExports;
}

function memoryBytes() {
  return new Uint8Array(wasmExports.memory.buffer);
}

async function callEngine(request) {
  await loadWasm();
  const requestBytes = encoder.encode(JSON.stringify(request));
  const requestPtr = wasmExports.stchess_alloc(requestBytes.length);
  memoryBytes().set(requestBytes, requestPtr);

  const packed = wasmExports.stchess_call(requestPtr, requestBytes.length);
  wasmExports.stchess_free(requestPtr, requestBytes.length);

  const resultPtr = Number(packed & 0xffff_ffffn);
  const resultLen = Number(packed >> 32n);
  const resultBytes = memoryBytes().slice(resultPtr, resultPtr + resultLen);
  const json = decoder.decode(resultBytes);
  wasmExports.stchess_free(resultPtr, resultLen);
  return JSON.parse(json);
}

self.onmessage = async (event) => {
  const { id, request } = event.data;
  try {
    const response = await callEngine(request);
    self.postMessage({ id, response });
  } catch (error) {
    self.postMessage({
      id,
      response: {
        ok: false,
        data: null,
        error: error instanceof Error ? error.message : String(error),
      },
    });
  }
};