// Measures one web version (0.2.0 to 1.0.1): starts it from its source with real mouse, wheel and
// key events, and reads how long its main thread was busy until the picture was finished. The web
// versions draw ink on the graphics card, the native ones on the processor, so here the main thread
// also waits for the card.
import {spawn} from 'node:child_process';
import fs from 'node:fs';
import {note} from './workload.mjs';
import {here} from './prepare.mjs';

export const wait=ms=>new Promise(r=>setTimeout(r,ms));
const PORT=9333,PAGE='http://127.0.0.1:17873/';
const middle=(all,part=50)=>{const s=[...all].sort((a,b)=>a-b);return s[Math.min(s.length-1,Math.floor(s.length*part/100))]};

export function launch(folder,profile,quiet=false){
  const bin=folder+'/node_modules/electron/dist/Electron.app/Contents/MacOS/Electron';
  const flags=['--disable-renderer-backgrounding','--disable-backgrounding-occluded-windows','--disable-background-timer-throttling'];
  const child=spawn(bin,[...quiet?['-r',here+'quiet.cjs']:[],folder,`--user-data-dir=${profile}`,`--remote-debugging-port=${PORT}`,...flags],{stdio:'ignore'});
  process.once('exit',()=>child.kill('SIGKILL'));
  return child;
}

export async function connect(){
  for(const end=Date.now()+30000;Date.now()<end;await wait(10)){
    let page;try{page=(await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()).find(t=>t.type==='page'&&t.url.startsWith(PAGE))}catch{}
    if(!page)continue;
    const socket=new WebSocket(page.webSocketDebuggerUrl);await new Promise((a,b)=>{socket.onopen=a;socket.onerror=b});
    const waiting=new Map();let id=0;
    socket.onmessage=({data})=>{const m=JSON.parse(data);waiting.get(m.id)?.(m);waiting.delete(m.id)};
    const send=(method,params={})=>new Promise((a,b)=>{waiting.set(++id,({result,error})=>error?b(Error(error.message)):a(result));socket.send(JSON.stringify({id,method,params}))});
    const run=async code=>{
      const {result,exceptionDetails:wrong}=await send('Runtime.evaluate',{expression:code,awaitPromise:true,returnByValue:true});
      if(wrong)throw Error(wrong.exception?.description??wrong.text);return result.value;
    };
    return {send,run};
  }
  throw Error('the app did not open');
}

// Files that the app wants to save stay in the page, and it cannot ask before it is left: no dialog opens
// and nothing is downloaded.
const KEEP=`(()=>{
  addEventListener("beforeunload",e=>e.stopImmediatePropagation());
  const plain=Worker;window.Worker=class extends plain{constructor(...a){super(...a);this.addEventListener('message',e=>{if(e.data?.type==='result'&&this.exports){e.stopImmediatePropagation();window.kept?.(e.data.result)}})}
    postMessage(m,...rest){this.exports=m?.kind==='pdf-export';super.postMessage(m,...rest)}};
  const url=URL.createObjectURL;URL.createObjectURL=b=>{if(b.type==='application/pdf')window.kept?.(b);return url.call(URL,b)};
  const click=HTMLAnchorElement.prototype.click;HTMLAnchorElement.prototype.click=function(){if(!this.download)click.call(this)};
})()`;
const STATE='window.__freeinkDebug?.getState()';
// 0.2.6 to 1.0.1 draw a page little by little, and take no ink until it is there. This waits for that,
// then copies the canvases on the screen into one of WebGL and reads a pixel of it: that waits for the
// card, and does not make the canvases slower, which reading them would.
const FINISH=`(()=>{
  let gl;const shown=c=>{const r=c.getBoundingClientRect();return c.width&&r.bottom>=0&&r.top<=innerHeight};
  window.finish=async()=>{
    for(const end=performance.now()+3000;performance.now()<end&&[...document.querySelectorAll('canvas[data-ready="false"]')].some(shown);)await new Promise(requestAnimationFrame);
    if(!gl){gl=document.createElement('canvas').getContext('webgl');gl.bindTexture(gl.TEXTURE_2D,gl.createTexture());gl.bindFramebuffer(gl.FRAMEBUFFER,gl.createFramebuffer())}
    for(const c of document.querySelectorAll('canvas')){if(!shown(c))continue;
      gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,c);gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,gl.getParameter(gl.TEXTURE_BINDING_2D),0);
      gl.readPixels(0,0,1,1,gl.RGBA,gl.UNSIGNED_BYTE,new Uint8Array(4))}};
})()`;
const FRAME='new Promise(r=>requestAnimationFrame(()=>setTimeout(r)))';

