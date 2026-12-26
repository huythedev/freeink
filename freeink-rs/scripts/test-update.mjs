/** Update an old installation the way its user does, and check that every note arrives.
 *
 *   node freeink-rs/scripts/test-update.mjs windows <old setup.exe> <folder with latest.yml and the new setup>
 *   node freeink-rs/scripts/test-update.mjs native <older FreeInk.exe> <newer FreeInk.exe>
 *   node freeink-rs/scripts/test-update.mjs setup <setup.exe of the native app> <older FreeInk.exe>
 *   node freeink-rs/scripts/test-update.mjs store <older FreeInk.exe> <FreeInk.exe>  (the Microsoft Store package)
 *   node freeink-rs/scripts/test-update.mjs bridge <native program>      (any system, only the move)
 *
 * "windows", "setup" and "store" install programs and write to the profile: use a disposable computer.
 */
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {spawn,spawnSync} from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import {createRequire} from 'node:module';
import os from 'node:os';
import path from 'node:path';

const [mode,...args]=process.argv.slice(2);
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
const root=path.resolve(import.meta.dirname,'../..'),oldApp=path.join(root,'legacy-electron');
const pictures=path.join(root,'dist-test');fs.mkdirSync(pictures,{recursive:true});

async function until(what,check,seconds=120){
  let last;
  for(const end=Date.now()+seconds*1000;Date.now()<end;await wait(500)){
    try{const value=await check();if(value)return value}catch(error){last=error}
  }
  picture('timeout');
  throw Error(`Timed out: ${what}${last?` (${last.message})`:''}`);
}
const powershell=code=>spawnSync('powershell',['-NoProfile','-Command',code],{encoding:'utf8'});
function picture(name){
  if(process.platform!=='win32')return;
  const file=path.join(pictures,name+'.png').replaceAll("'","''");
  const done=powershell(`Add-Type -AssemblyName System.Windows.Forms,System.Drawing
    $s=[System.Windows.Forms.SystemInformation]::VirtualScreen;$b=New-Object System.Drawing.Bitmap $s.Width,$s.Height
    [System.Drawing.Graphics]::FromImage($b).CopyFromScreen($s.Location,[System.Drawing.Point]::Empty,$s.Size);$b.Save('${file}')`);
  if(done.status)console.log('No picture:',done.stderr);
}

/** Runs code in the page of an Electron app started with --remote-debugging-port. */
async function connect(port){
  const target=await until('the old app opens',async()=>{
    const list=await (await fetch(`http://127.0.0.1:${port}/json`)).json();
    return list.find(t=>t.type==='page'&&t.url.startsWith('http://127.0.0.1:17873/'));
  });
  const socket=new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve,reject)=>{socket.onopen=resolve;socket.onerror=reject});
  const waiting=new Map();let id=0;
  socket.onmessage=({data})=>{const m=JSON.parse(data);waiting.get(m.id)?.(m)};
  return expression=>new Promise((resolve,reject)=>{
    waiting.set(++id,({result,error})=>{
      const problem=error?.message??result?.exceptionDetails?.exception?.description;
      problem?reject(Error(problem)):resolve(result.result.value);
    });
    socket.send(JSON.stringify({id,method:'Runtime.evaluate',params:{expression,awaitPromise:true,returnByValue:true}}));
  });
}

