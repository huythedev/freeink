'use strict';
/** Moves people from this Electron app to the native FreeInk that ships inside it.
 * Once: copy every note to a folder, start the native app on it, wait until its window works and
 * it has saved the notes. After that this app only starts the native one.
 * The old notes are never changed or deleted. If anything fails, the old editor opens as before.
 */
const fs=require('node:fs');
const path=require('node:path');
const {spawn}=require('node:child_process');

function writeSafely(file,text){
  const tmp=file+'.tmp',handle=fs.openSync(tmp,'w');
  try{fs.writeFileSync(handle,text);fs.fsyncSync(handle)}finally{fs.closeSync(handle)}
  fs.renameSync(tmp,file);
  if(fs.readFileSync(file,'utf8')!==text)throw Error(`${path.basename(file)} was not written correctly`);
}
function readJson(file){try{return JSON.parse(fs.readFileSync(file,'utf8'))}catch{return null}}
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));

function createBridge({bundled,home,userData,version}){
  const program=path.join(home,path.basename(bundled));
  const stateFile=path.join(userData,'native-app.json');
  const folder=path.join(userData,'notes-for-native-app');
  let state=readJson(stateFile);
  const remember=status=>{state={status,version};writeSafely(stateFile,JSON.stringify(state))};
  /** The native app updates itself, so an existing copy may be newer than the bundled one. */
  function install(){
    if(fs.existsSync(program))return;
    fs.mkdirSync(home,{recursive:true});
    fs.copyFileSync(bundled,program+'.tmp');fs.renameSync(program+'.tmp',program);
  }
  function launch(args){
    const child=spawn(program,args,{detached:true,stdio:'ignore',cwd:home,env:{...process.env,FREEINK_FROM_OLD_APP:'1'}});
    const ended=new Promise(resolve=>{child.once('error',()=>resolve(1));child.once('exit',code=>resolve(code??1))});
    child.unref();return {child,ended};
  }
  return {
    get moved(){return state?.status==='moved'},
    /** Not again after a failure of this version: the old editor should open at once. */
    get shouldMove(){return fs.existsSync(bundled)&&state?.status!=='moved'&&!(state?.status==='failed'&&state.version===version)},
    folder,
    giveUp(){remember('failed')},
    finish(){remember('moved')},
    /** False when the native app does not start. It answers 0 if its window was already open. */
    async start(files,patience=5000){
      try{install()}catch(error){console.error(error);if(!fs.existsSync(program))return false}
      const {ended}=launch(files);
      return (await Promise.race([ended,wait(patience).then(()=>0)]))===0;
    },
    /** `page(code)` runs code in bridge.html. Returns {moved, failed, lang}. */
    async move(page,patience=180000){
      const list=await page('FreeInkBridge.list()');
      fs.mkdirSync(folder,{recursive:true});
      const notes=[],failed=[];
      for(let i=0;i<list.count;i++){
        const {json,error,...note}=await page(`FreeInkBridge.note(${i})`);
        if(error){failed.push(`${note.title}: ${error}`);continue}
        const file=String(i+1).padStart(5,'0')+'.freeink';
        writeSafely(path.join(folder,file),json);notes.push({...note,file});
      }
      const result=path.join(folder,'result.json');fs.rmSync(result,{force:true});
      writeSafely(path.join(folder,'library.json'),JSON.stringify({notes,current:list.current,lang:list.lang}));
      install();
      const {child,ended}=launch([folder]);let exit=null;ended.then(code=>exit=code);
      for(const end=Date.now()+patience;;await wait(200)){
        const report=readJson(result);
        if(report){
          if(report.error)throw Error(report.error);
          return {moved:report.moved,failed:[...failed,...report.failed],lang:list.lang};
        }
        // 0 means that a window was already open and got the folder.
        if(exit!==null&&exit!==0)throw Error(`The new FreeInk stopped (${exit})`);
        if(Date.now()>end){try{child.kill()}catch{}throw Error('The new FreeInk did not answer')}
      }
    }
  };
}
module.exports={createBridge};