export async function until(run,test,what){
  for(const end=Date.now()+30000;Date.now()<end;await wait(4))if(await run(test).catch(()=>false))return;
  throw Error(what+' did not happen');
}

/// Puts notes into the library and opens the app with them.
export async function fill({run,send},ids,pages,strokes){
  await until(run,'!!'+STATE,'the start');
  // The app must not write its own notes over these before the page starts again.
  await run(`(async()=>{const put=IDBObjectStore.prototype.put;IDBObjectStore.prototype.put=()=>{};const note=${note};const db=await new Promise((a,b)=>{const r=indexedDB.open('freeink-notebooks',1);r.onsuccess=()=>a(r.result);r.onerror=()=>b(r.error)});
    const tx=db.transaction('app','readwrite'),s=tx.objectStore('app');s.clear();
    put.call(s,{schemaVersion:2,notes:${JSON.stringify(ids)}.map(id=>note(id,${pages},${strokes})),currentId:${JSON.stringify(ids[0])}},'library');
    await new Promise((a,b)=>{tx.oncomplete=a;tx.onerror=()=>b(tx.error)});db.close();return true})()`);
  return load({run,send},ids.length,pages);
}

/// Starts the page again; gives the time until the open note is on the screen.
async function load({run,send},notes,pages){
  await run("localStorage.removeItem('freeink-eraser-mode'),window.stale=true");
  await send('Page.reload');
  await until(run,`!window.stale&&${STATE}?.noteCount===${notes}&&${STATE}?.pageCount===${pages}`,'opening the notes');
  const time=await run(`${FRAME}.then(window.finish).then(()=>performance.now())`);
  await wait(300);return time;
}

