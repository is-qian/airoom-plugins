import { build } from 'esbuild';
import { compile } from '@tailwindcss/node';
import { Scanner } from '@tailwindcss/oxide';
import { mkdir, readFile, writeFile } from 'node:fs/promises';

const entries = JSON.parse(await readFile('../catalog.json', 'utf8'));
if (process.env.WITH_EXAMPLE === '1') entries.push({ id: 'hello', entry: './Hello', exports: 'Panel' });
const shared = {
  react: 'react',
  'react/jsx-runtime': 'jsx',
  '../api': 'api',
  '../i18n': 'i18n',
  '../demoData': 'demo',
};
await mkdir('.plugins', { recursive: true });
for (const { id, entry, exports } of entries) {
  const contents =
    'export { ' +
    exports +
    ' } from ' +
    JSON.stringify(entry) +
    (id === 'hardware' ? "; export { hardwareTargets, deliveryPrompt } from './hardware'" : '');
  const result = await build({
    stdin: { contents, resolveDir: process.cwd() + '/src' },
    metafile: true,
    target: 'es2020',
    bundle: true,
    minify: true,
    write: false,
    format: 'esm',
    jsx: 'automatic',
    plugins: [
      {
        name: 'airoom-host',
        setup(builder) {
          builder.onResolve({ filter: /.*/ }, (args) =>
            Object.hasOwn(shared, args.path) ? { path: shared[args.path], namespace: 'host' } : undefined,
          );
          builder.onLoad({ filter: /.*/, namespace: 'host' }, (args) => ({
            contents: 'module.exports = globalThis.__airoomSdk.' + args.path,
          }));
        },
      },
    ],
  });
  const files = Object.keys(result.metafile.inputs).filter((p) => p.startsWith('src/'));
  const candidates = new Scanner({ sources: [] }).scanFiles(
    await Promise.all(
      files.map(async (file) => ({ content: await readFile(file, 'utf8'), extension: 'tsx' })),
    ),
  );
  const css = await compile(
    '@reference "tailwindcss/theme.css"; @import "tailwindcss/utilities.css" layer(utilities);',
    {
      base: process.cwd(),
      onDependency() {},
    },
  );
  await writeFile(
    '.plugins/' + id + '.js',
    result.outputFiles[0].text +
      '\nexport const panelStyles=' +
      JSON.stringify(css.build(candidates)) +
      ';\n',
  );
}