function sampleNotes(){
  const dot='data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
  const stroke=(id,n,y)=>({id,kind:'stroke',inkVersion:2,tool:'pen',color:'#262e3a',width:3,
    points:Array.from({length:n},(_,i)=>({x:60+i%700,y:y+20*Math.sin(i/9),p:.3+.4*(i%10)/10,tx:5,ty:-5}))});
  const page=(n,k)=>({id:`p${n}-${k}`,template:['ruled','graph','dots','dark','music','blank'][k%6],items:[
    {id:`t${n}-${k}`,kind:'text',text:`Trang ${k+1}: Tiếng Việt ễ ợ ữ`,x:80,y:90,w:400,size:22,color:'#262e3a'},
    {...stroke(`s${n}-${k}`,120,300),erasures:[{width:20,points:[{x:100,y:280},{x:120,y:330}]}]},
    {id:`h${n}-${k}`,kind:'shape',shape:'ellipse',x:100,y:400,x2:300,y2:520,width:3,color:'#db464c'},
    {id:`i${n}-${k}`,kind:'image',src:dot,x:400,y:400,w:120,h:90}]});
  const notes=Array.from({length:60},(_,n)=>({id:`note-${n}`,title:n?`Ghi chú số ${n}`:'Bài giảng – ễ/ợ:"đặc biệt"',
    created:1700000000000+n,modified:1700000500000+n,pages:Array.from({length:1+n%4},(_,k)=>page(n,k))}));
  notes[1].pages=Array.from({length:15},(_,k)=>({id:`big${k}`,template:'ruled',items:Array.from({length:150},(_,i)=>stroke(`big${k}-${i}`,60,40+i*6))}));
  return notes;
}
const shape=note=>[note.title,note.created,note.modified,note.pages.map(p=>[p.template,p.items.map(i=>[i.kind,i.points?.length??i.text??i.w,i.erasures?.length??0])])];

/** Code for a page of the old app that puts the notes in its database. */
const store=notes=>`new Promise((resolve,reject)=>{
    const request=indexedDB.open('freeink-notebooks',1);request.onerror=()=>reject(request.error);
    request.onupgradeneeded=()=>request.result.createObjectStore('app');
    request.onsuccess=()=>{const tx=request.result.transaction('app','readwrite'),store=tx.objectStore('app'),notes=${JSON.stringify(notes)};
      for(const note of notes)store.put(note,'note:'+note.id);
      store.put({schemaVersion:3,noteIds:notes.map(n=>n.id),currentId:'note-2'},'library-index');
      localStorage.setItem('freeink-ui-language','vi');
      tx.oncomplete=()=>resolve(true);tx.onerror=()=>reject(tx.error)}})`;
/** The old app then loads them itself. */
async function fill(run,notes){
  await until('the old editor is ready',()=>run('!!window.__freeinkDebug'));
  await wait(2500); // its own first save
  await run(store(notes));
  await run('setTimeout(()=>location.reload(),50),true');await wait(3000);
  const count=await until('the old app loads the notes',()=>run('window.__freeinkDebug?.getState().noteCount'));
  assert.equal(count,notes.length);
}
async function savedNotes(database){
  const {DatabaseSync}=await import('node:sqlite');
  const db=new DatabaseSync(database,{readOnly:true});
  // Since 1.3 the pages have a table of their own.
  const pages=id=>db.prepare('SELECT json FROM pages WHERE note_id=? ORDER BY n').all(id).map(row=>JSON.parse(row.json));
  const read=({id,json})=>{const note=JSON.parse(json);return note.pages.length?note:{...note,pages:pages(id)}};
  try{return {notes:db.prepare('SELECT id,json FROM notes').all().map(read),
    settings:db.prepare("SELECT value FROM meta WHERE key='settings'").get()?.value}}finally{db.close()}
}
async function checkArrived(database,notes){
  const saved=(await until('the notes arrive',async()=>{const all=await savedNotes(database);return all.notes.length>=notes.length&&all})).notes;
  const byId=new Map(saved.map(note=>[note.id,note]));
  assert.equal(saved.length,notes.length,'no note twice, and no extra welcome note');
  for(const note of notes)assert.deepEqual(shape(byId.get(note.id)),shape(note),note.title);
  const first=byId.get('note-1').pages[3].items[7].points[30],old=notes[1].pages[3].items[7].points[30];
  assert(Math.abs(first.x-old.x)<1e-6&&Math.abs(first.y-old.y)<1e-6&&Math.abs(first.p-old.p)<1e-6);
  console.log(`All ${notes.length} notes arrived complete.`);
}
const serve=(port,answer)=>new Promise(resolve=>{const server=http.createServer(answer).listen(port,'127.0.0.1',()=>resolve(server))});
const processes=name=>powershell(`Get-Process -Name '${name}' -ErrorAction SilentlyContinue | ForEach-Object { $_.Path }`).stdout.split(/\r?\n/).filter(Boolean);

