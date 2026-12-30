import { build } from 'esbuild';
import { compile } from '@tailwindcss/node';
import { Scanner } from '@tailwindcss/oxide';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import ts from 'typescript';

const out = path.join(process.env.CARGO_TARGET_DIR || 'target', 'panels');
const shared = {
  react: 'react',
  'react/jsx-runtime': 'jsx',
  '@airoom/sdk/api': 'api',
  '@airoom/sdk/i18n': 'i18n',
  '@airoom/sdk/demoData': 'demo',
};

function checkTypes(frontend) {
  const config = ts.getParsedCommandLineOfConfigFile(path.resolve(frontend, 'tsconfig.json'), {}, ts.sys);
  const program = ts.createProgram(config.fileNames, config.options);
  const errors = [...config.errors, ...ts.getPreEmitDiagnostics(program)];
  if (errors.length) throw new Error(ts.formatDiagnostics(errors, {
    getCanonicalFileName: f => f, getCurrentDirectory: process.cwd, getNewLine: () => '\n',
  }));
  return program.getSourceFiles().filter(f => !f.fileName.includes('/node_modules/'));
}

async function checkImports(base, frontend) {
  const files = checkTypes(frontend);
  const deps = new Map();
  for (const file of files) {
    const relative = path.relative(process.cwd(), file.fileName);
    const owner = relative.startsWith(base + '/') ? frontend : relative.split('/').slice(0, 2).join('/');
    if (owner !== frontend && !owner.startsWith('shared/') && owner !== 'sdk/react') {
      throw new Error('Disallowed source: ' + relative);
    }
    if (!deps.has(owner)) {
      const pkg = JSON.parse(await readFile(owner + '/package.json', 'utf8'));
      deps.set(owner, { ...pkg.dependencies, ...pkg.peerDependencies });
    }
    for (const { fileName: specifier } of ts.preProcessFile(file.text, true, true).importedFiles) {
      if (specifier.startsWith('.')) {
        const dest = path.relative(process.cwd(), path.resolve(path.dirname(file.fileName), specifier));
        if (dest.startsWith((owner === frontend ? base : owner) + '/')) continue;
      } else {
        const dep = specifier.split('/').slice(0, specifier.startsWith('@') ? 2 : 1).join('/');
        if (!dep.startsWith('@airoom/panel-') && Object.hasOwn(deps.get(owner), dep)) continue;
      }
      throw new Error('Undeclared or cross-plugin import: ' + relative + ' -> ' + specifier);
    }
  }
}

await mkdir(out, { recursive: true });
for (const id of process.argv.slice(2)) {
  const base = id === 'hello' ? 'templates/basic' : 'extensions/' + id;
  const frontend = base + '/frontend';
  await checkImports(base, frontend);
  const result = await build({
    entryPoints: [frontend + '/src/index.tsx'],
    outfile: path.join(out, id + '.js'),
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
  const script = result.outputFiles.find(file => file.path.endsWith('.js'));
  const styles = result.outputFiles.find(file => file.path.endsWith('.css'));
  const { exports } = Object.values(result.metafile.outputs).find(output => output.entryPoint);
  if (!exports.length || exports.includes('panelStyles')) throw new Error('Invalid panel exports for ' + id);
  const files = Object.keys(result.metafile.inputs).filter((p) => p.startsWith(frontend + '/') || p.startsWith('shared/'));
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
    path.join(out, id + '.js'),
    script.text +
      '\nexport const panelStyles=' +
      JSON.stringify(css.build(candidates) + (styles?.text ?? '')) +
      ';\n',
  );
}
