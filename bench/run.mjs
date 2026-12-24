#!/usr/bin/env node
// node bench/run.mjs <work folder> <performance.json> [--rounds 3] <version>...
// Measures released versions one after the other and puts every single result into the JSON file
// that performance.html shows. Results of the same version are replaced, others stay.
import {execFileSync,spawn,spawnSync} from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {here,repo,isWeb,older,prepare} from './prepare.mjs';
import {files} from './workload.mjs';
import {connect,fill,launch,measure,until,wait} from './web.mjs';

const args=process.argv.slice(2),flag=args.indexOf('--rounds'),rounds=flag<0?3:+args.splice(flag,2)[1];
const [work,target,...versions]=args.map((a,i)=>i<2?path.resolve(a):a);
if(!versions.length)throw Error('node bench/run.mjs <work folder> <performance.json> [--rounds 3] <version>...');
for(const s of ['SIGTERM','SIGINT'])process.on(s,()=>process.exit(1));
const say=(...a)=>console.log(new Date().toISOString().slice(11,19),...a);
const sh=(cmd,...a)=>execFileSync(cmd,a,{cwd:repo,maxBuffer:1e9,encoding:'utf8'});

const data=fs.existsSync(target)?JSON.parse(fs.readFileSync(target)):{units:{},results:{},failed:{}};
/// One line for each measurement, so that the file can be read and compared.
const keep=()=>fs.writeFileSync(target,JSON.stringify(data,null,1).replace(/\[\s+([^\[\]{}]*?)\s+\]/g,(_,list)=>`[${list.replace(/\s+/g,'')}]`)+'\n');
const teller=(version,start)=>{
  const mine=data.results[version]??={},seen=new Set();
  const tell=(id,x,unit,value)=>{
    data.units[id]=unit;const all=(mine[id]??={})[x]??=[];
    if(start&&!seen.has(id+x)){all.length=0;seen.add(id+x)}
    all.push(value>=100?Math.round(value):+value.toPrecision(3));
  };
  tell.failed=(id,why)=>{(data.failed[version]??={})[id]=why};
  return tell;
};

/// Name, date, sizes and packages of every release.
function releases(){
  const list=JSON.parse(sh('gh','release','list','-L','100','--json','tagName,publishedAt')).filter(r=>/^v\d/.test(r.tagName));
  data.releases=list.map(({tagName,publishedAt})=>{
    const version=tagName.slice(1),known=data.releases?.find(r=>r.version===version);if(known)return known;
    const {assets}=JSON.parse(sh('gh','release','view',tagName,'--json','assets')),size=(...ends)=>ends.map(e=>assets.find(a=>a.name.startsWith(`FreeInk-${version}-`)&&a.name.endsWith(e))?.size).find(Boolean);
    const web=isWeb(version),show=file=>sh('git','show',`${tagName}:${file}`);
    const packages=web?Object.keys(JSON.parse(show('package-lock.json')).packages).length-1:show('freeink-rs/Cargo.lock').split('[[package]]').filter(p=>p.includes('\nsource = ')).length;
    return {version,date:publishedAt.slice(0,10),web,packages,windows:web?size('x64.exe'):size('setup.exe','rust-windows-x64.exe'),program:web?undefined:size('rust-windows-x64.exe'),mac:size('.pkg','.dmg')};
  }).sort((a,b)=>older(a.version,b.version)?-1:1);
}

function machine(){
  const get=name=>sh('sysctl','-n',name).trim();
  data.machine={chip:get('machdep.cpu.brand_string'),cores:os.cpus().length,memory:os.totalmem()/2**30,system:`macOS ${sh('sw_vers','-productVersion').trim()}`,rust:sh('rustc','--version').split(' ')[1]};
}

/// The parts with a real window wait until nobody uses the computer, at most a minute.
async function alone(){
  const idle=()=>+/"HIDIdleTime" = (\d+)/.exec(sh('ioreg','-c','IOHIDSystem'))?.[1]/1e9;
  for(let i=0;i<12&&idle()<20;i++)await wait(5000);
}

const windowTool=work+'/window';
const shown=pid=>new Promise(r=>{const c=spawn(windowTool,[String(pid)]);let t='';c.stdout.on('data',d=>t+=d);c.on('exit',()=>r(+t))});
const tree=pid=>{const rows=sh('ps','-axo','pid=,ppid=').trim().split('\n').map(l=>l.trim().split(/\s+/).map(Number)),ids=[pid];for(const id of ids)ids.push(...rows.filter(r=>r[1]===id).map(r=>r[0]));return ids};
const sum=(pids,of)=>pids.reduce((all,pid)=>all+of(pid),0);
const bytes=(pid,line)=>{const m=new RegExp(line+': ([\\d.]+) (KB|MB|GB)').exec(spawnSync('footprint',[String(pid)]).stdout.toString());return m?m[1]*{KB:1/1024,MB:1,GB:1024}[m[2]]:0};
const seconds=pid=>spawnSync('ps',['-o','time=','-p',String(pid)]).stdout.toString().trim().split(':').reduce((a,b)=>a*60+ +b,0);

