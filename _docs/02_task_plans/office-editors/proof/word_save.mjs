import { readFileSync, writeFileSync } from 'node:fs';
import { createYrsSession, saveYrsDocx, preloadDocxEngine } from '@betteroffice/docx/yrs';
const [f, out] = process.argv.slice(2), name = f.split('/').pop(), src = new Uint8Array(readFileSync(f)), t0 = Date.now(), k = {}; let id = 1;
const hit = s => k[s] = (k[s] || 0) + 1; const msg = e => String(e?.message ?? e).replace(/\s+/g, ' ').slice(0, 110);
const open = async () => { const s = await createYrsSession({ clientId: ++id }); s.openDocx(src.slice(), true); return s; };
let a; try { await preloadDocxEngine?.(); a = await open(); } catch (e) { console.log(name, 'OPEN ERR', msg(e)); process.exit(); }
const ps = []; for (const st of ['body', ...[0, 1].flatMap(t => [0, 1].flatMap(r => [0, 1].map(c => `body:t${t}:r${r}c${c}`)))]) { try { for (const p of a.paragraphs(st)) if (p.text.length > 1) ps.push([st, p.paraId, p.text.length]); } catch {} }
let slow = 0, n = 0; const step = Math.max(1, Math.ceil(ps.length / 25));
for (let i = 0; i < ps.length; i += step) for (const what of ['type', 'split']) { if (Date.now() - t0 > 25000) { hit('time up'); i = 1e9; break; }
  const [story, paraId, len] = ps[i], s = await open(); try { const at = { story, paraId, offset: len >> 1 }; what === 'type' ? s.insertText(at, 'typed ') : s.splitParagraph(at); } catch (e) { hit(`${what} EDIT REFUSED ${msg(e)}`); s.destroy(); continue; }
  try { const t = Date.now(), r = await saveYrsDocx(s); slow = Math.max(slow, Date.now() - t); writeFileSync(`${out}/${name}.${what}.${n++}.docx`, r.bytes); hit(`${what}${story === 'body' ? '' : ' in table'} saved`); } catch (e) { hit(`${what} SAVE REFUSED ${msg(e)}`); } s.destroy(); }
console.log(name, 'paragraphs', ps.length, 'slowest save', slow, 'ms', JSON.stringify(k)); process.exit();
