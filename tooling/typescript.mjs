import ts from 'typescript'
import fs from 'node:fs'
export async function load(url,context,next){
 if(!url.endsWith('.ts'))return next(url,context)
 return {shortCircuit:true,format:'module',source:ts.transpileModule(fs.readFileSync(new URL(url),'utf8'),{compilerOptions:{module:ts.ModuleKind.ESNext,target:ts.ScriptTarget.ES2020}}).outputText}
}
