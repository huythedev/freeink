/** What an update of the old Electron FreeInk installs: it moves the notes to the native app inside
 * this package, and later only starts that app. The old notes are never changed or deleted. */
'use strict';
const {app,BrowserWindow,dialog,shell}=require('electron');
const fs=require('node:fs');
const path=require('node:path');
const {createBridge}=require('./bridge');
const ORIGIN='http://127.0.0.1:17873'; // Chromium keeps the notes of the old app under this address.
const PAGES={'/bridge.html':'text/html','/bridge-page.js':'text/javascript','/assets/app.png':'image/png'};
const OLD_APP='https://github.com/freeink-app/freeink/releases/tag/v1.0.1';
const WEBSITE='https://freeink.huythedev.com/';
const nativeName=process.platform==='win32'?'FreeInk.exe':'FreeInk';
const bridge=createBridge({
  bundled:path.join(app.isPackaged?process.resourcesPath:__dirname,'native',nativeName),
  // Not beside this app: its installer closes every program whose path starts like its own.
  home:path.join(process.env.LOCALAPPDATA||app.getPath('userData'),'FreeInk Native'),
  userData:app.getPath('userData')});
const notebooks=(argv,cwd=process.cwd())=>argv.filter(arg=>!arg.startsWith('-')&&path.extname(arg).toLowerCase()==='.freeink').map(arg=>path.resolve(cwd,arg));
const TEXT={
  en:{ok:'OK',again:'Try again',old:'Get the old FreeInk',close:'Close',website:'Download FreeInk',
    failed:'Your notes could not be moved to the new FreeInk',failedMore:'Nothing is lost: they are still on this computer. If it fails again, install the old FreeInk 1.0.1. It opens with all your notes.',
    some:'Some notes could not be moved to the new FreeInk',someMore:'All other notes were moved. These are still on this computer, and the old FreeInk 1.0.1 opens them:',
    start:'The new FreeInk did not start',startMore:'Your notes are safe. Download FreeInk and install it again.'},
  vi:{ok:'OK',again:'Thử lại',old:'Tải FreeInk cũ',close:'Đóng',website:'Tải FreeInk',
    failed:'Không thể chuyển ghi chú sang FreeInk mới',failedMore:'Không có gì bị mất: ghi chú vẫn còn trên máy này. Nếu vẫn lỗi, hãy cài lại FreeInk 1.0.1. Bản đó mở được đầy đủ ghi chú.',
    some:'Một số ghi chú không thể chuyển sang FreeInk mới',someMore:'Các ghi chú khác đã được chuyển. Những ghi chú này vẫn còn trên máy và FreeInk 1.0.1 mở được:',
    start:'FreeInk mới không khởi động được',startMore:'Ghi chú của bạn vẫn an toàn. Hãy tải FreeInk và cài lại.'}
};
let win=null,text=TEXT.en;
const ask=(message,detail,buttons)=>{
  const options={type:'warning',title:'FreeInk',message,detail,buttons,defaultId:0,cancelId:buttons.length-1};
  return (win?dialog.showMessageBox(win,options):dialog.showMessageBox(options)).then(({response})=>buttons[response]);
};
/** Runs code in bridge.html. */
async function page(code){
  const value=await win.webContents.executeJavaScript(code);
  if(value?.lang)text=TEXT[value.lang];
  return value;
}
async function move(){
  win=new BrowserWindow({icon:path.join(__dirname,'assets','app.png'),width:560,height:380,backgroundColor:'#f0f2f6',autoHideMenuBar:true});
  // No server: a port can be taken by another program.
  win.webContents.session.protocol.handle('http',({url})=>{
    const {origin,pathname}=new URL(url),type=origin===ORIGIN&&PAGES[pathname];
    return type?new Response(fs.readFileSync(path.join(__dirname,pathname)),{headers:{'Content-Type':type}}):new Response(null,{status:404});
  });
  for(;;){
    try{
      await win.loadURL(ORIGIN+'/bridge.html');
      const {failed}=await bridge.move(page);
      bridge.finish();
      if(failed.length&&await ask(text.some,text.someMore+'\n\n'+failed.slice(0,10).join('\n'),[text.old,text.ok])===text.old)await shell.openExternal(OLD_APP);
      return;
    }catch(error){
      console.error('Moving to the native app failed',error);
      if(win.isDestroyed())return; // closed by the user: again next time
      const answer=await ask(text.failed,text.failedMore+'\n\n'+error.message,[text.again,text.old,text.close]);
      if(answer===text.old)await shell.openExternal(OLD_APP);
      if(answer!==text.again)return;
    }
  }
}
async function open(files){
  if(!await bridge.start(files)&&await ask(text.start,text.startMore,[text.website,text.close])===text.website)await shell.openExternal(WEBSITE);
}
if(!app.requestSingleInstanceLock())app.quit();
else{
  app.on('second-instance',(_event,argv,cwd)=>{if(bridge.moved)open(notebooks(argv.slice(1),cwd));else win?.focus()});
  app.whenReady().then(async()=>{
    if(app.getLocale().startsWith('vi'))text=TEXT.vi;
    const files=notebooks(process.argv.slice(1)),first=!bridge.moved;
    if(first)await move();
    // Moving has already opened the native app.
    if(bridge.moved&&(!first||files.length))await open(files);
    app.quit();
  }).catch(error=>{dialog.showErrorBox('FreeInk cannot start',error.message);app.quit()});
  app.on('window-all-closed',()=>app.quit());
}