async function windows([oldSetup,feed]){
  const local=process.env.LOCALAPPDATA,native=path.join(local,'FreeInk Native','FreeInk.exe');
  const database=path.join(local,'freeink','FreeInk','data','freeink.db');
  assert.equal(spawnSync(path.resolve(oldSetup),['/S','/currentuser']).status,0);
  const old=path.join(local,'Programs','FreeInk','FreeInk.exe');
  const program=fs.existsSync(old)?old:powershell(`Get-ChildItem '${path.join(local,'Programs')}' -Recurse -Filter FreeInk.exe | Select-Object -First 1 -ExpandProperty FullName`).stdout.trim();
  console.log('Old app:',program);
  // Same updater, but the release comes from this computer.
  fs.writeFileSync(path.join(path.dirname(program),'resources','app-update.yml'),'provider: generic\nurl: http://127.0.0.1:8123\nupdaterCacheDirName: freeink-updater\n');
  const server=await serve(8123,(req,res)=>{
    const file=path.join(feed,path.basename(decodeURIComponent(req.url.split('?')[0])));
    if(!fs.existsSync(file)){res.writeHead(404).end();return}
    console.log('Served',path.basename(file));
    res.writeHead(200,{'Content-Length':fs.statSync(file).size});fs.createReadStream(file).pipe(res);
  });
  spawn(program,['--remote-debugging-port=9222'],{detached:true,stdio:'ignore'}).unref();
  const run=await connect(9222),notes=sampleNotes();
  await fill(run,notes);picture('1-old-app');
  const setup=fs.readdirSync(feed).find(f=>f.endsWith('-setup.exe'));
  assert.notEqual(install(path.join(feed,setup)),0,'the new installer does not hide notes that were not moved');
  assert(!fs.existsSync(native));

  const status=()=>run("document.getElementById('update-btn').dataset.status");
  const press=()=>run("document.getElementById('update-btn').click(),true");
  await until('the old app finds the update',async()=>{const now=await status();if(now==='available')return true;if(!['checking','downloading'].includes(now))await press();await wait(1500)});
  picture('2-update-found');await press();
  await until('the update is downloaded',async()=>await status()==='downloaded',240);
  picture('3-restart-to-update');await press();
  // The installer has a window, as with every earlier update. Press its default button.
  await until('the new app runs',()=>{
    const title=powershell(`$w=New-Object -ComObject WScript.Shell
      Get-Process | Where-Object { $_.MainWindowTitle -match 'FreeInk.*(Setup|Installer)' } | ForEach-Object { $_.MainWindowTitle; [void]$w.AppActivate($_.Id); Start-Sleep -Milliseconds 300; $w.SendKeys('{ENTER}') }`).stdout.trim();
    if(title){console.log('Installer:',title);picture('4-installer')}
    return processes('FreeInk').some(p=>p===native);
  },300);
  await checkArrived(database,notes);await wait(4000);picture('5-new-app');
  assert.equal(JSON.parse((await savedNotes(database)).settings??'{"lang":"vi"}').lang,'vi');
  await until('the old app ends',()=>processes('FreeInk').every(p=>p===native),60);

  // Later: a double-click on a .freeink file still goes to the old program's association.
  const file=path.join(os.tmpdir(),'Mở từ Explorer.freeink');
  fs.writeFileSync(file,JSON.stringify({app:'FreeInk',version:2,note:{title:'Mở từ Explorer',pages:[{template:'ruled',items:[]}]}}));
  powershell(`Start-Process '${file}'`);
  await until('the file opens in the new app',async()=>(await savedNotes(database)).notes.some(n=>n.title==='Mở từ Explorer'),60);
  assert.equal(processes('FreeInk').filter(p=>p===native).length,1,'one window only');
  await until('the old app ends again',()=>processes('FreeInk').every(p=>p===native),60);picture('6-file-opened');
  powershell("Get-Process FreeInk | ForEach-Object { [void]$_.CloseMainWindow() }");
  await until('the new app closes',()=>!processes('FreeInk').length,30);
  spawn(program,[],{detached:true,stdio:'ignore'}).unref();
  await until('the shortcut starts the new app',()=>processes('FreeInk').includes(native),60);
  assert.match(powershell("(Get-ItemProperty 'Registry::HKEY_CLASSES_ROOT\\.freeink').'(default)'").stdout,/FreeInk\.Notebook/,'files stay with the installed app');
  await wait(3000);assert.equal((await savedNotes(database)).notes.length,notes.length+1,'nothing is moved twice');
  powershell("Get-Process FreeInk | ForEach-Object { [void]$_.CloseMainWindow() }");
  await until('the new app closes',()=>!processes('FreeInk').length,30);
  const uninstall=fs.readdirSync(path.dirname(program)).find(f=>/^Uninstall .*\.exe$/i.test(f));
  spawnSync(path.join(path.dirname(program),uninstall),['/S']);
  await until('uninstalling removes the new app',()=>!fs.existsSync(native),60);
  assert(fs.existsSync(database),'uninstalling keeps the notes');
  server.close();
}