/// The program itself: how fast its notes are there, and what it takes while nobody touches it.
async function start(version,folder,tell){
  const web=isWeb(version),home=`${work}/home`,profile=`${work}/profile`;
  for(const [pages,runs] of [[1,3],[200,2]]){
    [home,profile].forEach(d=>fs.rmSync(d,{recursive:true,force:true}));
    if(web){const child=launch(folder,profile,true);await fill(await connect(),['n0'],pages,250);await wait(1500);const gone=new Promise(r=>child.on('exit',r));child.kill();await gone}
    else await native(version,folder,'fill',()=>{},{BENCH_DB:library(home),BENCH_NOTES:1,BENCH_PAGES:pages,BENCH_STROKES:250});
    for(let i=0;i<runs;i++){
      const from=Date.now();
      // Without the network a version cannot replace itself by a newer one.
      const child=web?launch(folder,profile):spawn('sandbox-exec',['-p','(version 1)(allow default)(deny network*)',folder+'/FreeInk.app/Contents/MacOS/FreeInk'],{stdio:'ignore',env:{...process.env,HOME:home}});
      let ready=await shown(child.pid);
      if(web){const {run}=await connect();await until(run,`window.__freeinkDebug?.getState().pageCount===${pages}&&document.querySelector('.sheet canvas')?.dataset.ready!=='false'`,'the start');ready=Date.now()}
      if(!ready)throw Error('no window');
      tell('start',pages,'ms',ready-from);
      await wait(3500);const pids=tree(child.pid),before=sum(pids,seconds);
      tell('memory',pages,'MB',sum(pids,p=>bytes(p,'Footprint')));tell('memory_peak',pages,'MB',sum(pids,p=>bytes(p,'phys_footprint_peak')));
      const clock=Date.now();await wait(4000);tell('idle_cpu',pages,'%',Math.max(0,sum(pids,seconds)-before)/((Date.now()-clock)/1e3)*100);
      const gone=new Promise(r=>child.on('exit',r));child.kill();await gone;await wait(400);
    }
  }
}

const library=home=>{const dir=home+'/Library/Application Support/org.freeink.FreeInk';fs.mkdirSync(dir,{recursive:true});return dir+'/freeink.db'};

function lines(program,args,env,tell){
  return new Promise((a,b)=>{
    const child=spawn(program,args,{env:{...process.env,...env}});let out='';
    process.once('exit',()=>child.kill());
    child.stdout.on('data',d=>out+=d);child.stderr.on('data',d=>out+=d);
    child.on('exit',code=>{
      for(const l of out.split('\n'))if(l.startsWith('BENCH ')){const {id,x,unit,value}=JSON.parse(l.slice(6));tell(id,x,unit,value)}
      code?b(Error(out.slice(-1500))):a();
    });
  });
}

const native=(version,folder,part,tell,env={})=>lines(folder+'/measure',['--exact','state::bench::bench','--nocapture'],{BENCH_PART:part,BENCH_FILES:work+'/files',BENCH_OUT:folder+'/out',...env},tell);

async function live(folder,tell){
  const home=work+'/home';fs.rmSync(home,{recursive:true,force:true});
  await native('',folder,'fill',()=>{},{BENCH_DB:library(home),BENCH_NOTES:1,BENCH_PAGES:12,BENCH_STROKES:400});
  await lines(folder+'/live',[],{BENCH_LIVE:1,HOME:home},tell);
}

/// How much of the text of a PDF can still be selected in the one that came out.
async function text(version,folder,tell){
  const pdfjs=await import(`${work}/web-1.0.1/node_modules/pdfjs-dist/legacy/build/pdf.mjs`);
  const read=async(file,limit=1e9)=>{const pdf=await pdfjs.getDocument({data:new Uint8Array(fs.readFileSync(file)),verbosity:0}).promise;let n=0;for(let i=1;i<=Math.min(limit,pdf.numPages);i++)n+=(await (await pdf.getPage(i)).getTextContent()).items.reduce((a,t)=>a+t.str.trim().length,0);return {n,pages:pdf.numPages}};
  for(const name of ['short','long']){
    const file=fs.readdirSync(folder+'/out').find(f=>f.startsWith(`pdf_export_${name}-`));if(!file)continue;
    const got=await read(`${folder}/out/${file}`),all=await read(`${work}/files/${name}.pdf`,got.pages);
    tell('pdf_text',got.pages,'%',got.n/all.n*100);
  }
}

fs.mkdirSync(work,{recursive:true});await files(work+'/files');
if(!fs.existsSync(windowTool))sh('swiftc','-O',here+'window.swift','-o',windowTool);
releases();machine();keep();
// 1.0.1 also reads the text of the PDFs.
for(const v of new Set(['1.0.1',...versions])){say('prepare',v);prepare(work,v)}
for(let round=0;round<rounds;round++)for(const version of round%2?[...versions].reverse():versions){
  const folder=`${work}/${isWeb(version)?'web':'native'}-${version}`,keepTo=teller(version,round===0);
  fs.mkdirSync(folder+'/out',{recursive:true});
  if(round===0)delete data.failed[version];
  const parts=['page','scroll','library','files','documents',...round===0?['live','start']:[]];
  for(const part of parts)for(let left=2;left--;){
    say(`round ${round+1}`,version,part);
    // Only a part that got to its end counts. One more try, as a real window can be disturbed.
    const got=[],tell=(...one)=>got.push(one);tell.failed=keepTo.failed;
    try{
      if(['live','start'].includes(part))await alone();
      if(part==='start')await start(version,folder,tell);
      else if(isWeb(version)){fs.rmSync(work+'/profile',{recursive:true,force:true});await measure(folder,work+'/profile',part,work+'/files',folder+'/out',tell)}
      else if(part==='live')await live(folder,tell);
      else await native(version,folder,part,tell);
      if(part==='documents'&&round===0)await text(version,folder,tell);
      got.forEach(one=>keepTo(...one));keep();break;
    }catch(error){say('FAILED',version,part,error.message)}
  }
}
data.measured=new Date().toISOString().slice(0,10);keep();say('done');process.exit();
