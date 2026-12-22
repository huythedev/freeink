// FreeInk Electron main process: one local editor, OS document opens and safe close.
'use strict';
const {app,BrowserWindow,ipcMain,shell,dialog}=require('electron');
const path=require('node:path');
const {makeServer}=require('./server');
const {setupUpdater}=require('./updater');
const desktopFiles=require('./desktop-files');
const {createBridge}=require('./bridge');
const {createDocumentQueue,createFileRegistry,sanitizeFileName}=desktopFiles;
const MAX_BYTES=desktopFiles.MAX_BYTES||75*1024*1024;
const PORT=17873; // Stable origin preserves existing IndexedDB notes across upgrades.
const ORIGIN=`http://127.0.0.1:${PORT}`;
let server=null,win=null,rendererReady=false,allowClose=false,closeRequest=0,closeTimer=null;
const files=typeof createFileRegistry==='function'?createFileRegistry():null;
const documents=createDocumentQueue({registry:files,notify:()=>{if(rendererReady&&!win?.isDestroyed())win.webContents.send('freeink:open-document')}});
// Only packaged Windows builds contain the native app; without it this stays the old editor.
const nativeName=process.platform==='win32'?'FreeInk.exe':'FreeInk';
const bridge=createBridge({
  bundled:path.join(app.isPackaged?process.resourcesPath:__dirname,'native',nativeName),
  // Not beside this app: its installer closes every program whose path starts like its own.
  home:path.join(process.env.LOCALAPPDATA||app.getPath('userData'),'FreeInk Native'),
  userData:app.getPath('userData'),version:app.getVersion()});