const sha=file=>createHash('sha256').update(fs.readFileSync(file)).digest('hex');
/** A release 99.0.0 with this file, for a test build of the app, which asks port 8124. */
async function release(ending,file){
  const version='99.0.0',name=`FreeInk-${version}${ending}`,state={downloaded:false};
  state.server=await serve(8124,(req,res)=>{
    // GitHub answers so when a repository has a new owner. The app must follow.
    if(req.url.startsWith('/repos/'))res.writeHead(301,{Location:'http://127.0.0.1:8124'+req.url.replace(/^\/repos\/[^/]+\/[^/]+/,'/repositories/1')}).end();
    else if(req.url.startsWith('/repositories/')){
      res.writeHead(200,{'Content-Type':'application/json'}).end(JSON.stringify([{tag_name:'v'+version,assets:[{name,browser_download_url:'http://127.0.0.1:8124/file',size:fs.statSync(file).size,digest:'sha256:'+sha(file)}]}]));
    }else{console.log('Served',name);res.writeHead(200,{'Content-Length':fs.statSync(file).size});fs.createReadStream(file).pipe(res).on('finish',()=>state.downloaded=true)}
  });
  return state;
}

/** The native app finds, downloads and installs a newer one by itself. Its test build asks port 8124. */
async function native([older,newer]){
  const dir=fs.mkdtempSync(path.join(os.tmpdir(),'cập nhật ễ & '));const program=path.join(dir,'FreeInk.exe');
  fs.copyFileSync(older,program);
  const update=await release('-rust-windows-x64.exe',newer);
  const env={...process.env,FREEINK_FROM_OLD_APP:'1'}; // no message box when it fails
  const app=spawn(program,[],{stdio:'inherit',env});let ended=false;app.once('exit',()=>ended=true);
  await until('the app downloads the update by itself',()=>update.downloaded||assert(!ended,'the app ended'),90);
  await wait(4000);picture('7-native-update');
  assert.equal(sha(program),sha(older),'not replaced while it is open');
  // It opens .freeink files without having been installed.
  const file=path.join(dir,'Từ Explorer.freeink'),database=path.join(process.env.LOCALAPPDATA,'freeink','FreeInk','data','freeink.db');
  fs.writeFileSync(file,JSON.stringify({app:'FreeInk',version:2,note:{title:'Từ Explorer',pages:[{template:'ruled',items:[]}]}}));
  powershell(`Start-Process '${file}'`);
  await until('a double-clicked file opens',async()=>(await savedNotes(database)).notes.some(n=>n.title==='Từ Explorer'),60);
  assert(forPdfs(),'PDFs can be opened with it');
  powershell(`(Get-Process -Id ${app.pid}).CloseMainWindow()`);
  await until('the app closes',()=>ended,30);
  await until('the newer app is in place',()=>sha(program)===sha(newer),60);
  // The first start of a version tells Windows to draw its icon, or shortcuts would keep the old one.
  const icons="'HKCU:\\Software\\Classes\\FreeInk.Native'";
  powershell(`Set-ItemProperty ${icons} IconsOf 0.0.1`);
  const again=spawn(program,[],{stdio:'inherit',env});let stopped=false;again.once('exit',()=>stopped=true);
  await until('Windows is told about the icon',()=>/\d/.test(powershell(`(Get-ItemProperty ${icons}).IconsOf`).stdout.replace('0.0.1','')),30);
  await wait(6000);assert(!stopped,'the updated app runs');picture('8-native-updated');
  const kept=program+'.bak';assert(!fs.existsSync(kept),'the older app is not needed any more');
  again.kill();await until('the updated app ends',()=>stopped,30);
  // As on a PC that the newer app does not support.
  fs.copyFileSync(older,kept);
  spawnSync(program,[],{env:{...env,WGPU_BACKEND:'none'},timeout:60000});
  await until('the older app comes back',()=>sha(program)===sha(older)&&!fs.existsSync(kept),90);
  console.log('The native app updated itself.');update.server.close();
}

