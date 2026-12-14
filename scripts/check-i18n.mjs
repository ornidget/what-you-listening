// Garante que nenhuma chave de tradução fique visível: confere (1) as chaves usadas no
// código React, (2) as chaves dinâmicas e (3) tudo que o backend pode produzir.
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { LANGS } from './locales-source.mjs';

const locales = Object.fromEntries(LANGS.map((l) => [l, JSON.parse(readFileSync(`src/locales/${l}.json`, 'utf8'))]));
const problems = [];

const exists = (lang, key) => key in locales[lang] || `${key}_other` in locales[lang] || `${key}_one` in locales[lang];
const need = (key, where) => {
  for (const l of LANGS) if (!exists(l, key)) problems.push(`[${l}] chave ausente: ${key}  (${where})`);
};

const walk = (dir) =>
  readdirSync(dir).flatMap((f) => {
    const p = join(dir, f);
    return statSync(p).isDirectory() ? walk(p) : /\.(jsx?|mjs)$/.test(f) ? [p] : [];
  });

// 1) Literais que parecem chaves.
const PREFIXES = 'nav|titlebar|common|status|endpointChip|reason|nowPlaying|sources|endpoint|compat|alerts|settings|about|lang';
const literal = new RegExp(`['"\`]((?:${PREFIXES})\\.[A-Za-z0-9_.\\-]+)['"\`]`, 'g');
for (const file of walk('src').filter((f) => !f.includes('/locales/'))) {
  const text = readFileSync(file, 'utf8');
  for (const m of text.matchAll(literal)) need(m[1], file);
  // 2) Dinâmicas: `prefix.${...}` → cada prefixo precisa de ao menos uma chave.
  for (const m of text.matchAll(/`((?:nav|status|reason|compat\.[a-z]+|endpoint\.err|endpointChip|lang)\.)\$\{/g)) {
    if (!Object.keys(locales.en).some((k) => k.startsWith(m[1]))) problems.push(`prefixo sem chaves: ${m[1]} (${file})`);
  }
}

// 3) O que o backend pode produzir.
const rustList = (file, name) => {
  const src = readFileSync(file, 'utf8');
  const m = src.match(new RegExp(`${name}: &\\[&str\\] = &\\[([\\s\\S]*?)\\];`));
  if (!m) { problems.push(`lista ${name} não encontrada em ${file}`); return []; }
  return [...m[1].matchAll(/"([a-z_]+)"/g)].map((x) => x[1]);
};
const compatRs = 'src-tauri/src/compat/mod.rs';
rustList(compatRs, 'REASONS').forEach((k) => need(`compat.reason.${k}`, 'REASONS'));
rustList(compatRs, 'STEPS').forEach((k) => need(`compat.step.${k}`, 'STEPS'));
rustList(compatRs, 'EVIDENCE_KINDS').forEach((k) => need(`compat.evidence.${k}`, 'EVIDENCE_KINDS'));
rustList('src-tauri/src/compat/discovery/mod.rs', 'DISCOVERY_LIMITS').forEach((k) => need(`compat.limit.${k}`, 'DISCOVERY_LIMITS'));
rustList('src-tauri/src/source/mod.rs', 'ALL_REASONS').forEach((k) => need(`reason.${k}`, 'ALL_REASONS'));
const statuses = [...readFileSync(compatRs, 'utf8').match(/pub enum CompatStatus \{([\s\S]*?)\}/)[1].matchAll(/^\s*([A-Za-z]+),/gm)]
  .map((m) => m[1].replace(/([a-z])([A-Z])/g, '$1_$2').toLowerCase());
statuses.forEach((k) => need(`compat.status.${k}`, 'CompatStatus'));

const kb = JSON.parse(readFileSync('src-tauri/knowledge/players.json', 'utf8'));
for (const p of kb.players) for (const i of p.integrations) {
  need(`compat.method.${i.method}`, `knowledge:${p.id}`);
  need(`compat.os.${i.os}`, `knowledge:${p.id}`);
  i.limitations.forEach((k) => need(`compat.limit.${k}`, `knowledge:${p.id}`));
  i.requires.forEach((r) => need(`compat.req.${r.kind}`, `knowledge:${p.id}`));
}
['gsmtc', 'mpris'].forEach((k) => need(`compat.method.${k}`, 'adapters'));
['playing', 'paused', 'stopped'].forEach((k) => need(`status.${k}`, 'PlaybackStatus'));
['running', 'starting', 'error', 'stopped'].forEach((k) => need(`endpointChip.${k}`, 'ServerStatus'));
['port_in_use', 'permission_denied', 'other'].forEach((k) => need(`endpoint.err.${k}`, 'ServerError'));
LANGS.filter((l) => l !== 'en').forEach((l) => need(`lang.${l}`, 'LANGUAGES'));

if (problems.length) {
  console.error([...new Set(problems)].join('\n'));
  process.exit(1);
}
console.log(`ok: nenhuma chave visível (${Object.keys(locales.en).length} chaves, ${LANGS.length} idiomas)`);
