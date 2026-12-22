'use strict';
const assert=require('node:assert/strict'),fs=require('node:fs/promises'),path=require('node:path'),os=require('node:os'),vm=require('node:vm'),{EventEmitter}=require('node:events');
const {createDocumentQueue,createFileRegistry,sanitizeFileName,MAX_BYTES}=require('../desktop-files');
(async()=>{
 const dir=await fs.mkdtemp(path.join(os.tmpdir(),'freeink-open-'));
 try{
  assert.equal(sanitizeFileName('../../evil:name?.pdf'),'evil_name_.pdf');
  const name='ghi chú with spaces.FREEINK',file=path.join(dir,name);await fs.writeFile(file,'{"pages":[{"items":[]}]}');
  const reg=createFileRegistry();
  const queue=createDocumentQueue({registry:reg});queue.enqueue(['--ignored.freeink','photo.png',name,name],dir);assert.equal(queue.length,1);
  const opened=await queue.next();assert.equal(opened.name,name);assert(opened.fileId,'OS open must register a linkable fileId');assert.match(new TextDecoder().decode(opened.bytes),/pages/);assert.equal(await queue.next(),null);
  assert.equal(reg.get(opened.fileId).path,path.resolve(dir,name));
  const atomicTarget=path.join(dir,'atomic.freeink');
  await reg.writeAtomic(atomicTarget,new TextEncoder().encode('{"v":1}'));
  assert.equal(await fs.readFile(atomicTarget,'utf8'),'{"v":1}');
  await assert.rejects(reg.writeAtomic(atomicTarget,new Uint8Array(MAX_BYTES+1)),/75 MB/);
  queue.enqueue(['missing.freeink'],dir);assert.match((await queue.next()).error,/Could not open/);
  const huge=createDocumentQueue({io:{open:async()=>({stat:async()=>({isFile:()=>true,size:MAX_BYTES+1}),close:async()=>{}})}});huge.enqueue(['huge.freeink']);assert.match((await huge.next()).error,/75 MB/);
  for(let i=0;i<40;i++)queue.enqueue([i+'.freeink']);assert.equal(queue.length,32,'OS open queue must be bounded');
  const source=await fs.readFile(path.join(__dirname,'../electron.js'),'utf8');
  async function boot(lock){
   const app=new EventEmitter();let quit=0,serverClosed=0,servers=0,window,updaterOptions;
   Object.assign(app,{isPackaged:true,getPath:()=>dir,requestSingleInstanceLock:()=>lock,quit:()=>quit++,getVersion:()=> '0.2.6',whenReady:()=>Promise.resolve()});
   const handlers=new Map(),ipcMain=new EventEmitter();ipcMain.handle=(channel,fn)=>handlers.set(channel,fn);
   const messages=[],dialogs=[],revealed=[],openedPaths=[];
   let nextSavePath=path.join(dir,'exported.pdf'),nextOpenPaths=[file];
   class Window extends EventEmitter{
    constructor(){super();window=this;this.webContents=new EventEmitter();Object.assign(this.webContents,{send:(...args)=>messages.push(args),setWindowOpenHandler(){}});this.closed=false;this.focused=0}
    isDestroyed(){return this.closed}isMinimized(){return false}restore(){}show(){}focus(){this.focused++}
    loadURL(url){this.url=url;return Promise.resolve()}
    close(){const event={preventDefault(){this.prevented=true}};this.emit('close',event);if(!event.prevented){this.closed=true;this.emit('closed')}}
   }
   const electron={
    app,BrowserWindow:Window,ipcMain,
    shell:{openExternal(){},showItemInFolder(p){revealed.push(p)},async openPath(p){openedPaths.push(p);return ''}},
    dialog:{
     showErrorBox(){},
     async showMessageBox(_win,options){dialogs.push(options);return {response:0}},
     async showSaveDialog(_win,options){dialogs.push(options);return {canceled:false,filePath:nextSavePath}},
     async showOpenDialog(_win,options){dialogs.push(options);return {canceled:false,filePaths:nextOpenPaths}}
    }
   };
   const context={require:name=>name==='electron'?electron:name==='./server'?{makeServer(){servers++;const server=new EventEmitter();server.listen=(_port,_host,cb)=>cb();server.close=()=>serverClosed++;return server}}:name==='./desktop-files'?{createDocumentQueue,createFileRegistry,sanitizeFileName,MAX_BYTES}:name==='./bridge'?{createBridge:()=>({moved:false,shouldMove:false})}:name==='./updater'?{setupUpdater(_window,options){updaterOptions=options}}:require(name),__dirname:path.join(__dirname,'..'),process:{argv:['FreeInk.exe',file],cwd:()=>dir,env:{},platform:'win32',resourcesPath:dir},setTimeout:()=>({unref(){}}),clearTimeout,Date,console};
   vm.runInNewContext(source,context);await new Promise(resolve=>setImmediate(resolve));
   return {app,handlers,ipcMain,messages,dialogs,revealed,openedPaths,setNextSavePath:p=>nextSavePath=p,setNextOpenPaths:p=>nextOpenPaths=p,get window(){return window},get servers(){return servers},get quit(){return quit},get serverClosed(){return serverClosed},get updaterOptions(){return updaterOptions}};
  }
  const secondary=await boot(false);assert.equal(secondary.quit,1);assert.equal(secondary.servers,0,'second instance must not start another server or renderer');
  const running=await boot(true),win=running.window,event={sender:win.webContents,senderFrame:{url:win.url}};
  const untrusted={sender:{}};
  assert.equal(await running.handlers.get('freeink:next-document')(untrusted),null);
  assert.equal(await running.handlers.get('freeink:save-file-dialog')(untrusted,{format:'pdf',bytes:new Uint8Array([1])}),null);
  assert.equal(await running.handlers.get('freeink:save-linked-file')(untrusted,{fileId:'x',bytes:new Uint8Array([1])}),null);
  assert.equal(await running.handlers.get('freeink:open-file-dialog')(untrusted),null);
  assert.equal((await running.handlers.get('freeink:reveal-file')(untrusted,'x')).ok,false);
  assert.equal((await running.handlers.get('freeink:open-exported-file')(untrusted,'x')).ok,false);

  running.handlers.get('freeink:renderer-ready')(event);
  const osDoc=await running.handlers.get('freeink:next-document')(event);
  assert.equal(osDoc.name,name);assert(osDoc.fileId);

  // Save PDF via native dialog + reveal + open
  const pdfPath=path.join(dir,'note.pdf');running.setNextSavePath(pdfPath);
  const savedPdf=await running.handlers.get('freeink:save-file-dialog')(event,{defaultName:'note',format:'pdf',bytes:new TextEncoder().encode('%PDF-1.4')});
  assert.equal(savedPdf.canceled,false);assert.equal(savedPdf.fileName,'note.pdf');assert(savedPdf.exportId);assert.equal(savedPdf.fileId,null);
  assert.equal(await fs.readFile(pdfPath,'utf8'),'%PDF-1.4');
  assert.equal((await running.handlers.get('freeink:reveal-file')(event,savedPdf.exportId)).ok,true);
  assert.equal(running.revealed.at(-1),pdfPath);
  assert.equal((await running.handlers.get('freeink:open-exported-file')(event,savedPdf.exportId)).ok,true);
  assert.equal(running.openedPaths.at(-1),pdfPath);

  // Save As .freeink + save-linked-file overwrite + open-exported-file refuses .freeink
  const linkedPath=path.join(dir,'linked.freeink');running.setNextSavePath(linkedPath);
  const savedFi=await running.handlers.get('freeink:save-file-dialog')(event,{defaultName:'linked',format:'freeink',linkable:true,bytes:new TextEncoder().encode('{"v":1}')});
  assert(savedFi.fileId);
  assert.equal((await running.handlers.get('freeink:open-exported-file')(event,savedFi.exportId)).ok,false,'non-previewable files must not be launched via shell.openPath');
  const updatedFi=await running.handlers.get('freeink:save-linked-file')(event,{fileId:savedFi.fileId,bytes:new TextEncoder().encode('{"v":2}')});
  assert.equal(updatedFi.ok,true);assert.equal(await fs.readFile(linkedPath,'utf8'),'{"v":2}');

  // Batch folder export sanitizes filenames
  const outDir=path.join(dir,'images');await fs.mkdir(outDir);running.setNextOpenPaths([outDir]);
  const folderRes=await running.handlers.get('freeink:save-folder-files')(event,{items:[{name:'../page 1.png',bytes:new Uint8Array([1,2,3])},{name:'page 2.png',bytes:new Uint8Array([4,5])}]});
  assert.equal(folderRes.canceled,false);assert.equal(folderRes.count,2);
  assert.equal((await fs.readFile(path.join(outDir,'page 1.png'))).length,3);

  // Open .freeink via native dialog
  running.setNextOpenPaths([linkedPath]);
  const pickedFi=await running.handlers.get('freeink:open-file-dialog')(event);
  assert.equal(pickedFi.canceled,false);assert.equal(pickedFi.name,'linked.freeink');assert.equal(pickedFi.fileId,savedFi.fileId);

  running.app.emit('second-instance',{},['FreeInk.exe',file],dir);assert.equal(win.focused,1);assert(running.messages.some(([type])=>type==='freeink:open-document'));
  win.close();assert(!win.closed);const id=running.messages.at(-1)[1];
  running.ipcMain.emit('freeink:close-result',event,{requestId:id,saved:false,error:'Quota'});await new Promise(resolve=>setImmediate(resolve));assert(!win.closed);assert(running.dialogs.length>=1);
  running.app.emit('before-quit');assert.equal(running.serverClosed,0,'server must remain available while the editor saves');
  win.close();const next=running.messages.at(-1)[1];running.ipcMain.emit('freeink:close-result',event,{requestId:next,saved:true});assert(win.closed);
  running.app.emit('will-quit');assert.equal(running.serverClosed,1);
  const update=await boot(true);update.handlers.get('freeink:renderer-ready')({sender:update.window.webContents,senderFrame:{url:update.window.url}});update.updaterOptions.beforeInstall();update.window.close();assert(update.window.closed,'an update that already flushed saves must not deadlock on another close handshake');
  console.log('Desktop: single instance, OS file queue, file registry, native save/open/folder/reveal IPC, untrusted IPC, close saves and update exit pass.');
 }finally{await fs.rm(dir,{recursive:true,force:true})}
})().catch(error=>{console.error(error);process.exitCode=1});