const forPdfs=()=>powershell("(Get-Item 'HKCU:\\Software\\Classes\\.pdf\\OpenWithProgids').Property").stdout.includes('FreeInk.Native');
const install=(file,...how)=>spawnSync(path.resolve(file),['/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',...how]).status;

/** Install the native app, use it, install it again while it is open, and uninstall it. */
async function setup([file,older]){
  const program=path.join(process.env.LOCALAPPDATA,'FreeInk Native','FreeInk.exe');
  const database=path.join(process.env.LOCALAPPDATA,'freeink','FreeInk','data','freeink.db');
  const shortcut=path.join(process.env.APPDATA,'Microsoft/Windows/Start Menu/Programs/FreeInk.lnk');
  const version=/FreeInk-(.+)-setup/.exec(file)[1],key="'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\org.freeink.native_is1'";
  const listed=()=>powershell(`$e=Get-ItemProperty ${key} -ErrorAction SilentlyContinue; if($e){"$($e.DisplayName) $($e.DisplayVersion)"}`).stdout.trim();
  const running=()=>processes('FreeInk').includes(program);
  for(const lang of ['en','vi']){
    const window=spawn(path.resolve(file),['/LANG='+lang]);await wait(5000);picture('1-setup-'+lang);
    spawnSync('taskkill',['/T','/F','/PID',String(window.pid)]);
  }
  assert.equal(install(file),0);
  assert(fs.existsSync(program)&&fs.existsSync(shortcut));assert.equal(listed(),'FreeInk '+version);

  // As after the app updated itself: Windows still lists the version of the installer.
  powershell(`Set-ItemProperty ${key} DisplayVersion 0.0.1`);
  powershell(`Start-Process '${shortcut}'`);
  await until('the shortcut opens the app',running,60);
  await until('Windows lists the right version',()=>listed()==='FreeInk '+version,30);
  const note=path.join(os.tmpdir(),'Đã cài đặt.freeink');
  fs.writeFileSync(note,JSON.stringify({app:'FreeInk',version:2,note:{title:'Đã cài đặt',pages:[{template:'ruled',items:[]}]}}));
  powershell(`Start-Process '${note}'`);
  const arrived=async()=>(await savedNotes(database)).notes.some(n=>n.title==='Đã cài đặt');
  await until('a double-clicked file opens',arrived,60);await wait(1500);picture('2-installed');
  assert(forPdfs(),'PDFs can be opened with it');

  const before=fs.statSync(program).ctimeMs;
  assert.equal(install(file),0,'installs over an open app');
  assert(!running()&&fs.statSync(program).ctimeMs!==before);
  powershell(`Start-Process '${shortcut}'`);await until('the app opens again',running,60);await wait(3000);
  const uninstall=path.join(path.dirname(program),'unins000.exe');
  assert.equal(spawnSync(uninstall,['/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART']).status,0);
  await until('nothing is left of the app',()=>!fs.existsSync(path.dirname(program))&&!fs.existsSync(shortcut)&&!listed()&&!running(),60);
  assert(!forPdfs(),'PDFs are no longer offered to it');
  assert(await arrived(),'uninstalling keeps the notes');
  await everybody(file,older,database);
}

