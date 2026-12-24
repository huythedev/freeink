// Gets one version ready to be measured, in a folder of its own.
import {execFileSync,spawnSync} from 'node:child_process';
import fs from 'node:fs';
import {fileURLToPath} from 'node:url';

export const here=fileURLToPath(new URL('.',import.meta.url)),repo=fileURLToPath(new URL('..',import.meta.url));
export const older=(a,b)=>a.localeCompare(b,'en',{numeric:true})<0;
export const isWeb=version=>older(version,'1.0.2');

function source(version,to){
  if(fs.existsSync(to))return;
  fs.mkdirSync(to,{recursive:true});
  const tar=execFileSync('git',['archive',`v${version}`],{cwd:repo,maxBuffer:1e9});
  execFileSync('tar',['x','-C',to],{input:tar});
}

/// Leaves out what `version` does not have yet.
const suited=(text,version)=>text.replace(/ *\/\/ @since (\S+)\n([\s\S]*?) *\/\/ @end\n/g,(_,since,part)=>older(version,since)?'':part);

function build(crate,args,env){
  const run=spawnSync('cargo',args,{cwd:crate,env:{...process.env,...env},maxBuffer:1e9,encoding:'utf8'});
  const lines=run.stdout.split('\n').filter(l=>l.startsWith('{')).map(l=>JSON.parse(l));
  const wrong=lines.filter(l=>l.message?.level==='error').map(l=>l.message.rendered);
  if(run.status)throw Error(wrong.join('\n')||run.stderr.slice(-3000));
  return lines.filter(l=>l.executable&&l.target.name==='freeink-app').at(-1).executable;
}

function native(work,version){
  const folder=`${work}/native-${version}`;source(version,folder);
  const crate=folder+'/freeink-rs/crates/freeink-app',state=crate+'/src/state.rs',main=crate+'/src/main.rs';
  if(!fs.existsSync(crate+'/src/state/bench.rs'))fs.appendFileSync(state,'\n#[cfg(test)]\nmod bench;\n');
  fs.mkdirSync(crate+'/src/state',{recursive:true});
  fs.writeFileSync(crate+'/src/state/bench.rs',suited(fs.readFileSync(here+'native.rs','utf8'),version));
  // The app itself, but it scrolls and writes on its own and counts its frames.
  const text=fs.readFileSync(main,'utf8'),app='impl eframe::App for FreeInkApp {\n';
  if(!text.includes('mod live;'))fs.writeFileSync(main,text.replace(app,app+'    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {\n        live::drive(ctx, input);\n    }\n\n').replace('\nmod state;','\nmod live;\nmod state;'));
  fs.copyFileSync(here+'live.rs',crate+'/src/live.rs');
  const env={CARGO_TARGET_DIR:work+'/target'},common=['--release','-p','freeink-app','--message-format','json'];
  fs.copyFileSync(build(crate,['test','--no-run',...common],env),folder+'/measure');
  fs.copyFileSync(build(crate,['build',...common],env),folder+'/live');
  // What people got.
  if(!fs.existsSync(folder+'/FreeInk.app')){
    const zip=`FreeInk-${version}-rust-macos-arm64.zip`;
    execFileSync('gh',['release','download','v'+version,'-p',zip,'-D',folder,'--clobber'],{cwd:repo});
    execFileSync('ditto',['-x','-k',`${folder}/${zip}`,folder]);
  }
}

function web(work,version){
  const folder=`${work}/web-${version}`;source(version,folder);
  fs.rmSync(folder+'/freeink-rs',{recursive:true,force:true});
  if(!fs.existsSync(folder+'/node_modules'))execFileSync('npm',['ci','--no-audit','--no-fund','--silent'],{cwd:folder,stdio:'inherit'});
}

export function prepare(work,version){(isWeb(version)?web:native)(work,version)}