export async function measure(folder,profile,part,given,out,tell){
  const child=launch(folder,profile,part!=='live');
  try{
    const app=await connect(),{send,run}=app;
    await Promise.all(['Page','Performance'].map(d=>send(d+'.enable')));
    await send('Page.addScriptToEvaluateOnNewDocument',{source:KEEP+';'+FINISH});
    await send('Emulation.setFocusEmulationEnabled',{enabled:true});
    await send('Emulation.setDeviceMetricsOverride',{width:1450,height:920,deviceScaleFactor:part==='live'?0:2,mobile:false});
    const busy=async()=>(await send('Performance.getMetrics')).metrics.find(m=>m.name==='TaskDuration').value*1e3;
    const mouse=(type,x,y,more={})=>send('Input.dispatchMouseEvent',{type,x,y,button:'left',buttons:type==='mouseReleased'?0:1,clickCount:1,...more});
    const spent=async(input,frames)=>{const from=await busy();await Promise.all(input());for(let i=0;i<frames;i++)await run(FRAME);await run('finish()');return await busy()-from};
    /// How long the main thread is busy with some input, until the picture of it is finished.
    let still;const cost=async(input,frames=1)=>Math.max(0,await spent(input,frames)-(still??0));
    /// What the measuring itself takes.
    const calm=async()=>{still=undefined;const all=[];for(let i=0;i<30;i++)all.push(await spent(()=>[],1));still=middle(all)};
    const count=()=>run(STATE+'.items[0]');
    const key=(key,shiftKey=false)=>run(`document.dispatchEvent(new KeyboardEvent('keydown',{key:'${key}',shiftKey:${shiftKey},bubbles:true})),${FRAME}.then(finish)`);
    const tool=async name=>{await key('Escape');await(name==='pixel'?key('E',true):key(name))};
    const press=(key,shift=false)=>()=>['keyDown','keyUp'].map(type=>send('Input.dispatchKeyEvent',{type,key,code:'Key'+key.toUpperCase(),windowsVirtualKeyCode:key.toUpperCase().charCodeAt(0),modifiers:4+(shift?8:0)}));
    const corner=()=>run("(()=>{const r=document.querySelector('.sheet').getBoundingClientRect();return [r.left,r.top]})()");
    const gesture=async path=>{
      await cost(()=>[mouse('mousePressed',...path(0))]);const moves=[];
      for(let i=0;i<40;i++)moves.push(await cost(()=>[1,2,3,4].map(k=>mouse('mouseMoved',...path((i*4+k)/160)))));
      return {moves,up:await cost(()=>[mouse('mouseReleased',...path(1))],2)};
    };
    const check=(ok,what)=>{if(!ok)throw Error(what)};
    const wheel=y=>()=>[send('Input.dispatchMouseEvent',{type:'mouseWheel',x:710,y:500,deltaX:0,deltaY:y})];

    const onPage=async(strokes,all)=>{
      await fill(app,['a','b'],3,strokes);await calm();
      const opened=[];
      for(let i=0;i<6;i++){opened.push(await cost(()=>[run(`document.querySelector('[data-note="${i%2?'a':'b'}"]').click()`)],2));await wait(200)}
      tell('measuring',strokes,'ms',still);tell('open_page',strokes,'ms',middle(opened));
      await wait(300);
      const [left,top]=await corner(),before=await count();
      const mark=y=>gesture(u=>[left+80+u*420,top+y+Math.sin(u*40)*9]);
      await tool('p');let moves=[],ups=[];
      for(let i=0;i<8;i++){const g=await mark(90+i*50);moves.push(...g.moves);ups.push(g.up)}
      check(await count()===before+8,`every stroke is there: ${before}, ${await count()}`);
      tell('pen_move',strokes,'ms',middle(moves));tell('pen_move_p95',strokes,'ms',middle(moves,95));tell('pen_up',strokes,'ms',middle(ups));
      await wait(700);
      const undos=[],redos=[];
      for(let i=0;i<4;i++)undos.push(await cost(press('z'),2));
      check(await count()===before+4,'undo');
      for(let i=0;i<4;i++)redos.push(await cost(press('z',true),2));
      check(await count()===before+8,'redo');
      tell('undo',strokes,'ms',middle(undos));tell('redo',strokes,'ms',middle(redos));
      await wait(700);
      const worst=[];await tool('e');
      for(let i=0;i<5;i++){worst.push(middle((await mark(63+i%4*60)).moves,95));check(await count()<before+8,`erasing: ${i} ${strokes} ${before} ${await count()}`);await wait(150);await cost(press('z'),2);await wait(700)}
      tell('erase_strokes',strokes,'ms',middle(worst));
      // 0.2.0 has no eraser for parts of a stroke.
      if(await run("!!document.getElementById('eraser-tool')")){
        const ups=[];await tool('pixel');
        for(let i=0;i<5;i++){ups.push((await mark(63+i%4*60)).up);await wait(700)}
        tell('erase_parts',strokes,'ms',middle(ups));
        for(let i=0;i<5;i++)await cost(press('z'),2);
      }
      await wait(700);await tool('l');const picks=[];
      const round=u=>[left+260+Math.cos(u*2*Math.PI)*180,top+250+Math.sin(u*2*Math.PI)*120];
      for(let i=0;i<4;i++){await tool('l');picks.push((await gesture(round)).up)}
      tell('lasso_select',strokes,'ms',middle(picks));
      const drop=await gesture(u=>[left+260+u*90,top+250+u*60]);
      tell('lasso_move',strokes,'ms',middle(drop.moves));tell('lasso_drop',strokes,'ms',drop.up);
      await wait(700);
      if(!all)return;
      const zooms=[];
      for(let i=0;i<6;i++){zooms.push(await cost(()=>[run(`document.getElementById('zoom-${i%2?'out':'in'}').click()`)],3));await wait(300)}
      tell('zoom_sharp',strokes,'ms',middle(zooms));
    };

    const pick=async path=>{
      const {root}=await send('DOM.getDocument');const {nodeId}=await send('DOM.querySelector',{nodeId:root.nodeId,selector:'#file-import'});
      const notes=await run(STATE+'.noteCount'),from=await busy(),start=Date.now();
      await run(`(()=>{window.longest=0;let last=performance.now();const beat=()=>{const now=performance.now();longest=Math.max(longest,now-last);last=now;if(window.beating)setTimeout(beat)};window.beating=true;beat()})()`);
      await send('DOM.setFileInputFiles',{files:[path],nodeId});
      await run("window.wrong='';console.error=e=>{wrong=String(e?.message??e)}");
      await until(run,`wrong||${STATE}.noteCount>${notes}&&[...document.images].every(i=>i.complete)`,path);
      const wrong=await run('wrong');if(wrong)return {wrong};
      await run(FRAME);
      const time=Date.now()-start,longest=await run('window.beating=false,longest');
      return {time,longest,busy:await busy()-from,pages:await run(STATE+'.pageCount')};
    };
    const exported=async(id,name)=>{
      const got=await run(`(async()=>{const start=performance.now(),blob=await new Promise((a,b)=>{window.kept=a;Promise.resolve(window.__freeinkDebug.exportPDF()).catch(b)});const time=performance.now()-start;
        const bytes=blob instanceof Blob?blob:new Blob([blob]);const text=await new Promise(a=>{const r=new FileReader();r.onload=()=>a(r.result);r.readAsDataURL(bytes)});return {time,size:bytes.size,text:text.split(',')[1],pages:${STATE}.pageCount}})()`);
      tell(id,got.pages,'ms',got.time);tell(id+'_size',got.pages,'MB',got.size/1e6);
      fs.writeFileSync(`${out}/${name}.pdf`,Buffer.from(got.text,'base64'));
    };
    const fresh=async()=>{await fill(app,['a'],1,1);await calm()};

    if(part==='page'){
      await onPage(100,false);await onPage(400,true);await onPage(1600,false);
    }else if(part==='scroll'){
      await fill(app,['a'],12,400);await calm();
      const slow=[];for(let i=0;i<280;i++)slow.push(await cost(wheel(40)));
      check(await run("document.querySelector('.page-shell').getBoundingClientRect().bottom<-5000"),'it scrolled');
      tell('scroll',400,'ms',middle(slow));tell('scroll_p95',400,'ms',middle(slow,95));tell('scroll_worst',400,'ms',Math.max(...slow));
      tell('scroll_late',400,'%',slow.filter(t=>t>1000/60).length/2.8);
    }else if(part==='library'){
      const size=()=>{let sum=0;for(const dir of fs.readdirSync(profile+'/IndexedDB'))for(const f of fs.readdirSync(`${profile}/IndexedDB/${dir}`,{recursive:true})){const s=fs.statSync(`${profile}/IndexedDB/${dir}/${f}`);if(s.isFile())sum+=s.size}return sum/1e6};
      const library=async(id,x,ids,pages,strokes)=>{
        const opens=[await fill(app,ids,pages,strokes)];
        for(let i=0;i<2;i++)opens.push(await load(app,ids.length,pages));
        tell(id+'_open',x,'ms',middle(opens));
        const [left,top]=await corner(),saves=[];await tool('p');
        for(let i=0;i<7;i++){
          await cost(()=>[mouse('mousePressed',left+100,top+700+i*5)]);await cost(()=>[mouse('mouseMoved',left+190,top+700+i*5)]);await cost(()=>[mouse('mouseReleased',left+190,top+700+i*5)]);
          saves.push(await run(`new Promise(done=>{const start=performance.now(),light=document.getElementById('saved-indicator'),look=new MutationObserver(()=>{if(/^\\s*Saved\\s*$/.test(light.textContent)){look.disconnect();done(performance.now()-start)}});look.observe(light,{childList:true,subtree:true,characterData:true});document.dispatchEvent(new KeyboardEvent('keydown',{key:'s',ctrlKey:true,bubbles:true}))})`));
        }
        tell(id+'_save',x,'ms',middle(saves));tell(id+'_size',x,'MB',size());
      };
      for(const pages of [1,10,50,200])await library('pages',pages,['a'],pages,250);
      for(const n of [1,10,50,200])await library('notes',n,Array.from({length:n},(_,i)=>'n'+i),4,100);
    }else if(part==='files'){
      await fresh();
      const path=out+'/big.freeink';fs.writeFileSync(path,JSON.stringify({app:'FreeInk',version:2,note:note('big',50,250)}));
      const got=await pick(path);check(got.pages===50,'50 pages');tell('note_open',50,'ms',got.time);
      await exported('ink_export','ink_export-50');
    }else if(part==='documents'){
      for(const name of ['short','long']){
        await fresh();const got=await pick(`${given}/${name}.pdf`);
        if(got.wrong){tell.failed('pdf_open',got.wrong);break}
        tell('pdf_open',got.pages,'ms',got.time);tell('pdf_open_blocked',got.pages,'ms',got.longest);
        const slow=[];for(let i=0;i<200;i++)slow.push(await cost(wheel(60)));
        tell('pdf_scroll_p95',got.pages,'ms',middle(slow,95));
        await run("document.querySelector('.page-shell').scrollIntoView()");await wait(300);
        const [left,top]=await corner();await tool('p');await gesture(u=>[left+200+u*200,Math.max(top,60)+300+u*30]);
        await exported('pdf_export_'+name,`pdf_export_${name}-${got.pages}`);
      }
      await fresh();const got=await pick(given+'/document.docx');
      tell('word_open',got.pages,'ms',got.time);tell('word_open_blocked',got.pages,'ms',got.longest);
    }else if(part==='live'){
      await fill(app,['a'],12,400);const [left]=await corner();
      const live=async(id,input)=>{
        await run("window.frames=[];window.going=true;(function tick(t){frames.push(t);if(going)requestAnimationFrame(tick)})(performance.now())");
        for(let i=0;i<360;i++){input(i).map(p=>p.catch(()=>0));await wait(16.6)}
        const times=await run('going=false,frames.slice(2).map((t,i)=>t-frames[i+1]).slice(1)');
        tell(id+'_fps',0,'fps',times.length*1e3/times.reduce((a,b)=>a+b));tell(id+'_p99',0,'ms',middle(times,99));
      };
      await live('live_scroll',i=>wheel(i<180?30:-30)());await wait(500);
      await tool('p');
      const at=(s,u)=>[left+100+u*400,260+s%8*50+Math.sin(u*40)*9];
      await live('live_write',i=>{const s=Math.floor(i/45),k=i%45;return k===0?[mouse('mousePressed',...at(s,0))]:k<40?[0,1,2,3].map(j=>mouse('mouseMoved',...at(s,(k+j/4)/45))):k===40?[mouse('mouseReleased',...at(s,40/45))]:[]});
    }else throw Error(part+'?');
  }finally{const gone=new Promise(r=>child.on('exit',r));child.kill('SIGKILL');await gone}
}