/** Clicks the green button of the app that installs the update. */
function pressUpdate(){
  const done=powershell(`Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.Drawing; using System.Runtime.InteropServices; using System.Threading;
public class Screen { [DllImport("user32.dll")] static extern bool SetCursorPos(int x,int y); [DllImport("user32.dll")] static extern void mouse_event(uint f,int x,int y,uint d,UIntPtr e);
  public static bool Press(){ using(var b=new Bitmap(1024,768)){ Graphics.FromImage(b).CopyFromScreen(0,0,0,0,b.Size);
    for(int y=0;y<740;y+=3) for(int x=0;x<1000;x+=3){ var c=b.GetPixel(x,y);
      if(Math.Abs(c.R-19)<4&&Math.Abs(c.G-127)<4&&Math.Abs(c.B-96)<4){ SetCursorPos(x+6,y+8); Thread.Sleep(300); mouse_event(2,0,0,0,UIntPtr.Zero); Thread.Sleep(100); mouse_event(4,0,0,0,UIntPtr.Zero); return true; } } } return false; } }
'@
    [Screen]::Press()`);
  return done.stdout.includes('True');
}

/** Install the app for all users, let it update itself with the installer, and uninstall it. */
async function everybody(file,older,database){
  const program=path.join(process.env.ProgramFiles,'FreeInk','FreeInk.exe');
  const shortcut=path.join(process.env.ProgramData,'Microsoft/Windows/Start Menu/Programs/FreeInk.lnk');
  const machine=(key,name)=>powershell(`(Get-ItemProperty 'HKLM:\\Software\\${key}' -ErrorAction SilentlyContinue).'${name}'`).stdout.trim();
  const listed=()=>machine('Microsoft\\Windows\\CurrentVersion\\Uninstall\\org.freeink.native_is1','DisplayVersion');
  const count=async()=>(await savedNotes(database)).notes.length,notes=await count();
  assert.equal(install(file,'/ALLUSERS'),0);
  assert(fs.existsSync(program)&&fs.existsSync(shortcut)&&listed());
  assert(!fs.existsSync(path.join(process.env.LOCALAPPDATA,'FreeInk Native')),'one copy only');
  assert.equal(machine('Classes\\.freeink','(default)'),'FreeInk.Native');

  const newer=sha(program);fs.copyFileSync(older,program);
  const update=await release('-setup.exe',file);
  spawn(program,[],{detached:true,stdio:'ignore'}).unref();
  await until('the app downloads the installer',()=>update.downloaded,90);
  await until('the update can be installed',()=>pressUpdate(),30);await wait(1500);picture('3-everybody-update');
  await until('the installer replaces the app and opens it',()=>sha(program)===newer&&processes('FreeInk').includes(program),90);
  await wait(4000);picture('4-everybody-updated');
  const own=powershell("Test-Path 'HKCU:\\Software\\Classes\\FreeInk.Native\\shell'").stdout;
  assert(own.includes('False'),'the keys for everybody are enough');
  update.server.close();
  const uninstall=path.join(path.dirname(program),'unins000.exe');
  assert.equal(spawnSync(uninstall,['/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART']).status,0);
  await until('nothing is left of the app for everybody',()=>!fs.existsSync(path.dirname(program))&&!fs.existsSync(shortcut)&&!listed(),60);
  assert.equal(machine('Classes\\.freeink','(default)'),'');
  assert.equal(await count(),notes,'the notes stay');
}

