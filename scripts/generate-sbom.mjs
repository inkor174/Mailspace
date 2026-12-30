import { readFileSync, writeFileSync } from 'node:fs';
import { execSync } from 'node:child_process';

const components = new Map();
const add = (name, version, ecosystem) => {
  if (!name || !version) return;
  const npmName = name.startsWith('@')
    ? `%40${name.slice(1).split('/').map(encodeURIComponent).join('/')}`
    : encodeURIComponent(name);
  const purl = ecosystem === 'cargo'
    ? `pkg:cargo/${encodeURIComponent(name)}@${version}`
    : `pkg:npm/${npmName}@${version}`;
  components.set(purl, { type: 'library', name, version, purl });
};

const cargo = readFileSync('Cargo.lock', 'utf8');
for (const block of cargo.split(/^\[\[package\]\]\s*$/m).slice(1)) {
  const name = block.match(/^name = "([^"]+)"/m)?.[1];
  const version = block.match(/^version = "([^"]+)"/m)?.[1];
  add(name, version, 'cargo');
}

const roots = JSON.parse(execSync('pnpm list --json --depth Infinity', { encoding: 'utf8', maxBuffer: 20 * 1024 * 1024 }));
const seen = new Set();
function walk(node, name = node?.name) {
  if (!node || typeof node !== 'object' || seen.has(node)) return;
  seen.add(node);
  add(name, node.version, 'npm');
  for (const [childName, child] of Object.entries({ ...node.dependencies, ...node.devDependencies, ...node.optionalDependencies })) walk(child, childName);
}
for (const root of roots) walk(root);

const output = process.argv[2] ?? 'sbom.json';
writeFileSync(output, JSON.stringify({
  bomFormat: 'CycloneDX', specVersion: '1.5', serialNumber: `urn:uuid:${crypto.randomUUID()}`, version: 1,
  metadata: { component: { type: 'application', name: 'MailSpace', version: JSON.parse(readFileSync('package.json', 'utf8')).version } },
  components: [...components.values()].sort((a, b) => a.purl.localeCompare(b.purl)),
}, null, 2));
process.stdout.write(`Wrote ${components.size} components to ${output}\n`);