const documentPaths=(argv,cwd=process.cwd())=>argv.filter(arg=>!arg.startsWith('-')&&path.extname(arg).toLowerCase()==='.freeink').map(arg=>path.resolve(cwd,arg));
let handingOver=false;
const BRIDGE_TEXT={
  en:{ok:'OK',open:'Open the new FreeInk',stay:'Keep using the old one',
    failed:'Your notes could not be moved to the new FreeInk',failedMore:'Nothing is lost. The old FreeInk opens with all your notes, as before.',
    some:'Some notes could not be moved to the new FreeInk',someMore:'They are safe in the old FreeInk. All other notes were moved.',
    start:'The new FreeInk did not start',startMore:'The old FreeInk opens instead. It does not show notes you made in the new one.'},
  vi:{ok:'OK',open:'Mở FreeInk mới',stay:'Tiếp tục dùng bản cũ',
    failed:'Không thể chuyển ghi chú sang FreeInk mới',failedMore:'Không có gì bị mất. FreeInk cũ sẽ mở với đầy đủ ghi chú như trước.',
    some:'Một số ghi chú không thể chuyển sang FreeInk mới',someMore:'Chúng vẫn an toàn trong FreeInk cũ. Các ghi chú khác đã được chuyển.',
    start:'FreeInk mới không khởi động được',startMore:'FreeInk cũ sẽ mở thay thế. Bản này không hiển thị ghi chú bạn đã tạo trong bản mới.'}
};
/** True when the native app took over and this one can end. */
async function moveToNative(){
  let text=BRIDGE_TEXT.en;
  const page=async code=>{const value=await win.webContents.executeJavaScript(code);if(value?.lang==='vi')text=BRIDGE_TEXT.vi;return value};
  try{
    await win.loadURL(ORIGIN+'/bridge.html');
    const {failed}=await bridge.move(page);
    if(failed.length){
      const answer=await dialog.showMessageBox(win,{type:'warning',buttons:[text.stay,text.open],defaultId:0,cancelId:0,title:'FreeInk',message:text.some,detail:text.someMore+'\n\n'+failed.slice(0,10).join('\n')});
      if(answer.response!==1){bridge.giveUp();return false}
    }
    bridge.finish();return true;
  }catch(error){
    console.error('Moving to the native app failed',error);
    if(win.isDestroyed())return true; // closed by the user: try again next time
    try{bridge.giveUp()}catch(more){console.error(more)}
    await dialog.showMessageBox(win,{type:'warning',buttons:[text.ok],title:'FreeInk',message:text.failed,detail:text.failedMore+'\n\n'+error.message});
    return false;
  }
}
const trusted=event=>win&&!win.isDestroyed()&&event.sender===win.webContents&&event.senderFrame?.url?.startsWith(ORIGIN+'/');
const SAVE_FILTERS={
  pdf:[{name:'PDF Document',extensions:['pdf']}],
  png:[{name:'PNG Image',extensions:['png']}],
  jpg:[{name:'JPEG Image',extensions:['jpg','jpeg']}],
  freeink:[{name:'FreeInk Notebook',extensions:['freeink']}]
};
const OPENABLE_EXTS=new Set(['.pdf','.png','.jpg','.jpeg']);
function focusWindow(){if(!win||win.isDestroyed())return;if(win.isMinimized())win.restore();win.show();win.focus()}
function clearCloseRequest(){clearTimeout(closeTimer);closeTimer=null;closeRequest=0}
function armCloseTimeout(requestId){
  closeTimer=setTimeout(async()=>{
    if(closeRequest!==requestId||win.isDestroyed())return;
    const result=await dialog.showMessageBox(win,{type:'warning',buttons:['Keep waiting','Close without saving'],defaultId:0,cancelId:0,title:'FreeInk is still saving',message:'The editor has not finished saving. Closing now may lose your latest changes.'});
    if(closeRequest!==requestId||win.isDestroyed())return;
    if(result.response===1){allowClose=true;clearCloseRequest();win.close()}else armCloseTimeout(requestId);
  },10000);closeTimer.unref?.();
}
if(!app.requestSingleInstanceLock())app.quit();
else{
  documents.enqueue(process.argv.slice(1));
  app.on('second-instance',(_event,argv,cwd)=>{if(handingOver){bridge.start(documentPaths(argv.slice(1),cwd));return}documents.enqueue(argv,cwd);focusWindow()});
  app.on('open-file',(event,file)=>{event.preventDefault();documents.enqueue([file]);focusWindow()});
  ipcMain.handle('freeink:version',event=>{if(trusted(event))return {version:app.getVersion(),packaged:app.isPackaged}});
  ipcMain.handle('freeink:renderer-ready',event=>{if(trusted(event))rendererReady=true});
  ipcMain.handle('freeink:next-document',event=>trusted(event)?documents.next():null);
  ipcMain.handle('freeink:open-file-dialog',async event=>{
    if(!trusted(event)||!files||typeof dialog.showOpenDialog!=='function')return null;
    const picked=await dialog.showOpenDialog(win,{properties:['openFile'],filters:[{name:'FreeInk Notebook',extensions:['freeink','json']}]});
    if(picked.canceled||!picked.filePaths?.length)return {canceled:true};
    const filePath=picked.filePaths[0];
    const opened=await files.readFreeInk(filePath);
    const linkable=path.extname(filePath).toLowerCase()==='.freeink';
    const fileId=linkable?files.register(filePath,{linkable:true,format:'freeink'}):null;
    return {canceled:false,fileId,name:opened.name,bytes:opened.bytes};
  });
  ipcMain.handle('freeink:save-file-dialog',async(event,options={})=>{
    if(!trusted(event)||!files||typeof dialog.showSaveDialog!=='function')return null;
    const format=Object.prototype.hasOwnProperty.call(SAVE_FILTERS,options?.format)?options.format:null;
    if(!format)throw Error('Unsupported save format');
    const ext=format==='jpg'?'.jpg':'.'+format;
    const clean=sanitizeFileName?sanitizeFileName(options.defaultName,'FreeInk Note'):String(options.defaultName||'FreeInk Note');
    const defaultPath=clean.toLowerCase().endsWith(ext)?clean:clean+ext;
    const picked=await dialog.showSaveDialog(win,{defaultPath,filters:SAVE_FILTERS[format]});
    if(picked.canceled||!picked.filePath)return {canceled:true};
    const target=picked.filePath;
    await files.writeAtomic(target,options.bytes);
    const linkable=format==='freeink'&&options.linkable!==false&&path.extname(target).toLowerCase()==='.freeink';
    const exportId=files.register(target,{linkable,format});
    return {canceled:false,fileName:path.basename(target),exportId,fileId:linkable?exportId:null};
  });
  ipcMain.handle('freeink:save-linked-file',async(event,options={})=>{
    if(!trusted(event)||!files)return null;
    const entry=files.get(options?.fileId);
    if(!entry||!entry.linkable||path.extname(entry.path).toLowerCase()!=='.freeink')throw Error('No linked .freeink file is available');
    await files.writeAtomic(entry.path,options.bytes);
    return {ok:true,fileName:entry.name,exportId:options.fileId};
  });
  ipcMain.handle('freeink:save-folder-files',async(event,options={})=>{
    if(!trusted(event)||!files||typeof dialog.showOpenDialog!=='function')return null;
    const items=Array.isArray(options?.items)?options.items:[];
    if(!items.length||items.length>200)throw Error('Invalid batch export count');
    let total=0;
    for(const item of items){total+=item?.bytes?.byteLength||0;if(total>MAX_BYTES*2)throw Error('Batch export exceeds size limit')}
    const picked=await dialog.showOpenDialog(win,{properties:['openDirectory','createDirectory']});
    if(picked.canceled||!picked.filePaths?.length)return {canceled:true};
    const dir=picked.filePaths[0];
    let firstTarget=null;
    for(const item of items){
      const safeName=sanitizeFileName?sanitizeFileName(item.name,'page.png'):path.basename(String(item.name||'page.png'));
      const target=path.join(dir,safeName);
      await files.writeAtomic(target,item.bytes);
      if(!firstTarget)firstTarget=target;
    }
    const exportId=firstTarget?files.register(firstTarget,{linkable:false,format:'image'}):null;
    return {canceled:false,folderName:path.basename(dir)||dir,count:items.length,exportId};
  });
  ipcMain.handle('freeink:reveal-file',async(event,exportId)=>{
    if(!trusted(event)||!files)return {ok:false};
    const entry=files.get(exportId);if(!entry)return {ok:false};
    if(typeof shell.showItemInFolder==='function')shell.showItemInFolder(entry.path);
    return {ok:true};
  });
  ipcMain.handle('freeink:open-exported-file',async(event,exportId)=>{
    if(!trusted(event)||!files)return {ok:false};
    const entry=files.get(exportId);
    if(!entry||!OPENABLE_EXTS.has(path.extname(entry.path).toLowerCase()))return {ok:false};
    if(typeof shell.openPath==='function'){const err=await shell.openPath(entry.path);if(err)return {ok:false,error:err}}
    return {ok:true};
  });
  ipcMain.on('freeink:close-result',async(event,result)=>{
    if(!trusted(event)||!closeRequest||result?.requestId!==closeRequest)return;
    clearCloseRequest();
    if(result.saved===true){allowClose=true;win.close()}
    else await dialog.showMessageBox(win,{type:'error',buttons:['Keep FreeInk open'],title:'Your changes could not be saved',message:'FreeInk will stay open. Export a .freeink backup before closing.',detail:String(result.error||'Local storage is unavailable').slice(0,1000)});
  });
  app.whenReady().then(async()=>{
    if(bridge.moved){
      handingOver=true;
      if(await bridge.start(documentPaths(process.argv.slice(1)))){app.quit();return}
      handingOver=false;
      const text=BRIDGE_TEXT[app.getLocale().startsWith('vi')?'vi':'en'];
      await dialog.showMessageBox({type:'warning',buttons:[text.ok],title:'FreeInk',message:text.start,detail:text.startMore});
    }
    try{server=makeServer();await new Promise((resolve,reject)=>{server.once('error',reject);server.listen(PORT,'127.0.0.1',resolve)})}
    catch(error){dialog.showErrorBox('FreeInk cannot start',`The local editor could not start on port ${PORT}.\n${error.message}`);app.quit();return}
    win=new BrowserWindow({icon:path.join(__dirname,'assets','app.png'),width:1450,height:950,minWidth:760,minHeight:530,backgroundColor:'#f0f2f6',autoHideMenuBar:true,show:false,webPreferences:{preload:path.join(__dirname,'preload.js'),nodeIntegration:false,contextIsolation:true,sandbox:true,webSecurity:true}});
    win.once('ready-to-show',()=>win.show());
    win.webContents.on('did-start-loading',()=>{rendererReady=false});
    win.webContents.on('will-navigate',(event,url)=>{if(!url.startsWith(ORIGIN+'/'))event.preventDefault()});
    win.webContents.setWindowOpenHandler(({url})=>{if(url.startsWith('https://'))shell.openExternal(url);return {action:'deny'}});
    win.on('close',event=>{
      if(allowClose||!rendererReady)return;
      event.preventDefault();if(closeRequest)return;
      closeRequest=Date.now();win.webContents.send('freeink:prepare-close',closeRequest);armCloseTimeout(closeRequest);
    });
    win.on('closed',clearCloseRequest);
    if(bridge.shouldMove&&await moveToNative()){app.quit();return}
    setupUpdater(win,{beforeInstall:()=>{allowClose=true;clearCloseRequest()},trusted});
    await win.loadURL(ORIGIN+'/');
  }).catch(error=>{dialog.showErrorBox('FreeInk cannot start',error.message);app.quit()});
  app.on('window-all-closed',()=>app.quit());
  app.on('will-quit',()=>{clearCloseRequest();server?.close()});
}