/** The package for the Microsoft Store, around the same program: it takes a copy of the notes of an
 *  installed FreeInk, leaves updates to the Store, and its notes stay when it is uninstalled. */
async function storePackage([older,newer]){
  const dir=fs.mkdtempSync(path.join(os.tmpdir(),'cửa hàng '));
  const local=process.env.LOCALAPPDATA,installed=path.join(local,'freeink','FreeInk','data','freeink.db');
  const own=path.join(os.homedir(),'FreeInk Notes','freeink.db');
  assert(!fs.existsSync(installed)&&!fs.existsSync(own),'a computer without notes');
  const titles=async library=>(await savedNotes(library)).notes.map(n=>n.title);
  const note=title=>{
    const file=path.join(dir,title+'.freeink');
    fs.writeFileSync(file,JSON.stringify({app:'FreeInk',version:2,note:{title,pages:[{template:'ruled',items:[]}]}}));return file;
  };
  const pack=(program,version)=>{
    const file=path.join(dir,version+'.msix'),script=path.join(import.meta.dirname,'../installer/msix.ps1');
    const done=spawnSync('powershell',['-NoProfile','-File',script,'-Program',path.resolve(program),'-Version',version,'-Out',file,'-TestCertificate'],{encoding:'utf8'});
    assert.equal(done.status,0,done.stdout+done.stderr);
    const added=powershell(`$ErrorActionPreference='Stop'; Add-AppxPackage '${file}'`);assert.equal(added.status,0,added.stderr);
  };
  const about=what=>powershell(`(Get-AppxPackage FreeInk.Test).${what}`).stdout.trim();
  const open=()=>powershell(`Start-Process "shell:AppsFolder\\$((Get-AppxPackage FreeInk.Test).PackageFamilyName)!FreeInk"`);
  const running=()=>{const place=about('InstallLocation');return processes('FreeInk').some(p=>p.startsWith(place))};
  const close=async()=>{powershell("Get-Process FreeInk -ErrorAction SilentlyContinue | ForEach-Object { [void]$_.CloseMainWindow() }");await until('FreeInk closes',()=>!processes('FreeInk').length,30)};

  let asked=0;const server=await serve(8124,(req,res)=>{asked++;res.writeHead(404).end()});
  const program=path.join(dir,'FreeInk.exe');fs.copyFileSync(older,program);
  const start=()=>spawn(program,[note('Từ bản cài')],{stdio:'inherit'});
  let app=start();
  await until('the installed app saves a note',async()=>(await titles(installed)).includes('Từ bản cài'),60);
  // A released program asks GitHub itself. Only the older one of the release test asks this server.
  if(older!==newer)await until('the installed app looks for updates',()=>asked,60);

  pack(older,'1.0.0');assert.equal(about('Version'),'1.0.0.0');
  open();
  await until('the Store app asks to close the other one',()=>powershell(`$w=New-Object -ComObject WScript.Shell; Get-Process FreeInk | Where-Object { $_.Path -like '*WindowsApps*' -and $_.MainWindowHandle -ne 0 } | ForEach-Object { $_.Id }`).stdout.trim(),60);
  await wait(1500);picture('1-store-asks');assert(!fs.existsSync(own));
  // By force, so that its last notes are only in the `-wal`.
  app.kill();await wait(1500);const before=[installed,installed+'-wal'].map(sha);
  asked=0;
  powershell(`$w=New-Object -ComObject WScript.Shell; [void]$w.AppActivate((Get-Process FreeInk | Select-Object -First 1).Id); Start-Sleep -Milliseconds 500; $w.SendKeys('{ENTER}')`);
  await until('the notes are copied',async()=>(await titles(own)).includes('Từ bản cài'),60);
  await wait(4000);picture('2-store-notes-copied');
  assert.deepEqual([installed,installed+'-wal'].map(sha),before,'the other library is only read');
  const hidden=path.join(local,'Packages',about('PackageFamilyName'),'LocalCache','Local','freeink');
  assert(!fs.existsSync(hidden),'nothing goes to the AppData of the package');

  // Without an installed FreeInk, a double-click opens the Store app, and it is still one window.
  for(const key of ['.freeink','FreeInk.Native'])powershell(`Remove-Item -Recurse 'HKCU:\\Software\\Classes\\${key}'`);
  powershell(`Start-Process '${note('Bấm đúp')}'`);
  await until('a double-clicked file opens',async()=>(await titles(own)).includes('Bấm đúp'),60);
  assert.equal(processes('FreeInk').length,1);assert(running());
  await wait(20000);assert.equal(asked,0,'it never looks for updates itself');
  assert(!powershell("Test-Path 'HKCU:\\Software\\Classes\\FreeInk.Native'").stdout.includes('True'),'the package has the file types');
  await close();server.close();

  const count=(await titles(own)).length;
  pack(newer,'1.0.1');open();
  await until('the updated app opens',running,60);await wait(5000);picture('3-store-updated');
  assert.equal((await titles(own)).length,count,'nothing is copied twice');await close();
  powershell('Get-AppxPackage FreeInk.Test | Remove-AppxPackage');
  assert.equal(about('Version'),'');
  assert.equal((await titles(own)).length,count,'uninstalling keeps the notes');
}

