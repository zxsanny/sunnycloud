// AZ-4005: one parameter set in its own module Worker, so the memory size at the end is this set's peak.
self.onmessage = async ({ data: { m, t, runs } }) => {
  try {
    const bytes = await (await fetch('argon_probe.wasm')).arrayBuffer();
    const { instance } = await WebAssembly.instantiate(bytes, {});
    const ms = [];
    for (let run = 0; run < runs; run++) {
      const start = performance.now();
      if (instance.exports.derive(m, t, run) < 0) throw new Error('derive failed');
      ms.push(performance.now() - start);
      self.postMessage({ progress: run + 1 });
    }
    ms.sort((a, b) => a - b);
    const rank = (p) => Math.round(ms[Math.max(1, Math.ceil(p * ms.length)) - 1]);
    const peak = instance.exports.memory.buffer.byteLength / 1048576;
    self.postMessage({ line: `m=${m} t=${t} runs=${runs} p50=${rank(0.5)} p95=${rank(0.95)} max=${rank(1)} wasm_mib=${peak.toFixed(1)}` });
  } catch (error) {
    self.postMessage({ line: `m=${m} t=${t} FAILED ${error}` });
  }
};
