// Gera src/locales/*.json a partir de scripts/locales-source.mjs e verifica a consistência.
import { mkdirSync, writeFileSync } from 'node:fs';
import { LANGS, T } from './locales-source.mjs';

const check = process.argv.includes('--check');
const placeholders = (s) => [...s.matchAll(/\{\{(\w+)\}\}/g)].map((m) => m[1]).sort().join(',');
const problems = [];
const out = Object.fromEntries(LANGS.map((l) => [l, {}]));
const seen = new Set();

for (const row of T) {
  const [key, ...texts] = row;
  if (seen.has(key)) problems.push(`chave duplicada: ${key}`);
  seen.add(key);
  if (texts.length !== LANGS.length) problems.push(`${key}: esperado ${LANGS.length} traduções, veio ${texts.length}`);
  const base = placeholders(texts[0] ?? '');
  texts.forEach((text, i) => {
    if (!text || !text.trim()) problems.push(`${key} [${LANGS[i]}]: vazio`);
    if (placeholders(text ?? '') !== base) problems.push(`${key} [${LANGS[i]}]: placeholders diferentes ({{…}})`);
    out[LANGS[i]][key] = text;
  });
}

if (problems.length) {
  console.error(problems.join('\n'));
  process.exit(1);
}
if (!check) {
  mkdirSync('src/locales', { recursive: true });
  for (const l of LANGS) writeFileSync(`src/locales/${l}.json`, JSON.stringify(out[l], null, 2) + '\n');
}
console.log(`${check ? 'ok' : 'gerado'}: ${seen.size} chaves × ${LANGS.length} idiomas`);