async function bridge([program]){
  const home=fs.mkdtempSync(path.join(os.tmpdir(),'freeink-home-')),data=path.join(home,'old');
  const env={...process.env,HOME:home,CFFIXED_USER_HOME:home,LOCALAPPDATA:path.join(home,'Local')};
  const electron=createRequire(path.join(oldApp,'package.json'))('electron');
  const start=main=>spawn(electron,[main,`--user-data-dir=${data}`],{cwd:oldApp,env,stdio:'inherit'});
  const exit=app=>new Promise(resolve=>app.once('exit',resolve));
  const place=path.join(oldApp,'native');assert(!fs.existsSync(place),'remove legacy-electron/native first');
  const notes=sampleNotes();
  // A page at the address of the old app, whose editor is no longer here.
  const editor=path.join(home,'editor.cjs');
  fs.writeFileSync(editor,`const {app,BrowserWindow}=require('electron');app.whenReady().then(async()=>{
    const {webContents}=new BrowserWindow({show:false});
    webContents.session.protocol.handle('http',()=>new Response('<p>',{headers:{'Content-Type':'text/html'}}));
    await webContents.loadURL('http://127.0.0.1:17873/');
    await webContents.executeJavaScript(${JSON.stringify(store(notes))});
    webContents.session.flushStorageData();app.quit();
  }).catch(error=>{console.error(error);app.exit(1)})`);
  let app=start(editor);
  try{
    assert.equal(await exit(app),0);
    fs.mkdirSync(place);fs.copyFileSync(program,path.join(place,process.platform==='win32'?'FreeInk.exe':'FreeInk'));
    const began=Date.now();app=start('.');const ended=exit(app);
    const database=process.platform==='darwin'?path.join(home,'Library/Application Support/org.freeink.FreeInk/freeink.db'):path.join(home,'.local/share/freeink/freeink.db');
    await checkArrived(database,notes);await ended;
    console.log(`Moved in ${((Date.now()-began)/1000).toFixed(1)} s. State:`,fs.readFileSync(path.join(data,'native-app.json'),'utf8'));
  }finally{app.kill();fs.rmSync(place,{recursive:true,force:true});spawnSync('pkill',['-f',home])}
}

await {windows,native,setup,store:storePackage,bridge}[mode](args);
console.log(`${mode}: passed`);process.exit(0);
