// FreeInk editor — source repository: https://github.com/huythedev/freeink
/* FreeInk — offline, editable ink notes. MIT License. No tracking or cloud dependency. */
(() => {
'use strict';
const PAGE_W = 816, PAGE_H = 1056, DB_NAME = 'freeink-notebooks', DB_VERSION = 1;
const $ = (id) => document.getElementById(id);
const I = window.FreeInkI18n;
const Ink = window.FreeInkInk;
const Colors=window.FreeInkColor;
const Images=window.FreeInkImages;
const Runtime=window.FreeInkRuntime,Storage=window.FreeInkStorage;
if(!Ink||!Runtime||!Storage||!Colors||!Images)throw Error('FreeInk modules failed to load');
const t = (message,vars) => I ? I.t(message,vars) : message;
const uid = () => (globalThis.crypto?.randomUUID?.() || `${Date.now()}-${Math.random().toString(36).slice(2)}`);
const clamp = (n,a,b) => Math.max(a,Math.min(b,n));
const esc = (s) => String(s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const palette = ['#262e3a','#db464c','#f0a829','#49b976','#397cda','#9359cb','#ec78ad','#ffffff'];
const templateLabels = {ruled:'Ruled paper',blank:'Blank paper',graph:'Graph paper',dots:'Dot grid',dark:'Blackboard',music:'Music staff'};
const pageEl = $('pages'), area = $('document-area');
function inkDelayPreference(){try{return localStorage.getItem('freeink-ink-stabilization')==='24ms'?Ink.STABILIZATION_MS:0}catch{return 0}}
function inkSmoothingPreference(){try{const v=localStorage.getItem('freeink-ink-smoothing');return ['off','natural','smooth'].includes(v)?v:'natural'}catch{return 'natural'}}
function eraserPreference(){try{return localStorage.getItem('freeink-eraser-mode')==='pixel-eraser'?'pixel-eraser':'eraser'}catch{return 'eraser'}}
let state = {notes:[],currentId:null,tool:'pen',eraserMode:eraserPreference(),lastInkTool:'pen',color:'#262e3a',width:3,eraserWidth:20,shape:'line',zoom:1,sidebar:false,ruler:false,selection:[],gesture:null,db:null,history:[],future:[],saveTimer:null,popup:null,toastTimer:null,saving:false,inkDelay:inkDelayPreference(),inkSmoothing:inkSmoothingPreference(),revision:0,savedRevision:0,dirtyNotes:new Set(),savePromise:null,saveError:null,store:null,operation:null,fileLinks:new Map()};
const imageCache=new Runtime.LruCache({onEvict:entry=>entry.controller?.abort()});
let rasterQueue=Promise.resolve();
let pageShells=[],activePages=new Set(),viewportFrame=0,pageTop=29,pageGap=26;
const current = () => state.notes.find(n=>n.id===state.currentId);
const curPage = (idx) => current()?.pages[idx];
const newPage = (template='ruled') => ({id:uid(),template,items:[]});
const newNote = (title='Untitled note',template='ruled') => ({id:uid(),title,created:Date.now(),modified:Date.now(),pages:[newPage(template)]});
let appRuntimeInfo = window.freeinkDesktop ? 'FreeInk (Electron)' : 'FreeInk (Web Standalone)';
function initialNote(){
  const n=newNote('Welcome to FreeInk','ruled');
  n.pages[0].items = [
    {id:uid(),kind:'text',text:'Your ideas, in your own handwriting.',x:107,y:104,w:620,size:28,color:'#233751'},
    {id:uid(),kind:'text',text:`${appRuntimeInfo} — a little space for big ideas ✦`,x:108,y:165,w:520,size:18,color:'#6480a2'},
    {id:uid(),kind:'stroke',tool:'pen',color:'#377ad7',width:3,points:[{x:108,y:219,p:.5},{x:171,y:223,p:.5},{x:243,y:220,p:.7},{x:324,y:225,p:.5},{x:408,y:220,p:.5}]},
    {id:uid(),kind:'text',text:'Start writing anywhere with your mouse, touch, or stylus.\nUse the toolbar to switch pens, choose colors and insert shapes.',x:108,y:275,w:620,size:18,color:'#60738b'},
    {id:uid(),kind:'text',text:'Everything saves on your device — no account, no subscription.',x:108,y:416,w:620,size:17,color:'#5385ad'}
  ];
  return n;
}
function toast(message,options={}){
  const element=$('toast'),actions=Array.isArray(options?.actions)?options.actions.filter(Boolean):[];
  element.textContent='';
  const label=document.createElement('span');label.textContent=t(message,options?.vars);element.appendChild(label);
  if(actions.length){
    const wrap=document.createElement('span');wrap.className='toast-actions';
    for(const action of actions){
      const btn=document.createElement('button');btn.type='button';btn.className='toast-action';btn.textContent=t(action.label);
      btn.onclick=()=>{element.classList.remove('visible','has-actions');action.fn?.()};
      wrap.appendChild(btn);
    }
    element.appendChild(wrap);
  }
  element.classList.toggle('has-actions',actions.length>0);
  element.classList.add('visible');
  clearTimeout(state.toastTimer);
  const duration=Number(options?.duration)||(actions.length?6500:2700);
  state.toastTimer=setTimeout(()=>element.classList.remove('visible','has-actions'),duration);
}
function formatDate(ts){const d=new Date(ts);return d.toLocaleDateString(I?.getLanguage()==='vi'?'vi-VN':'en-US',{month:'short',day:'numeric'})}
function documentName(raw){return (raw??current()?.title??'FreeInk Note').replace(/[\\/:*?"<>|]/g,'_').trim().slice(0,90)||'FreeInk Note'}
function showSaved(msg){
  const el=$('saved-indicator');if(!el)return;
  const link=state.fileLinks?.get(state.currentId);
  let stateName='saved',text='',tip='';
  if(msg==='Save failed'||(!msg&&state.saveError)){
    stateName='error';text=t('Save failed');tip=t('Could not save locally. Export your note to keep a copy.');
  }else if(msg==='Saving…'||(!msg&&state.saving)){
    stateName='saving';text=t('Saving…');tip=t('Auto-saved on this device');
  }else if(msg&&msg!=='Saved'){
    stateName='saved';text=t(msg);tip=t(msg);
  }else if(link){
    if(link.dirty){stateName='unsaved';text=t('Unsaved · {file}',{file:link.fileName});tip=t('Saved in FreeInk · Press Ctrl+S to update {file}',{file:link.fileName})}
    else{stateName='saved';text=t('Saved · {file}',{file:link.fileName});tip=t('Saved locally and synced to {file}',{file:link.fileName})}
  }else{
    stateName='saved';text=t('Saved');tip=t('Auto-saved on this device');
  }
  el.dataset.state=stateName;el.title=tip;el.innerHTML=`<span class="saved-dot"></span> ${esc(text)}`;
}

async function openDB(){return new Promise((resolve,reject)=>{if(!('indexedDB' in window)){reject(Error('IndexedDB missing'));return}const req=indexedDB.open(DB_NAME,DB_VERSION);req.onupgradeneeded=()=>req.result.createObjectStore('app');req.onsuccess=()=>resolve(req.result);req.onerror=()=>reject(req.error)})}
async function getSaved(){
  try{state.db=await openDB()}catch(error){console.warn('IndexedDB unavailable',error)}
  if(state.db){state.store=Storage.createNotebookStore(Storage.indexedDbAdapter(state.db));const saved=await state.store.load();if(saved)return saved}
  const backup=localStorage.getItem('freeink-backup');return backup?JSON.parse(backup):null;
}
function migrateLibrary(data){
 const result={...data,notes:[]};
 for(const note of data.notes||[]){if(!note||!Array.isArray(note.pages))continue;result.notes.push({...note,pages:note.pages.map(p=>({...p,template:p.template||'ruled',items:Array.isArray(p.items)?p.items:[]}))})}
 return result;
}
function armSave(){clearTimeout(state.saveTimer);state.saveTimer=setTimeout(()=>{state.saveTimer=null;persist().catch(()=>{})},900)}
function queueSave(noteId=state.currentId){
  if(noteId)state.dirtyNotes.add(noteId);
  state.revision++;state.saving=true;showSaved('Saving…');armSave();
}
async function persist(){
  if(state.gesture){armSave();return}
  if(state.savePromise){await state.savePromise;if(state.savedRevision<state.revision)return persist();return}
  if(state.savedRevision===state.revision)return;
  const revision=state.revision,dirty=[...state.dirtyNotes];state.dirtyNotes.clear();
  const snapshot={notes:state.notes.map(note=>({...note,pages:Runtime.snapshotPages(note.pages)})),currentId:state.currentId};
  const task=(async()=>{
    try{
      if(state.store){await state.store.save(snapshot,dirty);try{localStorage.removeItem('freeink-backup')}catch{}}
      else{
        let points=0,chars=0;for(const note of snapshot.notes)for(const page of note.pages)for(const item of page.items){points+=item.points?.length||0;chars+=(item.src?.length||0)+(item.text?.length||0);for(const mask of item.erasures||[])points+=mask.points.length}
        if(points>50000||chars>2*1024*1024)throw Error('Browser fallback storage is too small. Export a .freeink backup.');
        localStorage.setItem('freeink-backup',JSON.stringify({schemaVersion:2,...snapshot}));
      }
      state.savedRevision=revision;state.saveError=null;state.saving=state.savedRevision<state.revision;showSaved(state.saving?'Saving…':'Saved');
    }catch(error){
      for(const id of dirty)state.dirtyNotes.add(id);
      state.saveError=error;state.saving=true;showSaved('Save failed');
      toast('Could not save locally. Export your note to keep a copy.');console.error(error);throw error;
    }
  })();
  state.savePromise=task;
  try{await task}finally{if(state.savePromise===task)state.savePromise=null}
}
async function flushSave(){const active=document.activeElement;if(active?.matches?.('#note-title,#image-width,#image-height'))active.dispatchEvent(new Event('change',{bubbles:true}));finishActiveText(true);finishGesture();clearTimeout(state.saveTimer);state.saveTimer=null;await persist();if(state.savedRevision<state.revision)await persist()}
async function saveAll(){try{await flushSave();toast('All changes saved locally')}catch{}}
function markChanged(){const n=current();if(n)n.modified=Date.now();const link=state.fileLinks.get(state.currentId);if(link)link.dirty=true;queueSave()}
// Editing clones an item once before mutation; unchanged stroke arrays are shared.
function clonePages(pages){return Runtime.snapshotPages(pages)}
function capture(){const n=current();return {pages:clonePages(n.pages),title:n.title}}
function saveHistory(){const n=current();if(!n)return;state.history.push(capture());if(state.history.length>45)state.history.shift();state.future=[];setUndoButtons()}
function undo(){finishGesture();if(!state.history.length)return;const n=current();state.future.push(capture());const data=state.history.pop();n.pages=data.pages;n.title=data.title;state.selection=[];refreshDocument();markChanged();setUndoButtons()}
function redo(){finishGesture();if(!state.future.length)return;const n=current();state.history.push(capture());const data=state.future.pop();n.pages=data.pages;n.title=data.title;state.selection=[];refreshDocument();markChanged();setUndoButtons()}
function setUndoButtons(){$('undo').disabled=!state.history.length;$('redo').disabled=!state.future.length}
function updateHeader(){const n=current();if(!n)return;const title=$('note-title');if(document.activeElement!==title)title.value=n.title;document.title=n.title+' · FreeInk';const page=visiblePage();$('page-status').textContent=t('Page {current} of {total}',{current:page+1,total:n.pages.length});$('template-status').textContent=t(templateLabels[n.pages[page]?.template]||'Paper');$('notes-count').textContent=state.notes.length}
function renderGallery(){const list=$('note-list');const q=$('note-search').value.toLowerCase().trim();let notes=[...state.notes].sort((a,b)=>b.modified-a.modified).filter(n=>n.title.toLowerCase().includes(q));list.innerHTML=notes.map(n=>{const paper=n.pages[0]?.template||'ruled';const ink=n.pages.some(p=>p.items.some(i=>i.kind==='stroke'));return `<div class="note-item ${n.id===state.currentId?'selected':''}" data-note="${esc(n.id)}" role="button" tabindex="0" aria-label="Open ${esc(n.title)}"><div class="note-thumb ${esc(paper)}">${ink?'<div class="note-squiggle"></div>':''}</div><div class="note-meta"><strong>${esc(n.title)}</strong><small>${formatDate(n.modified)} · ${t(n.pages.length===1?'{count} page':'{count} pages',{count:n.pages.length})}</small></div><button data-note-menu="${esc(n.id)}" class="icon-button note-action" title="${t('Note actions')}"><svg><use href="#i-dots"/></svg></button></div>`}).join('')||`<div class="empty-notes">${t('No matching notes')}</div>`;
  list.querySelectorAll('[data-note]').forEach(el=>{el.addEventListener('click',e=>{if(e.target.closest('[data-note-menu]'))return;switchNote(el.dataset.note)});el.addEventListener('keydown',e=>{if(e.key==='Enter')switchNote(el.dataset.note)})});list.querySelectorAll('[data-note-menu]').forEach(b=>b.addEventListener('click',e=>{e.stopPropagation();noteMenu(b.dataset.noteMenu,b)}))}
function toggleSidebar(force){state.sidebar=typeof force==='boolean'?force:!state.sidebar;$('sidebar').classList.toggle('is-hidden',!state.sidebar);$('sidebar-backdrop').classList.toggle('show',state.sidebar)}
function switchNote(id){
  if(!state.notes.some(n=>n.id===id))return;
  finishActiveText(true);finishGesture();state.currentId=id;state.history=[];state.future=[];state.selection=[];
  imageCache.clear();area.scrollTop=0;setUndoButtons();refreshDocument();renderGallery();showSaved();queueSave(null);
  if(innerWidth<760)toggleSidebar(false);
}
function createNote(title,template){const n=newNote(title,template);state.notes.unshift(n);switchNote(n.id);queueSave(n.id);toast('New note created');return n}
function showNewNoteModal(){let chosen='ruled';modal({title:'Create a new note',desc:'Choose a starting paper style. You can change it later.',content:`<input type="text" id="new-note-title" maxlength="90" value="Untitled note" aria-label="New note title"><div style="height:16px"></div><div class="modal-templates" id="new-note-templates">${['ruled','blank','graph','dots','dark','music'].map(t=>`<button class="modal-template ${t==='ruled'?'selected':''}" data-template="${t}"><div class="paper-preview ${t}"></div>${esc(I ? I.t(templateLabels[t]) : templateLabels[t])}</button>`).join('')}</div>`,action:'Create note',onReady:(m)=>{m.querySelectorAll('[data-template]').forEach(b=>b.onclick=()=>{chosen=b.dataset.template;m.querySelectorAll('[data-template]').forEach(x=>x.classList.toggle('selected',x===b))});m.querySelector('input').select()},onConfirm:(m)=>{createNote(m.querySelector('input').value.trim()||'Untitled note',chosen)}})}
function noteMenu(id,anchor){
  const n=state.notes.find(x=>x.id===id);if(!n)return;
  showPopup(anchor,[{label:'Open note',icon:'book',fn:()=>switchNote(id)},
    {label:'Export…',icon:'export',fn:()=>{switchNote(id);showExportModal()}},
    {label:'Duplicate',icon:'copy',fn:()=>{finishGesture();const clone={...n,id:uid(),title:n.title+' (copy)',pages:n.pages.map(p=>Runtime.duplicatePage(p,uid)),created:Date.now(),modified:Date.now()};state.notes.unshift(clone);switchNote(clone.id);queueSave(clone.id);toast('Note duplicated')}},
    {label:'Rename',icon:'text',fn:()=>modal({title:'Rename note',desc:'Give your note a new name.',content:`<input id="rename-input" type="text" maxlength="90" value="${esc(n.title)}">`,action:'Rename',onReady:m=>m.querySelector('input').select(),onConfirm:m=>{n.title=m.querySelector('input').value.trim()||'Untitled note';n.modified=Date.now();renderGallery();updateHeader();queueSave(n.id)}})},
    {label:'Delete note',icon:'trash',fn:()=>modal({title:'Delete this note?',desc:`“${n.title}” and all its pages will be removed from this device. This cannot be undone.`,action:'Delete note',danger:true,onConfirm:()=>{finishGesture();state.fileLinks.delete(id);state.notes=state.notes.filter(x=>x.id!==id);if(!state.notes.length)state.notes.push(newNote());switchNote(state.notes[0].id);toast('Note deleted')}})}]);
}
function pageRange(){return Runtime.pageWindow({count:current()?.pages.length||0,scrollTop:area.scrollTop,height:area.clientHeight,pageHeight:PAGE_H*state.zoom,top:pageTop,gap:pageGap})}
function visiblePage(){return pageRange().current}
function releasePage(index){
  const canvas=pageShells[index]?.querySelector('canvas');if(canvas){canvas.width=canvas.height=1;canvas.remove()}
  pageShells[index]?.querySelector('.image-selection')?.remove?.();
  activePages.delete(index);
}
function renderVisiblePages(){
  const range=pageRange(),wanted=new Set();
  for(let i=range.start;i<=range.end;i++)wanted.add(i);
  if(state.gesture)wanted.add(state.gesture.index);
  for(const index of [...activePages])if(!wanted.has(index))releasePage(index);
  for(const index of wanted){
    if(activePages.has(index)||!pageShells[index])continue;
    const canvas=document.createElement('canvas');canvas.tabIndex=0;canvas.setAttribute('aria-label',t('Page {page} drawing area',{page:index+1}));
    pageShells[index].querySelector('.sheet').prepend(canvas);activePages.add(index);bindDrawing(canvas,index);drawPage(index);
  }
}
function scheduleViewport(){
  if(viewportFrame)return;
  viewportFrame=requestAnimationFrame(()=>{viewportFrame=0;renderVisiblePages();updateHeader()});
}
function finishGesture(){const g=state.gesture;if(!g)return;if(g.finish)g.finish();else{if(g.raf)cancelAnimationFrame(g.raf);state.gesture=null;releaseInkBase(g)}}
function releaseInkBase(g){if(g?.base){g.base.width=g.base.height=1;g.base=null}}
function addPage(manual=true){
  finishGesture();const n=current();if(!n)return;const prev=n.pages[n.pages.length-1];if(manual)saveHistory();
  n.pages.push(newPage(prev?.template||'ruled'));refreshDocument();markChanged();
  if(manual){pageShells.at(-1)?.scrollIntoView({block:'start',behavior:'smooth'});toast('Page added')}
}
function refreshDocument(){
  finishGesture();const n=current();if(!n)return;
  for(const index of [...activePages])releasePage(index);
  const fragment=document.createDocumentFragment();pageShells=[];
  n.pages.forEach((p,index)=>{
    const shell=document.createElement('div');shell.className='page-shell';shell.dataset.page=index;shell.style.width=`${PAGE_W*state.zoom}px`;shell.style.height=`${PAGE_H*state.zoom}px`;
    shell.innerHTML=`<div class="sheet ${state.ruler?'show-ruler':''}" data-template="${p.template}" data-tool="${state.tool}" style="width:${PAGE_W}px;height:${PAGE_H}px;transform:scale(${state.zoom})"><div class="ruler-overlay"></div></div><span class="page-tag">${index+1} / ${n.pages.length}</span>`;
    pageShells.push(shell);fragment.appendChild(shell);
  });
  pageEl.replaceChildren(fragment);
  const style=getComputedStyle(pageEl);pageTop=parseFloat(style.paddingTop)||0;pageGap=parseFloat(style.gap)||26;
  renderVisiblePages();updateHeader();updateToolButtons();
}
function setZoom(z){
  finishGesture();const index=visiblePage(),selected=selectedImage(),before=pageShells[index]?.getBoundingClientRect(),view=area.getBoundingClientRect();
  const anchor=selected?.index===index?{x:selected.item.x+selected.item.w/2,y:selected.item.y+selected.item.h/2}:before?{x:(view.left+area.clientWidth/2-before.left)/state.zoom,y:(view.top+area.clientHeight/2-before.top)/state.zoom}:null;
  state.zoom=clamp(Math.round(z*100)/100,.4,1.8);$('zoom-display').textContent=`${Math.round(state.zoom*100)}%`;refreshDocument();
  const after=pageShells[index]?.getBoundingClientRect();if(anchor&&after){area.scrollLeft+=after.left+anchor.x*state.zoom-(view.left+area.clientWidth/2);area.scrollTop+=after.top+anchor.y*state.zoom-(view.top+area.clientHeight/2)}scheduleViewport();
}
function fitZoom(){const width=area.clientWidth-60;setZoom(Math.min(1.25,Math.max(.4,width/PAGE_W)))}
function updateToolButtons(){
  area.classList.toggle('direct-pan',state.tool==='hand'||!!state.spacePan);
  const eraser=$('eraser-tool'),pixel=state.eraserMode==='pixel-eraser';eraser.dataset.tool=state.eraserMode;
  eraser.querySelector('.eraser-icon use').setAttribute('href',pixel?'#i-pixel-eraser':'#i-eraser');
  eraser.title=`${t('Eraser (E)')} · ${t(pixel?'Pixel eraser':'Object eraser')}`;eraser.setAttribute('aria-label',t(pixel?'Pixel eraser':'Object eraser'));
  document.querySelectorAll('.tool-button[data-tool]').forEach(b=>{b.classList.toggle('active',b.dataset.tool===state.tool);b.setAttribute('aria-pressed',String(b.dataset.tool===state.tool))});document.querySelectorAll('.sheet').forEach(s=>{s.dataset.tool=state.tool;const canvas=s.querySelector('canvas');if(canvas&&!state.gesture)canvas.style.cursor=''});$('ruler-toggle').classList.toggle('active',state.ruler);$('ruler-toggle').setAttribute('aria-pressed',String(state.ruler));updateImageControls()}
function setTool(tool){finishGesture();state.tool=tool;
  if(['eraser','pixel-eraser'].includes(tool)){state.eraserMode=tool;try{localStorage.setItem('freeink-eraser-mode',tool)}catch{}}
  if(['pen','pencil','highlighter'].includes(tool))state.lastInkTool=tool;state.selection=[];syncWidth();updateToolButtons();for(const i of activePages)drawPage(i)}
function updatePalette(){
  const el=$('color-palette');
  if(!el.childElementCount){
    el.innerHTML=palette.map(color=>`<button class="color-swatch" style="--swatch:${color};${color==='#ffffff'?'border:1px solid #cad1db;':''}" data-color="${color}" title="${color}" aria-label="${esc(t('Ink color'))} ${color}"></button>`).join('');
    el.querySelectorAll('[data-color]').forEach(b=>b.onclick=()=>setInkColor(b.dataset.color));
  }
  el.querySelectorAll('[data-color]').forEach(b=>{b.classList.toggle('selected',state.color===b.dataset.color);b.setAttribute('aria-pressed',String(state.color===b.dataset.color));b.setAttribute('aria-label',t('Ink color')+' '+b.dataset.color)});
  const custom=$('custom-color');custom.style.setProperty('--ink-color',state.color);custom.title=t('Choose custom color')+' · '+state.color;custom.setAttribute('aria-label',t('Custom ink color')+' '+state.color);
}
function setInkColor(value){
  const color=Colors.normalizeHex(value);if(!color)return;
  state.color=color;updatePalette();if(['eraser','pixel-eraser','lasso','hand'].includes(state.tool))setTool(state.lastInkTool);
}
function colorMenu(anchor){
  if(state.popup?.id==='ink-color-picker'){hidePopup(true);return}
  const picker=Colors.createPicker({color:state.color,onChange:setInkColor,onClose:()=>hidePopup(true),translate:t});
  picker.element._dispose=picker.destroy;openPopup(anchor,picker.element);picker.focus();
}
function eraserMenu(anchor){
  const div=showPopup(anchor,[
    {label:'Object eraser',icon:'eraser',selected:state.eraserMode==='eraser',radio:true,fn:()=>setTool('eraser')},
    {label:'Pixel eraser',icon:'pixel-eraser',hint:'Shift+E',selected:state.eraserMode==='pixel-eraser',radio:true,fn:()=>setTool('pixel-eraser')}
  ],'Eraser mode');div.id='eraser-menu';div.setAttribute('role','menu');div.setAttribute('aria-label',t('Eraser mode'));

}
function syncWidth(){const pixel=state.tool==='pixel-eraser',w=pixel?state.eraserWidth:state.width,slider=$('stroke-width');slider.max=pixel?100:24;slider.min=pixel?2:1;slider.value=w;slider.setAttribute('aria-label',t(pixel?'Eraser size':'Stroke width'));slider.title=t(pixel?'Eraser size':'Stroke width');$('width-value').textContent=w;$('width-preview').style.width=`${Math.min(17,Math.max(4,4+w/2))}px`;$('width-preview').style.height=$('width-preview').style.width}
function setWidth(w){if(state.tool==='pixel-eraser')state.eraserWidth=clamp(+w,2,100);else state.width=clamp(+w,1,24);syncWidth()}

// Canvas rendering uses persisted vector strokes. Paper template is a separate CSS layer.
function getContext(canvas){const dpr=Math.min(Math.max(devicePixelRatio||1,1)*Math.max(state.zoom||1,1),2.5);if(canvas.width!==Math.round(PAGE_W*dpr)||canvas.height!==Math.round(PAGE_H*dpr)){canvas.width=Math.round(PAGE_W*dpr);canvas.height=Math.round(PAGE_H*dpr)}const ctx=canvas.getContext('2d');ctx.setTransform(dpr,0,0,dpr,0,0);return ctx}
function smoothStroke(ctx,pts,stroke,template=null){if(!pts?.length)return;if(stroke.inkVersion===2){Ink.drawCanvas(ctx,pts,template&&!stroke.paperTemplate?{...stroke,paperTemplate:template}:stroke);return}ctx.save();ctx.lineCap='round';ctx.lineJoin='round';const base=stroke.tool==='highlighter'?stroke.width*5:stroke.width;ctx.globalAlpha=stroke.tool==='highlighter'?.28:stroke.tool==='pencil'?.72:1;if(stroke.tool==='highlighter'&&template!=='dark')ctx.globalCompositeOperation='multiply';ctx.strokeStyle=stroke.color;ctx.fillStyle=stroke.color;ctx.lineWidth=base*(.75+(.5*(pts[0].p??.5)));if(pts.length===1){ctx.beginPath();ctx.arc(pts[0].x,pts[0].y,ctx.lineWidth/2,0,Math.PI*2);ctx.fill();ctx.restore();return}ctx.beginPath();ctx.moveTo(pts[0].x,pts[0].y);for(let j=1;j<pts.length-1;j++){const pt=pts[j],n=pts[j+1];ctx.quadraticCurveTo(pt.x,pt.y,(pt.x+n.x)/2,(pt.y+n.y)/2)}const end=pts[pts.length-1];ctx.lineTo(end.x,end.y);ctx.stroke();ctx.restore()}
function drawShape(ctx,e){const x=e.x,y=e.y,x2=e.x2,y2=e.y2,w=x2-x,h=y2-y;ctx.save();ctx.lineWidth=e.width;ctx.strokeStyle=e.color;ctx.lineCap='round';ctx.lineJoin='round';ctx.beginPath();switch(e.shape){case'rect':ctx.rect(x,y,w,h);break;case'ellipse':ctx.ellipse(x+w/2,y+h/2,Math.max(1,Math.abs(w/2)),Math.max(1,Math.abs(h/2)),0,0,Math.PI*2);break;case'triangle':ctx.moveTo(x+w/2,y);ctx.lineTo(x2,y2);ctx.lineTo(x,y2);ctx.closePath();break;case'arrow':ctx.moveTo(x,y);ctx.lineTo(x2,y2);const a=Math.atan2(h,w),r=Math.max(12,e.width*5);ctx.moveTo(x2-r*Math.cos(a-.45),y2-r*Math.sin(a-.45));ctx.lineTo(x2,y2);ctx.lineTo(x2-r*Math.cos(a+.45),y2-r*Math.sin(a+.45));break;default:ctx.moveTo(x,y);ctx.lineTo(x2,y2)}ctx.stroke();ctx.restore()}
function wrapText(ctx,text,maxWidth){const output=[];String(text).split('\n').forEach(raw=>{const parts=raw.split(/\s+/);let line='';for(const part of parts){const candidate=line?line+' '+part:part;if(ctx.measureText(candidate).width>maxWidth&&line){output.push(line);line=part}else line=candidate}output.push(line)});return output}
const textLayouts=new WeakMap();let textMeasureContext=null;
function textLayout(item){
  const key=[item.text,item.w,item.size,item.weight],cached=textLayouts.get(item);
  if(cached&&cached.key.every((v,i)=>v===key[i]))return cached;
  if(!textMeasureContext){const canvas=document.createElement('canvas');canvas.width=canvas.height=1;textMeasureContext=canvas.getContext('2d')}
  const size=item.size||22; textMeasureContext.font=`${item.weight||400} ${size}px "Segoe UI",Arial,sans-serif`;
  const lines=wrapText(textMeasureContext,item.text,item.w||500);
  let width=item.w||500;for(const line of lines)width=Math.max(width,textMeasureContext.measureText(line).width);
  const layout={key,lines,w:width,h:lines.length*size*1.44};
  textLayouts.set(item,layout);return layout;
}
function drawText(ctx,e){ctx.save();ctx.fillStyle=e.color||'#24364c';ctx.font=`${e.weight||400} ${e.size||22}px "Segoe UI",Arial,sans-serif`;ctx.textBaseline='top';textLayout(e).lines.forEach((line,i)=>ctx.fillText(line,e.x,e.y+i*(e.size||22)*1.44));ctx.restore()}
function loadRaster(src){
  if(!src)return Promise.reject(Error('Missing image'));
  const cached=imageCache.get(src);if(cached)return cached.promise;
  const controller=new AbortController(),entry={image:null,promise:null,controller};
  entry.promise=(async()=>{
    let source=src;const size=Runtime.embeddedImageSize(src);
    if(size){
      const fit=Runtime.fittedImage(size.w,size.h);
      if(fit.w!==size.w||fit.h!==size.h){
        // Legacy notebooks can still contain original camera/PDF-sized images.
        // Normalize one at a time before browser Image decoding; eviction aborts it.
        const normalized=rasterQueue.then(()=>{Runtime.checkAbort(controller.signal);return runFileWorker('image-import',{src},{signal:controller.signal,update(){}})});
        rasterQueue=normalized.catch(()=>{});source=(await normalized).src;
      }
    }
    Runtime.checkAbort(controller.signal);
    return new Promise((resolve,reject)=>{
      const image=new Image(),cleanup=()=>{image.onload=image.onerror=null;controller.signal.removeEventListener('abort',cancel)};
      const cancel=()=>{cleanup();image.src='';reject(Runtime.abortError())};
      image.onload=()=>{cleanup();entry.image=image;if(imageCache.get(src)===entry)imageCache.set(src,entry,image.naturalWidth*image.naturalHeight*4);resolve(image)};
      image.onerror=()=>{cleanup();reject(Error('Failed to load an inserted image'))};
      controller.signal.addEventListener('abort',cancel,{once:true});image.src=source;
    });
  })().catch(error=>{if(imageCache.get(src)===entry)imageCache.delete(src);throw error});
  imageCache.set(src,entry,src.length);return entry.promise;
}
function imageFor(src){return imageCache.get(src)?.image||null}
function maskBounds(item){return getBounds(item)}
function drawItem(ctx,item,index,raster=null,unmasked=false,template=null){
  if(!item)return;
  if(!unmasked&&item.erasures?.length){Ink.drawMasked(ctx,item.erasures,paint=>drawItem(paint,item,index,raster,true,template),maskBounds(item));return}
  switch(item.kind){case'stroke':smoothStroke(ctx,item.points,item,template);break;case'shape':drawShape(ctx,item);break;case'text':drawText(ctx,item);break;case'image':{const img=raster||imageFor(item.src);if(img)ctx.drawImage(img,item.x,item.y,item.w,item.h);break}}
}
function getBounds(item){
  if(item.kind==='stroke')return Runtime.strokeBounds(item);
  if(item.kind==='shape'){const pad=Math.max(8,item.shape==='arrow'?item.width*5:item.width);return {x:Math.min(item.x,item.x2)-pad,y:Math.min(item.y,item.y2)-pad,w:Math.abs(item.x2-item.x)+pad*2,h:Math.abs(item.y2-item.y)+pad*2}}
  if(item.kind==='image')return {x:item.x,y:item.y,w:item.w,h:item.h};
  const layout=textLayout(item);return {x:item.x-2,y:item.y-2,w:layout.w+4,h:layout.h+4};
}
function selectedImage(){
  if(state.selection.length!==1)return null;const pages=current()?.pages||[],find=index=>pages[index]?.items.find(item=>item.id===state.selection[0]&&item.kind==='image'&&!item.locked),preferred=state.selectionPage||0,item=find(preferred);
  if(item)return {item,index:preferred};for(let index=0;index<pages.length;index++){if(index===preferred)continue;const item=find(index);if(item)return {item,index}}return null;
}
function updateImageControls(){
  const selected=selectedImage(),controls=$('image-controls');controls.hidden=!selected;
  if(!selected)return;
  for(const [id,key,max] of [['image-width','w',PAGE_W-selected.item.x],['image-height','h',PAGE_H-selected.item.y]]){const input=$(id);input.max=String(Math.floor(Math.max(1,max)));if(document.activeElement!==input){input.value=String(Math.round(selected.item[key]*10)/10);delete input.dataset.dirty}}
}
function syncImageSelection(index){
  const shell=pageShells[index];if(!shell)return;
  const selected=selectedImage();let overlay=shell.querySelector('.image-selection');
  if(!selected||selected.index!==index||!['hand','lasso'].includes(state.tool)){overlay?.remove();return}
  if(!overlay||overlay.dataset.image!==selected.item.id){
    overlay?.remove();overlay=document.createElement('div');overlay.className='image-selection';overlay.dataset.image=selected.item.id;
    for(const handle of Images.handles){const button=document.createElement('button');button.type='button';button.className='image-handle image-handle-'+handle.id;button.style.left=handle.x*100+'%';button.style.top=handle.y*100+'%';button.setAttribute('aria-label',t(handle.label));button.title=t(handle.label);button.dataset.i18nTitle=handle.label;button.dataset.i18nAria=handle.label;button.setAttribute('aria-describedby','image-resize-help');
      button.onpointerdown=event=>{event.stopPropagation();shell.querySelector('canvas')?._imageResize?.(event,handle.id)};
      button.onkeydown=event=>{if(!['ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(event.key))return;event.preventDefault();event.stopPropagation();const amount=event.shiftKey?10:1,dx=event.key==='ArrowLeft'?-amount:event.key==='ArrowRight'?amount:0,dy=event.key==='ArrowUp'?-amount:event.key==='ArrowDown'?amount:0;const active=selectedImage();if(active){const key=handle.id+event.key,previous=state.nudgeKey;changeImageBox(Images.resizeBox(active.item,handle.id,dx,dy),!event.repeat||previous?.id!==active.item.id||previous.key!==key);state.nudgeKey={id:active.item.id,key}}};overlay.appendChild(button)}
    shell.appendChild(overlay);
  }
  const item=selected.item;overlay.style.left=item.x*state.zoom+'px';overlay.style.top=item.y*state.zoom+'px';overlay.style.width=item.w*state.zoom+'px';overlay.style.height=item.h*state.zoom+'px';
}
function redrawSelection(){updateImageControls();for(const index of activePages)drawPage(index)}
function changeImageBox(box,recordHistory=true){
  finishGesture();const selected=selectedImage();if(!selected||Images.sameBox(selected.item,box))return;
  if(recordHistory)saveHistory();const page=curPage(selected.index),k=page.items.indexOf(selected.item);page.items[k]=Images.transformImage(recordHistory?Runtime.writableItem(selected.item):selected.item,box);markChanged();redrawSelection();
}
function imageOptions(anchor){
  const selected=selectedImage();if(!selected)return;
  showPopup(anchor,[{label:'Bring to front',fn:()=>arrangeImage(true)},{label:'Send to back',fn:()=>arrangeImage(false)},{separator:true},{label:'Fit image to view',fn:()=>{const active=selectedImage();if(active)changeImageBox(Images.placeImage(active.item,insertionView(active.index)))}},{label:'Reset proportions',fn:()=>{
    const active=selectedImage();if(!active)return;const native=imageFor(active.item.src),size=native?{w:native.naturalWidth,h:native.naturalHeight}:Runtime.embeddedImageSize(active.item.src);if(!size)return;
    changeImageBox(Images.restoreProportions(active.item,size.h/size.w));
  }}],'Image options');
}
function arrangeImage(front){
  finishGesture();const selected=selectedImage();if(!selected)return;const items=curPage(selected.index).items,from=items.indexOf(selected.item),floor=items.reduce((n,item,i)=>item.locked?i+1:n,0),to=front?items.length-1:Math.min(floor,from);
  if(from===to)return;saveHistory();items.splice(from,1);items.splice(to,0,selected.item);markChanged();redrawSelection();
}
function drawSelection(ctx,page){if(!state.selection.length)return;ctx.save();ctx.strokeStyle='#3485ed';ctx.fillStyle='#3485ed';ctx.lineWidth=1.5/state.zoom;ctx.setLineDash([5/state.zoom,4/state.zoom]);page.items.filter(i=>state.selection.includes(i.id)&&!(state.selection.length===1&&i.kind==='image')).forEach(item=>{const b=getBounds(item);ctx.strokeRect(b.x-4,b.y-4,b.w+8,b.h+8)});ctx.restore()}
let wetCanvas=null,wetCtx=null,wetDirty=null;
function attachWetCanvas(dryCanvas){
  if(!dryCanvas?.parentElement)return null;
  if(!wetCanvas){
    wetCanvas=document.createElement('canvas');wetCanvas.className='wet-canvas';wetCanvas.setAttribute('aria-hidden','true');
    wetCtx=wetCanvas.getContext('2d',{desynchronized:true,alpha:true})||wetCanvas.getContext('2d');
  }
  if(wetCanvas.width!==dryCanvas.width||wetCanvas.height!==dryCanvas.height){
    wetCanvas.width=dryCanvas.width;wetCanvas.height=dryCanvas.height;wetDirty=null;
  }
  if(wetCanvas.parentElement!==dryCanvas.parentElement){
    if(wetCtx){wetCtx.setTransform(1,0,0,1,0,0);wetCtx.clearRect(0,0,wetCanvas.width,wetCanvas.height);wetDirty=null}
    dryCanvas.parentElement.appendChild(wetCanvas);
  }
  return wetCtx;
}
function clearWetCanvas(detach=false){
  if(wetCtx&&wetCanvas){
    wetCtx.setTransform(1,0,0,1,0,0);
    if(wetDirty)wetCtx.clearRect(wetDirty.x,wetDirty.y,wetDirty.w,wetDirty.h);
    else wetCtx.clearRect(0,0,wetCanvas.width,wetCanvas.height);
    wetDirty=null;
  }
  if(detach&&wetCanvas?.parentElement)wetCanvas.remove();
}
function paintLiveInk(canvas,g){
  const page=curPage(g.index),template=page?.template||null;
  if(g.stroke.kind!=='erase'&&canvas?.parentElement){
    const wctx=attachWetCanvas(canvas);
    if(wctx){
      g.wet=true;
      const dpr=wetCanvas.width/PAGE_W;
      wctx.setTransform(1,0,0,1,0,0);
      if(wetDirty)wctx.clearRect(wetDirty.x,wetDirty.y,wetDirty.w,wetDirty.h);
      const pts=g.delay?g.visible||[]:(g.predicted?.length?(g.visible||[]).concat(g.predicted):(g.visible||[]));
      if(pts.length){
        const b=Runtime.strokeBounds({...g.stroke,points:pts}),pad=Math.max(12,(g.stroke.width||3)*4);
        const rx=Math.max(0,Math.floor((b.x-pad)*dpr)),ry=Math.max(0,Math.floor((b.y-pad)*dpr));
        const rw=Math.min(wetCanvas.width,Math.ceil((b.x+b.w+pad)*dpr))-rx,rh=Math.min(wetCanvas.height,Math.ceil((b.y+b.h+pad)*dpr))-ry;
        wetDirty=rw>0&&rh>0?{x:rx,y:ry,w:rw,h:rh}:null;
        wctx.setTransform(dpr,0,0,dpr,0,0);
        smoothStroke(wctx,pts,g.stroke,template);
      }else wetDirty=null;
      return;
    }
  }
  const ctx=getContext(canvas);
  if(!g.base){g.base=document.createElement('canvas');g.base.width=canvas.width;g.base.height=canvas.height;g.base.getContext('2d').drawImage(canvas,0,0)}
  ctx.save();ctx.setTransform(1,0,0,1,0,0);ctx.clearRect(0,0,canvas.width,canvas.height);ctx.drawImage(g.base,0,0);ctx.restore();
  if(g.stroke.kind==='erase')Ink.eraseCanvas(ctx,g.visible||[],g.stroke.width);else smoothStroke(ctx,g.visible||[],g.stroke,template);
}
function drawPage(index,finished=null){
  const page=curPage(index),canvas=pageShells[index]?.querySelector('canvas');
  if(!page||!canvas){if(finished?.wet)clearWetCanvas(true);releaseInkBase(finished);return}
  syncImageSelection(index);
  if(finished?.wet){
    const ctx=getContext(canvas);
    drawItem(ctx,page.items.at(-1),index,null,false,page.template);
    drawSelection(ctx,page);
    clearWetCanvas(true);
    return;
  }
  if(finished?.base){
    const ctx=getContext(canvas);ctx.save();ctx.setTransform(1,0,0,1,0,0);ctx.clearRect(0,0,canvas.width,canvas.height);ctx.drawImage(finished.base,0,0);ctx.restore();
    if(finished.stroke.kind==='erase')Ink.eraseCanvas(ctx,finished.points,finished.stroke.width);else drawItem(ctx,page.items.at(-1),index,null,false,page.template);drawSelection(ctx,page);releaseInkBase(finished);return;
  }
  const g=state.gesture;
  if(g?.mode==='draw'&&g.index===index){paintLiveInk(canvas,g);return}
  canvas._renderVersion=(canvas._renderVersion||0)+1;
  canvas.dataset.ready='false';canvas.parentElement.dataset.loading=t('Rendering page…');
  if(canvas._painting)return;
  canvas._painting=(async()=>{
    while(canvas.isConnected){
      const version=canvas._renderVersion,ctx=getContext(canvas);ctx.clearRect(0,0,PAGE_W,PAGE_H);let yielded=performance.now();
      for(const item of page.items){
        if(!canvas.isConnected||version!==canvas._renderVersion)break;
        if(item.kind==='image'){
          try{const image=await loadRaster(item.src);if(!canvas.isConnected||version!==canvas._renderVersion)break;drawItem(ctx,item,index,image,false,page.template)}catch(error){if(error.name!=='AbortError'){console.warn(error);toast('An image could not be loaded')}}
        }else drawItem(ctx,item,index,null,false,page.template);
        if(performance.now()-yielded>8){await Runtime.yieldToMain();yielded=performance.now()}
      }
      if(!canvas.isConnected)return;
      if(version!==canvas._renderVersion)continue;
      const active=state.gesture;
      if(active?.index===index){
        if(active.mode==='shape')drawShape(ctx,{kind:'shape',shape:state.shape,x:active.start.x,y:active.start.y,x2:active.end.x,y2:active.end.y,color:state.color,width:state.width});
        else if(active.mode==='lasso'){
          ctx.save();ctx.beginPath();ctx.moveTo(active.points[0].x,active.points[0].y);for(const p of active.points.slice(1))ctx.lineTo(p.x,p.y);ctx.strokeStyle='#3279d9';ctx.setLineDash([6,4]);ctx.lineWidth=1.5;ctx.stroke();ctx.restore();
        }
      }
      drawSelection(ctx,page);canvas.dataset.ready='true';delete canvas.parentElement.dataset.loading;return;
    }
  })().catch(error=>{console.error(error);if(canvas.isConnected){canvas.parentElement.dataset.loading=t('Could not render this page');toast('Could not render this page')}}).finally(()=>{canvas._painting=null});
}
function templateOnCanvas(ctx,template){ctx.save();ctx.fillStyle=template==='dark'?'#243340':'white';ctx.fillRect(0,0,PAGE_W,PAGE_H);ctx.lineWidth=1;ctx.strokeStyle='#d8e6f7';if(template==='ruled'){for(let y=31;y<PAGE_H;y+=32){ctx.beginPath();ctx.moveTo(0,y+.5);ctx.lineTo(PAGE_W,y+.5);ctx.stroke()}ctx.strokeStyle='#ffced0';ctx.beginPath();ctx.moveTo(72,0);ctx.lineTo(72,PAGE_H);ctx.stroke()}if(template==='graph'){for(let x=0;x<PAGE_W;x+=32){ctx.beginPath();ctx.moveTo(x+.5,0);ctx.lineTo(x+.5,PAGE_H);ctx.stroke()}for(let y=0;y<PAGE_H;y+=32){ctx.beginPath();ctx.moveTo(0,y+.5);ctx.lineTo(PAGE_W,y+.5);ctx.stroke()}}if(template==='dots'){ctx.fillStyle='#b8cde5';for(let x=12;x<PAGE_W;x+=24)for(let y=12;y<PAGE_H;y+=24){ctx.beginPath();ctx.arc(x,y,1.15,0,Math.PI*2);ctx.fill()}}if(template==='music'){for(let y0=19;y0<PAGE_H;y0+=168)for(let t=0;t<5;t++){const y=y0+t*12;ctx.beginPath();ctx.moveTo(0,y+.5);ctx.lineTo(PAGE_W,y+.5);ctx.stroke()}}ctx.restore()}
async function pageToCanvas(page,index,scale=1,operation,background='paper'){
  const canvas=document.createElement('canvas');canvas.width=Math.round(PAGE_W*scale);canvas.height=Math.round(PAGE_H*scale);
  try{
    const ctx=canvas.getContext('2d');ctx.scale(scale,scale);let lastYield=performance.now();
    for(const item of page.items){
      Runtime.checkAbort(operation?.signal);
      if(item.kind==='image'){const image=await loadRaster(item.src);drawItem(ctx,item,index,image,false,page.template)}else drawItem(ctx,item,index,null,false,page.template);
      if(performance.now()-lastYield>8){await Runtime.yieldToMain(operation?.signal);lastYield=performance.now()}
    }
    if(background!=='transparent'){
      const paper=document.createElement('canvas');paper.width=canvas.width;paper.height=canvas.height;const paperCtx=paper.getContext('2d');paperCtx.scale(scale,scale);
      if(background==='white'){paperCtx.fillStyle='white';paperCtx.fillRect(0,0,PAGE_W,PAGE_H)}else templateOnCanvas(paperCtx,page.template);
      ctx.save();ctx.setTransform(1,0,0,1,0,0);ctx.globalCompositeOperation='destination-over';ctx.drawImage(paper,0,0);ctx.restore();paper.width=paper.height=1;
    }
    return canvas;
  }catch(error){canvas.width=canvas.height=1;throw error}
}

// Pointer-based input works with Windows touchscreens, mice, and pressure-sensitive pens.
function loc(e,canvas){const r=canvas.getBoundingClientRect();return {
  x:clamp((e.clientX-r.left)/state.zoom,0,PAGE_W),
  y:clamp((e.clientY-r.top)/state.zoom,0,PAGE_H),
  p:e.pointerType==='pen'?clamp(Number.isFinite(e.pressure)?e.pressure:.5,.03,1):.5,
  tx:e.pointerType==='pen'?clamp(e.tiltX||0,-90,90):0,
  ty:e.pointerType==='pen'?clamp(e.tiltY||0,-90,90):0,
  twist:e.pointerType==='pen'?(e.twist||0):0
}}
// Capture coalesced pen samples at full input rate, simulate subtle velocity
// pressure for mouse/touch, and keep transient predicted samples for wet ink.
function sampleInk(g,e,canvas){
  let samples=[];
  try{samples=typeof e.getCoalescedEvents==='function'?e.getCoalescedEvents():[]}catch{}
  const simVel=g.stroke?.kind==='stroke'&&g.stroke.tool!=='highlighter';
  for(const sample of [...samples,e]){
    const p=loc(sample,canvas);
    const clock=performance.now();
    let time=Number.isFinite(sample.timeStamp)&&Math.abs(sample.timeStamp-clock)<60000?sample.timeStamp:clock;
    const last=g.points[g.points.length-1];
    if(last)time=Math.max(time,last.t);
    // A lift reports zero pressure after contact ends; it is not a new nib
    // width. Preserve the last contact pressure at the final position.
    if(last&&e.type==='pointerup'&&sample.pointerType==='pen'&&sample.pressure===0){
      p.p=last.p;p.tx=last.tx;p.ty=last.ty;p.twist=last.twist;
    }else if(simVel&&sample.pointerType!=='pen'){
      if(!last)p.p=.48;
      else{
        const dist=Math.hypot(p.x-last.x,p.y-last.y),dt=Math.max(time-last.t,4);
        const speed=dist/dt,target=clamp(.60-speed*.14,.30,.62);
        p.p=last.p*.72+target*.28;
      }
    }
    Ink.appendSample(g.points,{...p,t:time});
  }
  g.predicted=[];
  if(!g.delay&&e.type!=='pointerup'&&typeof e.getPredictedEvents==='function'){
    try{
      const last=g.points[g.points.length-1];
      if(last){
        for(const pred of e.getPredictedEvents().slice(0,2)){
          const pt=loc(pred,canvas);
          if(Math.hypot(pt.x-last.x,pt.y-last.y)<=24){
            pt.p=last.p;pt.tx=last.tx;pt.ty=last.ty;pt.twist=last.twist;
            g.predicted.push(pt);
          }
        }
      }
    }catch{}
  }
}
function animateInk(g,index){
  if(g.raf)return;
  g.raf=requestAnimationFrame(()=>{
    g.raf=0;
    if(state.gesture!==g)return;
    if(!g.delay){
      g.visible=g.points;
      drawPage(index);
      return;
    }
    const visible=Ink.visibleSamples(g.points,performance.now(),g.delay);
    // A delayed interpolated tip may move without changing array length.
    const tip=visible[visible.length-1],previous=g.visible[g.visible.length-1];
    if(visible.length!==g.visible.length || (!tip)!==(!previous) ||
       (tip&&previous&&(tip.x!==previous.x||tip.y!==previous.y||tip.p!==previous.p||tip.tx!==previous.tx||tip.ty!==previous.ty))){
      g.visible=visible;drawPage(index);
    }
    if(g.delay&&g.points.length&&g.points[g.points.length-1].t>performance.now()-g.delay)animateInk(g,index);
  });
}
function pointSegmentDistance(p,a,b){const dx=b.x-a.x,dy=b.y-a.y,l=dx*dx+dy*dy;const t=l?clamp(((p.x-a.x)*dx+(p.y-a.y)*dy)/l,0,1):0;return Math.hypot(p.x-a.x-t*dx,p.y-a.y-t*dy)}
function hitItem(item,p){
  if(item.locked)return false;
  for(const mask of item.erasures||[]){const aspect=mask.aspect||1,q={x:p.x,y:p.y/aspect};
    if(mask.points.length===1&&Math.hypot(q.x-mask.points[0].x,q.y-mask.points[0].y/aspect)<mask.width/2)return false;
    for(let i=1;i<mask.points.length;i++)if(pointSegmentDistance(q,{x:mask.points[i-1].x,y:mask.points[i-1].y/aspect},{x:mask.points[i].x,y:mask.points[i].y/aspect})<mask.width/2)return false;
  }
  if(item.kind==='stroke'){const ps=item.points,rad=Math.max(10,item.width*(item.tool==='highlighter'?3:1.8));if(ps.length===1)return Math.hypot(p.x-ps[0].x,p.y-ps[0].y)<rad;for(let i=1;i<ps.length;i++)if(pointSegmentDistance(p,ps[i-1],ps[i])<rad)return true;return false}
  const b=getBounds(item);if(item.kind==='shape'&&['line','arrow'].includes(item.shape))return pointSegmentDistance(p,{x:item.x,y:item.y},{x:item.x2,y:item.y2})<13;
  return p.x>=b.x-8&&p.y>=b.y-8&&p.x<=b.x+b.w+8&&p.y<=b.y+b.h+8;
}
function pointInPoly(p,vs){let inside=false;for(let i=0,j=vs.length-1;i<vs.length;j=i++){const a=vs[i],b=vs[j];if(((a.y>p.y)!==(b.y>p.y))&&(p.x<(b.x-a.x)*(p.y-a.y)/(b.y-a.y)+a.x))inside=!inside}return inside}
function hitImage(item,p){return item.kind==='image'&&!item.locked&&p.x>=item.x&&p.y>=item.y&&p.x<=item.x+item.w&&p.y<=item.y+item.h}
function hitSelected(page,p){return page.items.some(item=>state.selection.includes(item.id)&&(item.kind==='image'?hitImage(item,p):hitItem(item,p)))}
function moveItem(item,dx,dy){Runtime.translateErasures(item,dx,dy);if(item.kind==='stroke'){item.points.forEach(p=>{p.x+=dx;p.y+=dy})}else{item.x+=dx;item.y+=dy;if(item.kind==='shape'){item.x2+=dx;item.y2+=dy}}}
function eraseAt(page,p,beforeErase){for(let i=page.items.length-1;i>=0;i--){if(hitItem(page.items[i],p)){beforeErase?.();page.items.splice(i,1);return true}}return false}
function updateObjectGesture(g,p,shiftKey=false){
  const page=curPage(g.index);if(!page)return;
  if(g.mode==='resize'||g.image){
    const k=page.items.findIndex(item=>item.id===g.id);if(k<0)return;
    const box=g.mode==='resize'?Images.resizeBox(g.box,g.handle,p.x-g.start.x,p.y-g.start.y,{keepAspect:shiftKey}):Images.moveBox(g.box,p.x-g.start.x,p.y-g.start.y);
    if(g.mode==='move'&&!g.changed&&Math.hypot(p.x-g.start.x,p.y-g.start.y)*state.zoom<3)return;
    if(Images.sameBox(page.items[k],box))return;
    if(!g.changed){saveHistory();page.items[k]=Runtime.writableItem(page.items[k])}
    Images.transformImage(page.items[k],box);g.changed=true;
  }else if(g.mode==='move'){
    const dx=p.x-g.last.x,dy=p.y-g.last.y;if(!dx&&!dy)return;
    if(!g.changed){if(Math.hypot(p.x-g.start.x,p.y-g.start.y)*state.zoom<3)return;saveHistory();page.items=page.items.map(item=>state.selection.includes(item.id)?Runtime.writableItem(item):item)}
    page.items.filter(item=>state.selection.includes(item.id)).forEach(item=>moveItem(item,dx,dy));g.last=p;g.changed=true;
  }
  updateImageControls();
}
function queueObjectGesture(g,p,shiftKey){
  g.pending={p,shiftKey};if(g.raf)return;
  g.raf=requestAnimationFrame(()=>{g.raf=0;if(state.gesture!==g)return;const sample=g.pending;g.pending=null;updateObjectGesture(g,sample.p,sample.shiftKey);drawPage(g.index)});
}
function bindDrawing(canvas,index){
  canvas.addEventListener('contextmenu',e=>e.preventDefault());
  canvas.addEventListener('dblclick',e=>{if(state.tool!=='lasso'&&state.tool!=='text'&&state.tool!=='hand')return;const point=loc(e,canvas);const item=[...curPage(index).items].reverse().find(item=>item.kind==='text'&&hitItem(item,point));if(item)startTextEdit(canvas,index,{x:item.x,y:item.y},item)});
  function pointerDown(e,handle=null){
    if(state.closing||state.operation||state.gesture||e.isPrimary===false||(e.pointerType==='mouse'&&e.button!==0&&e.button!==1))return;
    if(canvas.dataset?.ready==='false'){toast('Page is still loading…');return}
    if(document.querySelector('.text-editor'))finishActiveText(true);const p=loc(e,canvas),page=curPage(index);if(!page)return;
    state.nudgeKey=null;e.preventDefault?.();canvas.focus?.({preventScroll:true});canvas.setPointerCapture(e.pointerId);
    const gesture=(mode,values={})=>{const g={finish:()=>finish({type:'interrupted',pointerId:e.pointerId}),mode,index,pointerId:e.pointerId,changed:false,...values};state.gesture=g;return g};
    // Space and the middle mouse button always navigate, including over images.
    if(state.spacePan||e.button===1){gesture('pan',{startX:e.clientX,startY:e.clientY,scrollLeft:area.scrollLeft,scrollTop:area.scrollTop});canvas.style.cursor='grabbing';return}
    if(handle){const image=page.items.find(item=>item.id===state.selection[0]&&item.kind==='image'&&!item.locked);if(image){gesture('resize',{id:image.id,handle,start:p,box:{x:image.x,y:image.y,w:image.w,h:image.h}});canvas.style.cursor=handle+'-resize';return}}
    if(state.tool==='hand'||state.tool==='lasso'){
      const image=[...page.items].reverse().find(item=>hitImage(item,p));
      if(state.tool==='lasso'&&state.selection.length&&hitSelected(page,p)){
        const selected=page.items.filter(item=>state.selection.includes(item.id)),single=selected.length===1&&selected[0].kind==='image'?selected[0]:null;
        gesture('move',{start:p,last:p,image:!!single,id:single?.id,box:single?{x:single.x,y:single.y,w:single.w,h:single.h}:null});return;
      }
      if(image){state.selection=[image.id];state.selectionPage=index;gesture('move',{id:image.id,image:true,start:p,box:{x:image.x,y:image.y,w:image.w,h:image.h}});canvas.style.cursor='move';redrawSelection();return}
      state.selection=[];redrawSelection();
      if(state.tool==='hand'){gesture('pan',{startX:e.clientX,startY:e.clientY,scrollLeft:area.scrollLeft,scrollTop:area.scrollTop});canvas.style.cursor='grabbing';return}
      gesture('lasso',{points:[p]});return;
    }
    if(state.tool==='text'){canvas.releasePointerCapture(e.pointerId);startTextEdit(canvas,index,p);return}
    if(state.tool==='eraser'){const g=gesture('erase');if(eraseAt(page,p,()=>saveHistory())){g.changed=true;drawPage(index)}return}
    if(state.tool==='shape')gesture('shape',{start:p,end:p});
    else{const g=gesture('draw',{points:[],visible:[],predicted:[],delay:state.tool==='pixel-eraser'?0:state.inkDelay,raf:0,stroke:{id:uid(),kind:state.tool==='pixel-eraser'?'erase':'stroke',inkVersion:2,tool:state.tool,color:state.color,width:state.tool==='pixel-eraser'?state.eraserWidth:state.width,smoothing:state.inkSmoothing||'natural',points:[]}});sampleInk(g,e,canvas);g.visible=g.delay?g.points.slice(0,1):g.points;animateInk(g,index)}
    drawPage(index);
  }
  canvas._imageResize=pointerDown;canvas.addEventListener('pointerdown',pointerDown);
  canvas.addEventListener('pointerrawupdate',e=>{
    const g=state.gesture;
    if(!g||g.mode!=='draw'||g.index!==index||(g.pointerId!=null&&g.pointerId!==e.pointerId))return;
    g.lastRawTs=e.timeStamp;sampleInk(g,e,canvas);animateInk(g,index);
  });
  canvas.addEventListener('pointermove',e=>{
    const g=state.gesture;
    if(!g){if(state.tool==='hand'&&!state.spacePan){const p=loc(e,canvas);canvas.style.cursor=curPage(index).items.some(item=>hitImage(item,p))?'move':''}return}
    if(g.index!==index||(g.pointerId!=null&&g.pointerId!==e.pointerId))return;
    const p=loc(e,canvas);if(g.mode==='pan'){area.scrollLeft=g.scrollLeft-(e.clientX-g.startX);area.scrollTop=g.scrollTop-(e.clientY-g.startY);return}
    if(g.mode==='draw'){if(g.lastRawTs!==e.timeStamp){sampleInk(g,e,canvas);animateInk(g,index)}}
    else if(g.mode==='move'||g.mode==='resize'){queueObjectGesture(g,p,e.shiftKey);return}
    else if(g.mode==='lasso'){const last=g.points.at(-1);if(Math.hypot(p.x-last.x,p.y-last.y)>.8)g.points.push(p)}
    else if(g.mode==='shape')g.end=p;
    else if(g.mode==='erase'){if(eraseAt(curPage(index),p,()=>{if(!g.changed)saveHistory()}))g.changed=true}
    if(g.mode!=='draw')drawPage(index);
    if(g.mode==='draw'&&e.clientY>area.getBoundingClientRect().bottom-48&&area.scrollTop+area.clientHeight<area.scrollHeight-10)area.scrollTop+=4;
  });
  function finish(e){
    const g=state.gesture;if(!g||g.index!==index||(g.pointerId!=null&&g.pointerId!==e.pointerId))return;
    if(g.raf)cancelAnimationFrame(g.raf);
    if(g.mode==='move'||g.mode==='resize'){
      const sample=e.type==='pointerup'?{p:loc(e,canvas),shiftKey:e.shiftKey}:g.pending;
      if(sample)updateObjectGesture(g,sample.p,sample.shiftKey);
    }
    state.gesture=null;if(canvas.hasPointerCapture?.(g.pointerId))canvas.releasePointerCapture(g.pointerId);canvas.style.cursor='';const page=curPage(index);if(!page)return;
    if(g.mode==='draw'){
      if(e.type==='pointerup')sampleInk(g,e,canvas);
      if(g.points.length){if(g.stroke.kind==='erase'){const erased=Runtime.eraseItems(page.items,{width:g.stroke.width,points:g.points.map(p=>({x:p.x,y:p.y}))},maskBounds);if(erased.changed){saveHistory();page.items=erased.items;markChanged()}}
      else{saveHistory();page.items.push({...g.stroke,points:g.points.map(({t,...point})=>point)});markChanged()}}
    }else if(g.mode==='shape'){
      if(e.type==='pointerup')g.end=loc(e,canvas);
      if(Math.hypot(g.end.x-g.start.x,g.end.y-g.start.y)>4){saveHistory();page.items.push({id:uid(),kind:'shape',shape:state.shape,color:state.color,width:state.width,x:g.start.x,y:g.start.y,x2:g.end.x,y2:g.end.y});markChanged()}
    }else if(g.mode==='lasso'){
      const selected=g.points.length<3?[...page.items].reverse().filter(item=>hitItem(item,g.points[0])).slice(0,1):page.items.filter(item=>{if(item.locked)return false;if(item.kind==='stroke')return item.points.some(p=>pointInPoly(p,g.points));const b=getBounds(item);return pointInPoly({x:b.x+b.w/2,y:b.y+b.h/2},g.points)});
      state.selection=selected.map(item=>item.id);state.selectionPage=index;updateImageControls();
    }else if((g.mode==='erase'||g.mode==='move'||g.mode==='resize')&&g.changed)markChanged();
    drawPage(index,g.mode==='draw'?g:null);setUndoButtons();
  }
  canvas.addEventListener('pointerup',finish);canvas.addEventListener('pointercancel',finish);canvas.addEventListener('lostpointercapture',finish);
}
function startTextEdit(canvas,index,p,item=null){
  if(document.querySelector('.text-editor'))finishActiveText(true);
  const editor=document.createElement('textarea'),position=item?p:{x:Math.min(p.x,PAGE_W-160),y:Math.min(p.y,PAGE_H-48)};let finished=false;
  editor.className='text-editor';editor.value=item?.text||'';editor.style.left=`${position.x}px`;editor.style.top=`${position.y}px`;
  editor.style.color=item?.color||state.color;editor.style.fontSize=`${item?.size||22}px`;editor.style.fontWeight=String(item?.weight||400);
  const initialWidth=item?.w||Math.min(275,PAGE_W-position.x);
  editor.style.width=`${initialWidth}px`;editor.style.minWidth=`${Math.min(160,initialWidth)}px`;editor.style.maxWidth=`${Math.max(160,PAGE_W-position.x)}px`;editor.style.maxHeight=`${Math.max(40,PAGE_H-position.y)}px`;
  if(item)editor.style.height=`${Math.min(300,Math.max(48,textLayout(item).h+12))}px`;
  editor.placeholder=t('Type your note…');canvas.parentElement.appendChild(editor);editor.focus({preventScroll:true});
  const finish=save=>{
    if(finished||!editor.isConnected)return;finished=true;
    const text=editor.value,width=Math.max(1,parseFloat(editor.style.width)||item?.w||275),page=curPage(index);editor.remove();if(!page)return;
    if(save){
      if(item){const k=page.items.indexOf(item);if(k>=0&&(!text.trim()||text!==item.text||width!==item.w)){
        saveHistory();if(text.trim())page.items[k]={...item,text,w:width};else{page.items.splice(k,1);state.selection=state.selection.filter(id=>id!==item.id)}markChanged();
      }}else if(text.trim()){saveHistory();page.items.push({id:uid(),kind:'text',text,x:position.x,y:position.y,w:width,size:22,color:state.color});markChanged()}
    }
    updateImageControls();drawPage(index);
  };
  editor._finish=finish;editor.addEventListener('blur',()=>finish(true));editor.addEventListener('keydown',event=>{
    if(event.key==='Escape'){event.preventDefault();event.stopPropagation();finish(false);canvas.focus({preventScroll:true})}
    if(event.key==='Enter'&&(event.ctrlKey||event.metaKey)){event.preventDefault();event.stopPropagation();finish(true);canvas.focus({preventScroll:true})}
  });
}
function finishActiveText(save=true){document.querySelector('.text-editor')?._finish?.(save)}
function deleteSelection(){finishGesture();if(!state.selection.length)return;saveHistory();current().pages.forEach(p=>p.items=p.items.filter(i=>!state.selection.includes(i.id)));const count=state.selection.length;state.selection=[];redrawSelection();markChanged();toast(t(count===1?'{count} item deleted':'{count} items deleted',{count}));focusSelectedPage()}
function duplicateSelection(){finishGesture();if(!state.selection.length)return;saveHistory();for(const page of current().pages){const copied=page.items.filter(i=>state.selection.includes(i.id)).map(x=>{const c=Runtime.writableItem(x);c.id=uid();if(c.kind==='image')Images.transformImage(c,Images.moveBox(c,22,22));else moveItem(c,22,22);return c});page.items.push(...copied);if(copied.length)state.selection=copied.map(x=>x.id)}redrawSelection();markChanged();toast('Selection duplicated');focusSelectedPage()}
function focusSelectedPage(){const index=selectedImage()?.index??state.selectionPage??visiblePage();pageShells[index]?.querySelector('canvas')?.focus({preventScroll:true})}

function hidePopup(restoreFocus=false){
  const popup=state.popup,anchor=state.popupAnchor;state.popup=null;state.popupAnchor=null;
  popup?._dispose?.();popup?.remove();anchor?.setAttribute('aria-expanded','false');if(restoreFocus&&anchor?.isConnected)anchor.focus();
}
function openPopup(anchor,div){
  hidePopup();$('popup-layer').appendChild(div);state.popup=div;state.popupAnchor=anchor;anchor.setAttribute('aria-expanded','true');
  const a=anchor.getBoundingClientRect(),{height:h,width:w}=div.getBoundingClientRect();
  const left=Math.max(8,Math.min(innerWidth-w-8,a.left));let top=a.bottom+6;if(top+h>innerHeight-8)top=Math.max(8,a.top-h-6);
  div.style.left=left+'px';div.style.top=top+'px';div.addEventListener('pointerdown',e=>e.stopPropagation());return div;
}
function showPopup(anchor,items,title){
  const div=document.createElement('div');div.className='popup';div.setAttribute('role','menu');if(title){div.setAttribute('aria-label',t(title));div.innerHTML=`<div class="popup-title">${esc(t(title))}</div>`}
  for(const item of items){
    if(item.separator){div.insertAdjacentHTML('beforeend','<div class="popup-divider"></div>');continue}
    const b=document.createElement('button');b.type='button';b.className='popup-item';
    b.tabIndex=-1;b.setAttribute('role',item.radio?'menuitemradio':'menuitem');if(item.radio)b.setAttribute('aria-checked',String(!!item.selected));
    b.innerHTML=(item.preview?`<span class="paper-preview ${item.preview}"></span>`:item.icon?`<svg><use href="#i-${item.icon}"/></svg>`:'')+`<span>${esc(t(item.label))}</span>`+(item.selected?'<svg class="check"><use href="#i-check"/></svg>':item.hint?`<span class="hint">${esc(t(item.hint))}</span>`:'');
    b.onclick=()=>{hidePopup(true);item.fn?.()};div.appendChild(b);
  }
  openPopup(anchor,div);const buttons=[...div.querySelectorAll('button')];(buttons.find(b=>b.getAttribute('aria-checked')==='true')||buttons[0])?.focus({preventScroll:true});
  div.addEventListener('keydown',event=>{
    if(event.key==='Tab'){hidePopup(true);return}const index=buttons.indexOf(document.activeElement);let next;
    if(event.key==='ArrowDown')next=(index+1)%buttons.length;else if(event.key==='ArrowUp')next=(index+buttons.length-1)%buttons.length;
    else if(event.key==='Home')next=0;else if(event.key==='End')next=buttons.length-1;else return;
    event.preventDefault();event.stopPropagation();buttons[next]?.focus({preventScroll:true});
  });return div;
}
function outsidePopup(e){if(state.popup&&!state.popup.contains(e.target)&&!state.popupAnchor?.contains(e.target))hidePopup()}
function modal({title,desc,content='',action='Done',danger=false,onConfirm=()=>{},onReady=()=>{}}){hidePopup();const backdrop=document.createElement('div');backdrop.className='modal-backdrop';backdrop.innerHTML=`<div class="modal" role="dialog" aria-modal="true" aria-label="${esc(t(title))}"><h2>${esc(t(title))}</h2><p>${esc(t(desc||''))}</p>${content}<div class="modal-actions"><button class="cancel">${esc(t('Cancel'))}</button><button class="primary confirm" style="${danger?'background:#d84b4b;border-color:#d84b4b;':''}">${esc(t(action))}</button></div></div>`;document.body.appendChild(backdrop);const box=backdrop.querySelector('.modal');const close=()=>backdrop.remove();box.querySelector('.cancel').onclick=close;box.querySelector('.confirm').onclick=()=>{onConfirm(box);close()};backdrop.addEventListener('click',e=>{if(e.target===backdrop)close()});backdrop.addEventListener('keydown',e=>{if(e.key==='Escape')close();if(e.key==='Enter'&&e.target.tagName==='INPUT'){e.preventDefault();onConfirm(box);close()}});onReady(box)}
function templateMenu(anchor){showPopup(anchor,Object.entries(templateLabels).map(([key,label])=>({label,preview:key,selected:curPage(visiblePage())?.template===key,fn:()=>{saveHistory();curPage(visiblePage()).template=key;refreshDocument();markChanged();toast(label+' applied')}})).concat([{separator:true},{label:'Apply this paper to all pages',icon:'paper',fn:()=>{saveHistory();const t=curPage(visiblePage()).template;current().pages.forEach(p=>p.template=t);refreshDocument();markChanged();toast('Paper applied to every page')}}]),'PAPER STYLE')}
function shapeMenu(anchor){showPopup(anchor,[['line','Line'],['arrow','Arrow'],['rect','Rectangle'],['ellipse','Ellipse / circle'],['triangle','Triangle']].map(([key,label])=>({label,icon:'shape',selected:state.shape===key,fn:()=>{state.shape=key;setTool('shape');toast(label+' tool ready')}})),'DRAW A SHAPE')}
function moreMenu(anchor){showPopup(anchor,[
 {label:'Insert image',icon:'image',fn:()=>$('image-import').click()},
 {label:'Import PDF / DOCX',icon:'file',fn:()=>$('file-import').click()},
 {label:'Paste image / text · Ctrl+V',icon:'image',fn:()=>toast('Copy an image or text, then press Ctrl+V over the page')},
 {label:state.inkSmoothing==='off'?'Ink smoothing: Off':state.inkSmoothing==='smooth'?'Ink smoothing: Smooth':'Ink smoothing: Natural',icon:'settings',selected:state.inkSmoothing!=='off',fn:()=>{const order=['natural','smooth','off'];state.inkSmoothing=order[(order.indexOf(state.inkSmoothing)+1)%order.length];try{localStorage.setItem('freeink-ink-smoothing',state.inkSmoothing)}catch{}toast(state.inkSmoothing==='off'?'Ink smoothing set to Off':state.inkSmoothing==='smooth'?'Ink smoothing set to Smooth':'Ink smoothing set to Natural')}},
 {label:'Duplicate selected items',icon:'copy',fn:duplicateSelection},
 {separator:true},
 {label:'Duplicate current page',icon:'copy',fn:()=>{saveHistory();const index=visiblePage(),page=Runtime.duplicatePage(curPage(index),uid);current().pages.splice(index+1,0,page);refreshDocument();markChanged();toast('Page duplicated')}},
 {label:'Clear current page',icon:'eraser',fn:()=>modal({title:'Clear this page?',desc:'Remove all ink, text, and inserted images on this page?',action:'Clear page',danger:true,onConfirm:()=>{saveHistory();curPage(visiblePage()).items=[];refreshDocument();markChanged()}})},
 {label:'Delete current page',icon:'trash',fn:()=>{if(current().pages.length<=1){toast('Every note needs at least one page');return}saveHistory();current().pages.splice(visiblePage(),1);refreshDocument();markChanged()}},
 {separator:true},{label:'User guide',icon:'book',fn:showManualGuide},{label:'Keyboard shortcuts',icon:'settings',fn:showHelp},
 {label:'About FreeInk',icon:'book',fn:()=>modal({title:'FreeInk · Prototype',desc:'A free, offline-first handwriting notebook inspired by the workflow of Windows inking apps. Your notes are stored in your browser/desktop app on this device. Export a .freeink backup for safekeeping.',action:'Close'})}
 ],'NOTE OPTIONS')}
function showHelp(){modal({title:'Keyboard shortcuts',desc:'Use these while your focus is on the canvas.',content:`<div class="help-grid">${[['P','Pen'],['K','Pencil'],['H','Highlighter'],['E','Eraser'],['Shift + E','Pixel eraser'],['L','Lasso selection'],['S','Shapes'],['T','Text'],['V','Move images / pan'],['Arrows / Shift + arrows','Move selected image'],['Ctrl + A','Select all on page'],['Space (hold)','Pan'],['Ctrl + Z','Undo'],['Ctrl + Y','Redo'],['Ctrl + S','Save'],['Ctrl + Shift + S','Save as .freeink'],['Ctrl + O','Open .freeink file'],['Ctrl + E','Export dialog'],['Ctrl + N','New note'],['Delete','Delete selected'],['Ctrl + D','Duplicate selection']].map(x=>`<span><kbd>${esc(x[0])}</kbd>${esc(t(x[1]))}</span>`).join('')}</div>`,action:'Got it'})}


function showManualGuide(){
 const vi=I?.getLanguage()==='vi';
 const content=vi?`<div class="guide-content">
 <p class="guide-runtime"><b>${appRuntimeInfo}</b></p>
 <h3>1. Bắt đầu</h3><p>Nhấn <b>+</b> để tạo ghi chú, đặt tên và chọn giấy kẻ dòng, trắng, ô vuông, chấm hoặc khuông nhạc. Chọn ghi chú trong thư viện bên trái.</p>
 <h3>2. Viết và chỉnh sửa</h3><p>Dùng chuột, màn hình cảm ứng hoặc bút cảm ứng. Chọn Bút mực, Bút chì, Bút đánh dấu, Tẩy, Khoanh chọn, Hình dạng hay Văn bản trên thanh công cụ. Nhấn ô màu tùy chỉnh rồi kéo bảng màu và thanh sắc màu để đổi màu mực trực tiếp; cũng có thể nhập mã hex.</p>
 <p><b>Nét bút mượt không độ trễ:</b> Sử dụng lớp mực ướt riêng, lọc rung One-Euro theo tốc độ và đường cong spline mượt theo độ dài cung (giữ sắc nét góc nhọn), hỗ trợ áp lực, độ nghiêng và thuôn đầu/cuối tự nhiên. Đổi mức làm mượt (Tự nhiên / Mượt cao / Tắt) tại <b>Tùy chọn ghi chú</b>.</p>
 <p><b>Chế độ tẩy:</b> Nhấn nút Tẩy để chọn Xóa đối tượng hoặc Tẩy từng phần trong cùng một menu. Phím <b>E</b> dùng chế độ đã chọn; <b>Shift+E</b> chọn tẩy từng phần. Tẩy từng phần chỉ xóa vùng đầu tẩy đi qua trên nét viết, hình, chữ và ảnh. Đổi kích thước bằng thanh độ dày. Có thể hoàn tác cả hai chế độ.</p>
 <h3>3. Chèn tài liệu</h3><p>Nhấn <b>Nhập tệp</b> để thêm ảnh, PDF, DOCX hoặc tệp <b>.freeink</b>. Dán ảnh chụp màn hình bằng <kbd>Ctrl/⌘ + V</kbd>. Ảnh tự được chọn trong vùng đang xem: kéo ảnh bằng công cụ Bàn tay (<kbd>V</kbd>), kéo cạnh hoặc góc để đổi kích thước tự do, giữ <kbd>Shift</kbd> để giữ tỉ lệ. Thanh chỉnh ảnh có kích thước, nhân bản, xóa, xếp trước/sau và khôi phục tỉ lệ gốc. Giữ <kbd>Space</kbd> hoặc nút chuột giữa để luôn cuộn trang. PDF và DOCX cần bản desktop có đủ thư viện; nội dung Word có thể mất định dạng phức tạp.</p>
 <h3>4. Lưu và xuất</h3><p>Ghi chú tự động lưu trên <b>thiết bị hiện tại</b>. Nhấn biểu tượng <b>Lưu</b> hoặc <kbd>Ctrl/⌘ + Shift + S</kbd> để lưu thành tệp <b>.freeink</b> và liên kết trực tiếp: sau đó nhấn <kbd>Ctrl/⌘ + S</kbd> sẽ cập nhật ngay tệp .freeink đó. Bạn cũng có thể sao lưu toàn bộ ghi chú cùng lúc tại menu Lưu. Nhấn <b>Xuất tệp</b> (<kbd>Ctrl/⌘ + E</kbd>) để mở hộp thoại xuất <b>PDF vector</b> (chọn trang, bật/tắt nền giấy), <b>ảnh PNG/JPG</b> (1×/2×/3×, nền giấy/trắng/trong suốt, hoặc sao chép thẳng vào bộ nhớ tạm), hay tệp <b>.freeink</b>.</p>
 <h3>5. Trang, phóng to và cập nhật</h3><p>Nhấn <b>Thêm trang</b>, thay mẫu giấy, dùng nút +/− để phóng to. Bản cài đặt EXE Windows có nút Cập nhật từ GitHub Releases; bản MSI được nâng cấp bằng Windows Installer. Bản Mac dùng gói DMG; chức năng tự cập nhật cần ứng dụng đã ký và công chứng.</p>
 <h3>6. Phím tắt</h3><p><kbd>P</kbd> Bút · <kbd>K</kbd> Bút chì · <kbd>H</kbd> Đánh dấu · <kbd>E</kbd> Xóa · <kbd>L</kbd> Khoanh · <kbd>S</kbd> Hình · <kbd>T</kbd> Chữ · <kbd>Space</kbd> Di chuyển · <kbd>Ctrl/⌘ + S</kbd> Lưu · <kbd>Ctrl/⌘ + N</kbd> Tạo mới · <kbd>Ctrl/⌘ + Z</kbd> Hoàn tác · <kbd>Ctrl/⌘ + Y</kbd> Làm lại.</p>
 <p><b>Lưu ý:</b> Hãy sao lưu ghi chú trước khi gỡ cài đặt hoặc xóa dữ liệu ứng dụng. Đây là ứng dụng đang phát triển.</p>
 </div>`:`<div class="guide-content">
 <p class="guide-runtime"><b>${appRuntimeInfo}</b></p>
 <h3>1. Get started</h3><p>Click <b>+</b> to create a notebook, name it, and choose lined, blank, grid, dotted, or music paper. Select saved notebooks from the gallery on the left.</p>
 <h3>2. Draw and edit</h3><p>Write with a mouse, touchscreen, or pen. Choose Pen, Pencil, Highlighter, Eraser, Lasso, Shape, or Text in the toolbar. Open the custom color swatch and drag the color field and hue slider to change ink color live, or enter a hex color.</p>
 <p><b>Zero-lag smooth ink:</b> Uses a dedicated wet-ink overlay, speed-adaptive One-Euro + arc-length spline smoothing (preserving sharp corners), pressure/tilt dynamics, and natural tip tapering. Cycle smoothing (Natural / Smooth / Off) in <b>Note options</b>.</p>
 <p><b>Eraser modes:</b> Click Eraser to choose Object eraser or Pixel eraser in the same menu. <b>E</b> uses the remembered mode; <b>Shift+E</b> selects Pixel eraser. Pixel erasing removes only the area you touch on ink, shapes, text, and images. Adjust its size with the width slider. Both modes support undo.</p>
 <h3>3. Import documents</h3><p>Use <b>Import</b> for images, PDF, DOCX, and <b>.freeink</b> files. Paste screenshots with <kbd>Ctrl/⌘ + V</kbd>. Images appear selected in the visible area: drag with Hand (<kbd>V</kbd>), resize any edge or corner freely, and hold <kbd>Shift</kbd> to keep proportions. Image controls offer exact dimensions, duplication, deletion, layering, fit to view, and original proportions. Hold <kbd>Space</kbd> or the middle mouse button to pan even over images. PDF/DOCX import requires the installed desktop dependencies; complex Word layouts may change.</p>
 <h3>4. Save and export</h3><p>Notes auto-save <b>on this device</b>. Use the <b>Save</b> menu or <kbd>Ctrl/⌘ + Shift + S</kbd> to save as a <b>.freeink</b> file and link it so future <kbd>Ctrl/⌘ + S</kbd> presses write straight back to that file. You can also back up all notebooks at once from the Save menu. Click <b>Export</b> (<kbd>Ctrl/⌘ + E</kbd>) to choose <b>Vector PDF</b> (page range, paper toggle), <b>PNG/JPG images</b> (1×/2×/3×, paper/white/transparent, or Copy image to clipboard), or editable <b>.freeink</b> files.</p>
 <h3>5. Pages, zoom, and updates</h3><p>Click <b>Add page</b>, change paper templates, or use +/− to zoom. The Windows NSIS EXE checks for GitHub updates; MSI upgrades use Windows Installer. On macOS, DMG builds require developer signing and notarization for smooth distribution and self-updating.</p>
 <h3>6. Keyboard shortcuts</h3><p><kbd>P</kbd> Pen · <kbd>K</kbd> Pencil · <kbd>H</kbd> Highlighter · <kbd>E</kbd> Eraser · <kbd>L</kbd> Lasso · <kbd>S</kbd> Shapes · <kbd>T</kbd> Text · <kbd>Space</kbd> Pan · <kbd>Ctrl/⌘ + S</kbd> Save · <kbd>Ctrl/⌘ + N</kbd> New · <kbd>Ctrl/⌘ + Z</kbd> Undo · <kbd>Ctrl/⌘ + Y</kbd> Redo.</p>
 <p><b>Important:</b> Back up notes before uninstalling or clearing application data. FreeInk is still in development.</p>
 </div>`;
 modal({title:vi?'Hướng dẫn sử dụng FreeInk':'FreeInk user guide',desc:vi?'Cơ bản, nhập tệp, sao lưu và phím tắt.':'Writing, importing, backups, and shortcuts.',content,action:'Close',onReady:m=>m.classList.add('guide-dialog')});
}

// File work is serialized and cancellable; CPU-heavy conversion uses a worker.
function updateOperation(label,done,total){
  $('operation-label').textContent=t(label);const progress=$('operation-progress');
  if(Number.isFinite(done)&&total>0){progress.max=total;progress.value=done}else progress.removeAttribute('value');
}
async function runOperation(label,work){
  if(state.closing)return false;
  if(state.operation){toast('Another file operation is already running');return false}
  finishActiveText(true);finishGesture();
  const controller=new AbortController(),previous=document.activeElement;
  const operation={signal:controller.signal,cancel:()=>controller.abort(),update:updateOperation,done:null};
  state.operation=operation;$('operation-status').hidden=false;$('operation-cancel').disabled=false;
  document.querySelector('.app-topbar').inert=true;document.querySelector('.workspace').inert=true;
  updateOperation(label);$('operation-cancel').focus();
  operation.done=(async()=>{
    try{await Runtime.yieldToMain(operation.signal);await work(operation);return true}
    catch(error){if(error.name==='AbortError')toast('Operation cancelled');else{console.error(error);toast(error.message||'File operation failed')}return false}
    finally{
      state.operation=null;$('operation-status').hidden=true;
      document.querySelector('.app-topbar').inert=false;document.querySelector('.workspace').inert=false;
      const target=operation.focusTarget?.()||previous;if(target?.isConnected)target.focus({preventScroll:true});
    }
  })();
  return operation.done;
}
function runFileWorker(kind,payload,operation){
  Runtime.checkAbort(operation.signal);
  const embedded=$('freeink-worker-source'),inline=!!embedded;
  const url=inline?URL.createObjectURL(new Blob([embedded.textContent],{type:'text/javascript'})):new URL('file-worker.js',location.href).href;
  let worker;try{worker=new Worker(url)}catch(error){if(inline)URL.revokeObjectURL(url);throw error}
  return new Promise((resolve,reject)=>{
    let settled=false;
    const complete=(error,result)=>{if(settled)return;settled=true;worker.terminate();if(inline)URL.revokeObjectURL(url);operation.signal.removeEventListener('abort',cancel);error?reject(error):resolve(result)};
    const cancel=()=>complete(Runtime.abortError());
    worker.onerror=event=>complete(Error(event.message||'File worker failed'));
    worker.onmessage=({data})=>{
      if(data.type==='error')complete(Error(data.message));
      else if(data.type==='result')complete(null,data.result);
      else if(data.type==='progress')operation.update(t('Exporting page {current} of {total}…',{current:data.done,total:data.total}),data.done,data.total);
    };
    operation.signal.addEventListener('abort',cancel,{once:true});
    try{worker.postMessage({kind,payload})}catch(error){complete(error)}
  });
}
function downloadBlob(blob,filename){const url=URL.createObjectURL(blob),a=document.createElement('a');a.href=url;a.download=filename;document.body.appendChild(a);a.click();a.remove();setTimeout(()=>URL.revokeObjectURL(url),1500)}
function canvasBlob(canvas,type='image/png',quality){return new Promise((resolve,reject)=>canvas.toBlob(blob=>blob?resolve(blob):reject(Error('Image encoding failed')),type,quality))}
function blobDataUrl(blob){return new Promise((resolve,reject)=>{const reader=new FileReader();reader.onload=()=>resolve(reader.result);reader.onerror=()=>reject(reader.error||Error('Could not read image'));reader.readAsDataURL(blob)})}
const PICKER_TYPES={
  pdf:[{description:'PDF Document',accept:{'application/pdf':['.pdf']}}],
  png:[{description:'PNG Image',accept:{'image/png':['.png']}}],
  jpg:[{description:'JPEG Image',accept:{'image/jpeg':['.jpg','.jpeg']}}],
  freeink:[{description:'FreeInk Notebook',accept:{'application/json':['.freeink']}}]
};
async function saveBytesToDisk({blob,defaultName,format,linkNoteId=null}){
  if(window.freeinkDesktop?.saveFileDialog){
    const bytes=new Uint8Array(await blob.arrayBuffer());
    const result=await window.freeinkDesktop.saveFileDialog({defaultName,format,bytes,linkable:!!linkNoteId});
    if(!result||result.canceled)return {canceled:true};
    if(linkNoteId&&result.fileId){state.fileLinks.set(linkNoteId,{fileId:result.fileId,fileName:result.fileName,dirty:false});showSaved()}
    return result;
  }
  if(typeof window.showSaveFilePicker==='function'){
    try{
      const handle=await window.showSaveFilePicker({suggestedName:defaultName,types:PICKER_TYPES[format]||PICKER_TYPES.freeink});
      const writable=await handle.createWritable();
      try{await writable.write(blob);await writable.close()}catch(error){await writable.abort().catch(()=>{});throw error}
      if(linkNoteId){state.fileLinks.set(linkNoteId,{handle,fileName:handle.name,dirty:false});showSaved()}
      return {canceled:false,fileName:handle.name};
    }catch(error){
      if(error?.name==='AbortError')return {canceled:true};
    }
  }
  downloadBlob(blob,defaultName);
  return {canceled:false,fileName:defaultName,fallback:true};
}
function showExportToast(message,vars,{exportId=null,openable=false}={}){
  const actions=[];
  if(exportId&&window.freeinkDesktop?.revealFile)actions.push({label:'Show in folder',fn:()=>window.freeinkDesktop.revealFile(exportId)});
  if(exportId&&openable&&window.freeinkDesktop?.openExportedFile)actions.push({label:'Open',fn:()=>window.freeinkDesktop.openExportedFile(exportId)});
  toast(message,{vars,actions});
}
async function saveToLinkedFile(noteId=state.currentId){
  const note=state.notes.find(n=>n.id===noteId),link=state.fileLinks.get(noteId);
  if(!note||!link)return false;
  return runOperation('Preparing editable backup…',async operation=>{
    await flushSave();
    const blob=await runFileWorker('note-export',{note,exported:new Date().toISOString()},operation);
    Runtime.checkAbort(operation.signal);
    if(link.fileId&&window.freeinkDesktop?.saveLinkedFile){
      const bytes=new Uint8Array(await blob.arrayBuffer());
      const res=await window.freeinkDesktop.saveLinkedFile({fileId:link.fileId,bytes});
      link.dirty=false;if(res?.fileName)link.fileName=res.fileName;showSaved();
      showExportToast('Saved to {file}',{file:link.fileName},{exportId:res?.exportId||link.fileId});
      return;
    }
    if(link.handle){
      const writable=await link.handle.createWritable();
      try{await writable.write(blob);await writable.close()}catch(error){await writable.abort().catch(()=>{});throw error}
      link.dirty=false;showSaved();
      toast('Saved to {file}',{vars:{file:link.fileName}});
      return;
    }
    state.fileLinks.delete(noteId);showSaved();
  });
}
async function saveAsFreeInk({link=true,filename=null}={}){
  const note=current();if(!note)return false;
  const name=documentName(filename??note.title);
  return runOperation('Preparing editable backup…',async operation=>{
    await flushSave();
    const blob=await runFileWorker('note-export',{note,exported:new Date().toISOString()},operation);
    Runtime.checkAbort(operation.signal);
    const saved=await saveBytesToDisk({blob,defaultName:`${name}.freeink`,format:'freeink',linkNoteId:link?note.id:null});
    if(saved.canceled)return;
    showExportToast('Saved "{file}"',{file:saved.fileName},{exportId:saved.exportId});
  });
}
async function backupAllNotes(filename=null){
  if(!state.notes.length)return false;
  const date=new Date().toISOString().slice(0,10);
  const name=documentName(filename||`FreeInk-Backup-${date}`);
  const count=state.notes.length;
  return runOperation('Preparing full backup…',async operation=>{
    await flushSave();
    const notes=state.notes.map(note=>({...note,pages:Runtime.snapshotPages(note.pages)}));
    const blob=await runFileWorker('backup-export',{notes,exported:new Date().toISOString()},operation);
    Runtime.checkAbort(operation.signal);
    const saved=await saveBytesToDisk({blob,defaultName:`${name}.freeink`,format:'freeink'});
    if(saved.canceled)return;
    showExportToast('Backed up {count} notes',{count},{exportId:saved.exportId});
  });
}
async function openFreeInkFile(){
  if(window.freeinkDesktop?.openFileDialog){
    try{
      const picked=await window.freeinkDesktop.openFileDialog();
      if(!picked||picked.canceled)return;
      await importFile(new File([picked.bytes],picked.name,{type:'application/json'}),{fileId:picked.fileId,fileName:picked.name});
    }catch(error){console.error(error);toast(error.message||'Could not import this file')}
    return;
  }
  $('file-import').click();
}
async function smartSave(){
  if(state.fileLinks.get(state.currentId)){await saveToLinkedFile(state.currentId);return}
  try{await flushSave();toast('Saved in FreeInk · Press Ctrl+Shift+S to save as a .freeink file')}catch{}
}
function saveMenu(anchor){
  const link=state.fileLinks.get(state.currentId);
  const items=[
    {label:link?t('Save to {file}',{file:link.fileName}):'Save now',icon:'save',hint:'Ctrl+S',fn:smartSave},
    {label:link?'Save a copy as…':'Save to .freeink file…',icon:'file',hint:'Ctrl+Shift+S',fn:()=>saveAsFreeInk({link:!link})}
  ];
  if(link&&window.freeinkDesktop?.revealFile)items.push({label:'Show file in folder',icon:'book',fn:()=>window.freeinkDesktop.revealFile(link.fileId)});
  if(link)items.push({label:'Unlink file',icon:'close',fn:()=>{state.fileLinks.delete(state.currentId);showSaved();toast('File unlinked · note remains saved in FreeInk')}});
  items.push({separator:true},
    {label:'Open .freeink file…',icon:'file',hint:'Ctrl+O',fn:openFreeInkFile},
    {label:'Back up all notes…',icon:'export',fn:()=>backupAllNotes()}
  );
  showPopup(anchor,items,'SAVE & BACKUP');
}
function exportPNG(options={}){
  const note=current();if(!note)return;
  const format=options.format==='jpg'?'jpg':'png',mime=format==='jpg'?'image/jpeg':'image/png',ext=format==='jpg'?'jpg':'png';
  const scale=clamp(Number(options.scale)||2,1,3);
  const background=format==='jpg'&&options.background==='transparent'?'white':(options.background||'paper');
  const indices=Array.isArray(options.pageIndices)&&options.pageIndices.length?options.pageIndices:[visiblePage()];
  const name=documentName(options.filename??note.title);
  if(indices.length===1){
    const i=indices[0];
    return runOperation('Exporting PNG…',async operation=>{
      const canvas=await pageToCanvas(note.pages[i],i,scale,operation,background);
      try{
        const blob=await canvasBlob(canvas,mime,format==='jpg'?.94:undefined);
        Runtime.checkAbort(operation.signal);
        const defaultName=note.pages.length>1?`${name} - page ${i+1}.${ext}`:`${name}.${ext}`;
        const saved=await saveBytesToDisk({blob,defaultName,format});
        if(saved.canceled)return;
        showExportToast('Exported "{file}"',{file:saved.fileName},{exportId:saved.exportId,openable:true});
      }finally{canvas.width=canvas.height=1}
    });
  }
  return runOperation('Exporting images…',async operation=>{
    const outputs=[];
    for(let k=0;k<indices.length;k++){
      const i=indices[k];
      operation.update(t('Exporting image {current} of {total}…',{current:k+1,total:indices.length}),k,indices.length);
      const canvas=await pageToCanvas(note.pages[i],i,scale,operation,background);
      try{
        const blob=await canvasBlob(canvas,mime,format==='jpg'?.94:undefined);
        Runtime.checkAbort(operation.signal);
        outputs.push({name:`${name} - page ${i+1}.${ext}`,blob});
      }finally{canvas.width=canvas.height=1}
    }
    if(window.freeinkDesktop?.saveFolderFiles){
      const items=[];for(const out of outputs)items.push({name:out.name,bytes:new Uint8Array(await out.blob.arrayBuffer())});
      const res=await window.freeinkDesktop.saveFolderFiles({items});
      if(!res||res.canceled)return;
      showExportToast('Exported {count} images to "{folder}"',{count:res.count,folder:res.folderName},{exportId:res.exportId});
      return;
    }
    for(const out of outputs){downloadBlob(out.blob,out.name);await Runtime.yieldToMain(operation.signal)}
    toast('Exported {count} images',{vars:{count:outputs.length}});
  });
}
function copyPageImage(options={}){
  const note=current();if(!note)return;
  const i=Number.isInteger(options.index)?options.index:visiblePage();
  const scale=clamp(Number(options.scale)||2,1,3);
  const background=options.background||'paper';
  return runOperation('Copying page image…',async operation=>{
    if(!navigator.clipboard?.write||typeof ClipboardItem==='undefined')throw Error(t('Clipboard image copy is not supported in this browser'));
    const canvas=await pageToCanvas(note.pages[i],i,scale,operation,background);
    try{
      const blob=await canvasBlob(canvas,'image/png');
      Runtime.checkAbort(operation.signal);
      await navigator.clipboard.write([new ClipboardItem({'image/png':blob})]);
      toast('Page copied to clipboard');
    }finally{canvas.width=canvas.height=1}
  });
}
function exportFreeInk(options={}){
  if(options.scope==='all')return backupAllNotes(options.filename);
  return saveAsFreeInk({link:options.link!==false,filename:options.filename});
}
function exportPDF(options={}){
  const note=current();if(!note)return;
  const indices=Array.isArray(options.pageIndices)&&options.pageIndices.length?options.pageIndices:note.pages.map((_,i)=>i);
  const pages=indices.map(i=>note.pages[i]).filter(Boolean);
  const includeBackground=options.includeBackground!==false;
  const name=documentName(options.filename??note.title);
  return runOperation('Exporting vector PDF…',async operation=>{
    const pdf=await runFileWorker('pdf-export',{note,pages,includeBackground},operation);
    Runtime.checkAbort(operation.signal);
    const saved=await saveBytesToDisk({blob:pdf,defaultName:`${name}.pdf`,format:'pdf'});
    if(saved.canceled)return;
    showExportToast('Exported "{file}"',{file:saved.fileName},{exportId:saved.exportId,openable:true});
  });
}
function loadExportPrefs(){
  const defaults={tab:'pdf',pdfScope:'all',pdfBg:true,imgScope:'current',imgFormat:'png',imgScale:2,imgBg:'paper',freeinkScope:'current'};
  try{return {...defaults,...JSON.parse(localStorage.getItem('freeink-export-prefs')||'{}')}}catch{return defaults}
}
function saveExportPrefs(prefs){try{localStorage.setItem('freeink-export-prefs',JSON.stringify(prefs))}catch{}}
function showExportModal(){
  const note=current();if(!note)return;
  hidePopup();
  const total=note.pages.length,pageNum=visiblePage()+1;
  const prefs=loadExportPrefs();
  if(total===1&&prefs.imgScope==='all')prefs.imgScope='current';
  const backdrop=document.createElement('div');backdrop.className='modal-backdrop';
  backdrop.innerHTML=`<div class="modal export-modal" role="dialog" aria-modal="true" aria-label="${esc(t('Export note'))}">
    <h2>${esc(t('Export note'))}</h2>
    <div class="export-subtitle">${esc(note.title)} · ${esc(t(total===1?'{count} page':'{count} pages',{count:total}))}</div>
    <div class="export-tabs" role="tablist">
      <button type="button" class="export-tab" data-tab="pdf" role="tab"><span class="export-tab-head"><svg><use href="#i-file"/></svg>${esc(t('PDF'))}</span><small>${esc(t('Sharp vector ink for sharing & printing'))}</small></button>
      <button type="button" class="export-tab" data-tab="image" role="tab"><span class="export-tab-head"><svg><use href="#i-image"/></svg>${esc(t('Image'))}</span><small>${esc(t('PNG / JPG for slides, docs & chat'))}</small></button>
      <button type="button" class="export-tab" data-tab="freeink" role="tab"><span class="export-tab-head"><svg><use href="#i-save"/></svg>FreeInk</span><small>${esc(t('Editable notebook or full backup'))}</small></button>
    </div>
    <div class="export-field">
      <label class="export-field-label" for="export-filename">${esc(t('File name'))}</label>
      <div class="export-name-row"><input id="export-filename" type="text" maxlength="90" value="${esc(documentName(note.title))}"><span class="export-ext" id="export-ext">.pdf</span></div>
    </div>
    <div id="export-options"></div>
    <div class="export-footer">
      <button type="button" class="export-secondary" id="export-copy" hidden><svg><use href="#i-copy"/></svg>${esc(t('Copy image'))}</button>
      <div class="export-footer-right">
        <button type="button" class="cancel">${esc(t('Cancel'))}</button>
        <button type="button" class="primary confirm" id="export-confirm">${esc(t('Export PDF'))}</button>
      </div>
    </div>
  </div>`;
  document.body.appendChild(backdrop);
  const box=backdrop.querySelector('.modal'),optsEl=box.querySelector('#export-options'),nameInput=box.querySelector('#export-filename'),extEl=box.querySelector('#export-ext'),copyBtn=box.querySelector('#export-copy'),confirmBtn=box.querySelector('#export-confirm');
  let customRange=total>1?`1-${total}`:'1',rangeError='';
  const close=()=>backdrop.remove();
  const updateMeta=()=>{
    const ext=prefs.tab==='pdf'?'.pdf':prefs.tab==='image'?(prefs.imgFormat==='jpg'?'.jpg':'.png'):'.freeink';
    extEl.textContent=ext;
    if(prefs.tab==='freeink'&&prefs.freeinkScope==='all'&&nameInput.value===documentName(note.title)){
      nameInput.value=`FreeInk-Backup-${new Date().toISOString().slice(0,10)}`;
    }else if(!(prefs.tab==='freeink'&&prefs.freeinkScope==='all')&&/^FreeInk-Backup-\d{4}-\d{2}-\d{2}$/.test(nameInput.value)){
      nameInput.value=documentName(note.title);
    }
    copyBtn.hidden=!(prefs.tab==='image'&&prefs.imgScope==='current');
    confirmBtn.textContent=t(prefs.tab==='pdf'?'Export PDF':prefs.tab==='image'?(prefs.imgFormat==='jpg'?'Export JPG':'Export PNG'):(prefs.freeinkScope==='all'?'Save backup':'Save .freeink'));
  };
  const renderOptions=()=>{
    box.querySelectorAll('.export-tab').forEach(btn=>{const active=btn.dataset.tab===prefs.tab;btn.classList.toggle('active',active);btn.setAttribute('aria-selected',String(active))});
    if(prefs.tab==='pdf'){
      optsEl.innerHTML=`
        ${total>1?`<div class="export-field"><span class="export-field-label">${esc(t('Pages'))}</span><div class="export-pills">
          <button type="button" class="export-pill ${prefs.pdfScope==='all'?'active':''}" data-pdf-scope="all">${esc(t('All pages (1–{total})',{total}))}</button>
          <button type="button" class="export-pill ${prefs.pdfScope==='current'?'active':''}" data-pdf-scope="current">${esc(t('Current page ({page})',{page:pageNum}))}</button>
          <button type="button" class="export-pill ${prefs.pdfScope==='custom'?'active':''}" data-pdf-scope="custom">${esc(t('Custom range'))}</button>
        </div>${prefs.pdfScope==='custom'?`<div class="export-range-wrap"><input id="export-range" type="text" value="${esc(customRange)}" placeholder="${esc(t('e.g. 1-3, 5'))}">${rangeError?`<div class="export-error">${esc(rangeError)}</div>`:''}</div>`:''}</div>`:''}
        <div class="export-field"><label class="export-check"><input id="export-pdf-bg" type="checkbox" ${prefs.pdfBg?'checked':''}><span>${esc(t('Include paper lines & background'))}</span></label></div>`;
      optsEl.querySelectorAll('[data-pdf-scope]').forEach(b=>b.onclick=()=>{prefs.pdfScope=b.dataset.pdfScope;rangeError='';renderOptions()});
      optsEl.querySelector('#export-range')?.addEventListener('input',e=>{customRange=e.target.value;if(rangeError){rangeError='';optsEl.querySelector('.export-error')?.remove()}});
      optsEl.querySelector('#export-pdf-bg').onchange=e=>{prefs.pdfBg=e.target.checked};
    }else if(prefs.tab==='image'){
      if(prefs.imgFormat==='jpg'&&prefs.imgBg==='transparent')prefs.imgBg='white';
      optsEl.innerHTML=`
        ${total>1?`<div class="export-field"><span class="export-field-label">${esc(t('Pages'))}</span><div class="export-pills">
          <button type="button" class="export-pill ${prefs.imgScope==='current'?'active':''}" data-img-scope="current">${esc(t('Current page ({page})',{page:pageNum}))}</button>
          <button type="button" class="export-pill ${prefs.imgScope==='all'?'active':''}" data-img-scope="all">${esc(t('All pages ({total} files)',{total}))}</button>
        </div></div>`:''}
        <div class="export-grid">
          <div class="export-field"><span class="export-field-label">${esc(t('Format'))}</span><div class="export-pills">
            <button type="button" class="export-pill ${prefs.imgFormat==='png'?'active':''}" data-img-fmt="png">PNG</button>
            <button type="button" class="export-pill ${prefs.imgFormat==='jpg'?'active':''}" data-img-fmt="jpg">JPEG</button>
          </div></div>
          <div class="export-field"><span class="export-field-label">${esc(t('Resolution'))}</span><div class="export-pills">
            <button type="button" class="export-pill ${prefs.imgScale===1?'active':''}" data-img-scale="1">1×</button>
            <button type="button" class="export-pill ${prefs.imgScale===2?'active':''}" data-img-scale="2">2×</button>
            <button type="button" class="export-pill ${prefs.imgScale===3?'active':''}" data-img-scale="3">3×</button>
          </div></div>
        </div>
        <div class="export-field"><span class="export-field-label">${esc(t('Background'))}</span><div class="export-pills">
          <button type="button" class="export-pill ${prefs.imgBg==='paper'?'active':''}" data-img-bg="paper">${esc(t('Paper style'))}</button>
          <button type="button" class="export-pill ${prefs.imgBg==='white'?'active':''}" data-img-bg="white">${esc(t('White'))}</button>
          <button type="button" class="export-pill ${prefs.imgBg==='transparent'?'active':''}" data-img-bg="transparent" ${prefs.imgFormat==='jpg'?'disabled':''}>${esc(t('Transparent'))}</button>
        </div></div>`;
      optsEl.querySelectorAll('[data-img-scope]').forEach(b=>b.onclick=()=>{prefs.imgScope=b.dataset.imgScope;renderOptions()});
      optsEl.querySelectorAll('[data-img-fmt]').forEach(b=>b.onclick=()=>{prefs.imgFormat=b.dataset.imgFmt;renderOptions()});
      optsEl.querySelectorAll('[data-img-scale]').forEach(b=>b.onclick=()=>{prefs.imgScale=Number(b.dataset.imgScale);renderOptions()});
      optsEl.querySelectorAll('[data-img-bg]').forEach(b=>b.onclick=()=>{prefs.imgBg=b.dataset.imgBg;renderOptions()});
    }else{
      optsEl.innerHTML=`
        <div class="export-field"><span class="export-field-label">${esc(t('Scope'))}</span><div class="export-pills">
          <button type="button" class="export-pill ${prefs.freeinkScope==='current'?'active':''}" data-fi-scope="current">${esc(t('Current note (.freeink)'))}</button>
          <button type="button" class="export-pill ${prefs.freeinkScope==='all'?'active':''}" data-fi-scope="all">${esc(t('All notes backup ({count})',{count:state.notes.length}))}</button>
        </div></div>
        <div class="export-hint">${esc(t('Keeps every stroke, shape, text box, image, and eraser mask fully editable.'))}</div>`;
      optsEl.querySelectorAll('[data-fi-scope]').forEach(b=>b.onclick=()=>{prefs.freeinkScope=b.dataset.fiScope;renderOptions()});
    }
    updateMeta();
  };
  const submit=()=>{
    const filename=nameInput.value.trim()||documentName(note.title);
    saveExportPrefs(prefs);
    if(prefs.tab==='pdf'){
      let pageIndices=note.pages.map((_,i)=>i);
      if(total>1&&prefs.pdfScope==='current')pageIndices=[visiblePage()];
      else if(total>1&&prefs.pdfScope==='custom'){
        try{pageIndices=Runtime.parsePageRange(customRange,total)}
        catch(error){rangeError=error.message;renderOptions();box.querySelector('#export-range')?.focus();return}
      }
      close();exportPDF({filename,pageIndices,includeBackground:prefs.pdfBg});
    }else if(prefs.tab==='image'){
      const pageIndices=total>1&&prefs.imgScope==='all'?note.pages.map((_,i)=>i):[visiblePage()];
      close();exportPNG({filename,pageIndices,format:prefs.imgFormat,scale:prefs.imgScale,background:prefs.imgBg});
    }else{
      close();exportFreeInk({filename,scope:prefs.freeinkScope,link:prefs.freeinkScope==='current'});
    }
  };
  box.querySelectorAll('.export-tab').forEach(btn=>btn.onclick=()=>{prefs.tab=btn.dataset.tab;rangeError='';renderOptions()});
  box.querySelector('.cancel').onclick=close;
  confirmBtn.onclick=submit;
  copyBtn.onclick=()=>{saveExportPrefs(prefs);close();copyPageImage({index:visiblePage(),scale:prefs.imgScale,background:prefs.imgBg})};
  backdrop.addEventListener('click',e=>{if(e.target===backdrop)close()});
  backdrop.addEventListener('keydown',e=>{if(e.key==='Escape')close();if(e.key==='Enter'&&e.target.tagName==='INPUT'){e.preventDefault();submit()}});
  renderOptions();nameInput.focus();nameInput.select();
}
function exportMenu(){showExportModal()}
function insertionView(index){
  const rect=pageShells[index]?.getBoundingClientRect(),view=area.getBoundingClientRect();if(!rect)return {x:0,y:0,w:PAGE_W,h:PAGE_H};
  const x=clamp((Math.max(rect.left,view.left)-rect.left)/state.zoom,0,PAGE_W),y=clamp((Math.max(rect.top,view.top)-rect.top)/state.zoom,0,PAGE_H);
  return {x,y,w:Math.max(1,Math.min(PAGE_W-x,(Math.min(rect.right,view.right)-Math.max(rect.left,view.left))/state.zoom)),h:Math.max(1,Math.min(PAGE_H-y,(Math.min(rect.bottom,view.bottom)-Math.max(rect.top,view.top))/state.zoom))};
}
async function importImage(file,operation,placement){
  const data=await runFileWorker('image-import',{file},operation);Runtime.checkAbort(operation.signal);
  const index=placement.index,page=curPage(index);if(!page)throw Error('Could not find the target page');
  const offset=placement.offset??page.items.filter(item=>item.kind==='image'&&!item.locked).length%5*18;
  const box=Images.placeImage(data,placement.view,{point:placement.point,offset}),item={id:uid(),kind:'image',src:data.src,...box};
  saveHistory();page.items.push(item);setTool('hand');state.selection=[item.id];state.selectionPage=index;redrawSelection();markChanged();
  operation.focusTarget=()=>pageShells[index]?.querySelector('canvas');toast('Image inserted · drag to move, use handles to resize');
}
function importNote(note,{fileId=null,fileName=null}={}){
  if(fileId){
    for(const [noteId,link] of state.fileLinks){
      if(link.fileId===fileId&&state.notes.some(n=>n.id===noteId)){
        switchNote(noteId);
        const existing=state.notes.find(n=>n.id===noteId);
        toast('Switched to open note "{title}"',{vars:{title:existing.title}});
        return;
      }
    }
  }
  const n={...note,id:uid(),title:note.title||'Untitled note',created:Date.now(),modified:Date.now(),pages:note.pages.map(page=>Runtime.duplicatePage(page,uid))};
  state.notes.unshift(n);
  if(fileId)state.fileLinks.set(n.id,{fileId,fileName:fileName||`${documentName(n.title)}.freeink`,dirty:false});
  switchNote(n.id);queueSave(n.id);toast('Editable note imported');
}
function importLibraryBackup(notes){
  const restored=notes.map(note=>({...note,id:uid(),title:note.title||'Untitled note',created:Date.now(),modified:Date.now(),pages:note.pages.map(page=>Runtime.duplicatePage(page,uid))}));
  if(!restored.length)return;
  state.notes.unshift(...restored);
  for(const n of restored)state.dirtyNotes.add(n.id);
  switchNote(restored[0].id);queueSave(restored[0].id);
  toast('Restored {count} notes from backup',{vars:{count:restored.length}});
}
async function importPDF(file,operation){
  let pdfjs,worker='./node_modules/pdfjs-dist/legacy/build/pdf.worker.mjs';
  try{pdfjs=await import('./node_modules/pdfjs-dist/legacy/build/pdf.mjs')}
  catch{
    worker='./node_modules/pdfjs-dist/build/pdf.worker.mjs';
    try{pdfjs=await import('./node_modules/pdfjs-dist/build/pdf.mjs')}catch{throw Error('PDF import requires the desktop setup (npm install)')}
  }
  Runtime.checkAbort(operation.signal);pdfjs.GlobalWorkerOptions.workerSrc=new URL(worker,location.href).href;
  const base=new URL('./node_modules/pdfjs-dist/',location.href).href,bytes=await file.arrayBuffer();Runtime.checkAbort(operation.signal);
  const task=pdfjs.getDocument({data:new Uint8Array(bytes),standardFontDataUrl:base+'standard_fonts/',cMapUrl:base+'cmaps/',cMapPacked:true,wasmUrl:base+'wasm/'});
  let render=null;
  const cancel=()=>{render?.cancel();task.destroy().catch(()=>{})};operation.signal.addEventListener('abort',cancel,{once:true});
  try{
    const pdf=await task.promise,n=newNote(file.name.replace(/\.pdf$/i,''),'blank');n.pages=[];const limit=Math.min(pdf.numPages,50);
    for(let i=1;i<=limit;i++){
      Runtime.checkAbort(operation.signal);operation.update(t('Importing page {current} of {total}…',{current:i,total:limit}),i-1,limit);
      const page=await pdf.getPage(i),canvas=document.createElement('canvas');
      try{
        const native=page.getViewport({scale:1}),fit=Math.min(PAGE_W/native.width,PAGE_H/native.height),viewport=page.getViewport({scale:Math.min(fit*2,3.5)});
        canvas.width=Math.ceil(viewport.width);canvas.height=Math.ceil(viewport.height);
        const ctx=canvas.getContext('2d');ctx.fillStyle='white';ctx.fillRect(0,0,canvas.width,canvas.height);
        render=page.render({canvasContext:ctx,viewport,canvas});await render.promise;render=null;Runtime.checkAbort(operation.signal);
        const src=await blobDataUrl(await canvasBlob(canvas,'image/jpeg',.92));Runtime.checkAbort(operation.signal);
        const pg=newPage('blank');pg.items.push({id:uid(),kind:'image',locked:true,src,x:(PAGE_W-native.width*fit)/2,y:(PAGE_H-native.height*fit)/2,w:native.width*fit,h:native.height*fit});n.pages.push(pg);
      }finally{render=null;page.cleanup();canvas.width=canvas.height=1}
      await Runtime.yieldToMain(operation.signal);
    }
    Runtime.checkAbort(operation.signal);state.notes.unshift(n);switchNote(n.id);queueSave(n.id);
    toast(pdf.numPages>limit?t('Imported the first {count} of {total} PDF pages',{count:limit,total:pdf.numPages}):t('{count} PDF pages ready for annotation',{count:limit}));
  }catch(error){if(operation.signal.aborted)throw Runtime.abortError();throw error}
  finally{operation.signal.removeEventListener('abort',cancel);await task.destroy().catch(()=>{})}
}
// The DOCX bridge uses Mammoth to read Word files as HTML; we extract *only*
// textContent and embedded data images, never insert the converted HTML into our UI.
// This is reflowable import, not pixel-perfect Microsoft Word layout conversion.
async function importDOCX(file,operation){
 if(file.size>25*1024*1024)throw Error('DOCX exceeds the 25 MB prototype import limit');
 if(!location.protocol.startsWith('http'))throw Error('DOCX import needs the installed app or npm browser preview');
 const result=await runFileWorker('docx-import',{file},operation);Runtime.checkAbort(operation.signal);
 const dom=new DOMParser().parseFromString(result.value,'text/html');
 const n=newNote(file.name.replace(/\.docx$/i,''),'blank');n.pages=[];
 let pg=newPage('blank'),y=64;const margin=55,contentW=706,bottom=990;
 const nextPage=()=>{n.pages.push(pg);if(n.pages.length>=200)throw Error('DOCX exceeds the 200-page import limit');pg=newPage('blank');y=64};
 const ctx=document.createElement('canvas').getContext('2d');
 let charCount=0,blockCount=0;
 const addParagraph=async(raw,isHeading=false)=>{
  Runtime.checkAbort(operation.signal);if(++blockCount%12===0){operation.update('Laying out document…');await Runtime.yieldToMain(operation.signal)}
  charCount+=String(raw).length;if(charCount>250000)throw Error('DOCX text exceeds import limit');
  let txt=String(raw).replace(/\s+/g,' ').trim();if(!txt)return;
  // Split text into editor-compatible blocks within page boundaries.
  const size=isHeading?25:19;ctx.font=`${size}px Segoe UI,Arial,sans-serif`;
  const lines=wrapText(ctx,txt,contentW),rowH=size*1.44;
  let segment=[],flush=()=>{if(!segment.length)return;pg.items.push({id:uid(),kind:'text',text:segment.join('\n'),x:margin,y,w:contentW,size,color:'#273449',weight:isHeading?600:400});y+=segment.length*rowH+12;segment=[]};
  for(const line of lines){if(y+(segment.length+1)*rowH>bottom){flush();nextPage()}segment.push(line)}flush();
 };
 const addImage=async(src)=>{
  if(!/^data:image\/(?:png|jpeg|jpg|webp|gif);base64,/i.test(src))return;
  const image=await runFileWorker('image-import',{src},operation);src=image.src;
  const sc=Math.min(1,contentW/image.w,600/image.h),w=image.w*sc,h=image.h*sc;
  if(y+h>bottom)nextPage();pg.items.push({id:uid(),kind:'image',src,x:margin,y,w,h});y+=h+16;
 };
 // Walk the sanitized DOM's text and embedded images in reading order.
 async function walk(node){
  Runtime.checkAbort(operation.signal);
  if(node.nodeType!==1)return;
  const tag=node.tagName.toLowerCase();
  if(tag==='img'){await addImage(node.getAttribute('src')||'');return}
  if(['p','h1','h2','h3','li','blockquote','pre'].includes(tag)){
   const ownText=[...node.childNodes].filter(n=>n.nodeType===3||n.nodeType===1&&n.tagName?.toLowerCase()!=='img').map(n=>n.textContent).join(' ');
   await addParagraph(ownText,/^h[123]$/.test(tag));for(const im of node.querySelectorAll('img'))await addImage(im.getAttribute('src')||'');return;
  }
  if(tag==='table'){for(const tr of node.querySelectorAll('tr'))await addParagraph([...tr.querySelectorAll('td,th')].map(c=>c.textContent.trim()).join('  |  '));return}
  for(const child of node.children)await walk(child);
 }
 await walk(dom.body);n.pages.push(pg);if(!n.pages.length)n.pages.push(newPage('blank'));
 Runtime.checkAbort(operation.signal);state.notes.unshift(n);switchNote(n.id);queueSave(n.id);toast(`DOCX imported: ${n.pages.length} editable page${n.pages.length===1?'':'s'}`);
}
async function importFile(file,placement=null){
  if(!file)return false;
  const index=placement?.index??visiblePage(),target={...placement,index,view:insertionView(index)};
  return runOperation('Importing file…',async operation=>{
    if(file.size>75*1024*1024)throw Error('File too large (75 MB limit)');
    if(file.type.startsWith('image/')||/\.(png|jpe?g|webp|gif)$/i.test(file.name))await importImage(file,operation,target);
    else if(file.type==='application/pdf'||/\.pdf$/i.test(file.name))await importPDF(file,operation);
    else if(/\.docx$/i.test(file.name))await importDOCX(file,operation);
    else if(/\.(json|freeink)$/i.test(file.name)){const imported=await runFileWorker('note-import',{file},operation);Runtime.checkAbort(operation.signal);if(imported?.kind==='library-backup')importLibraryBackup(imported.notes);else importNote(imported,{fileId:placement?.fileId||null,fileName:placement?.fileName||file.name})}
    else throw Error('Supported: PDF, DOCX, PNG, JPG, WebP, .freeink');
  });
}
function insertPastedText(input){
 const text=String(input).slice(0,18000).trim();if(!text)return;finishActiveText(true);finishGesture();
 const index=visiblePage(),view=insertionView(index),w=Math.min(690,Math.max(120,view.w*.85));
 const item={id:uid(),kind:'text',text,x:clamp(view.x+(view.w-w)/2,0,PAGE_W-w),y:0,w,size:22,color:state.color};
 item.y=clamp(view.y+24,0,Math.max(0,PAGE_H-textLayout(item).h));
 saveHistory();curPage(index).items.push(item);setTool('lasso');state.selection=[item.id];state.selectionPage=index;
 redrawSelection();markChanged();focusSelectedPage();toast('Text pasted · drag to move or double-click to edit');
}
async function pasteIntoCanvas(e){
 if(state.closing||state.operation){e.preventDefault();return}
 const target=e.target;
 if(target.closest?.('input,textarea,[contenteditable="true"],.modal'))return;
 const clip=e.clipboardData;if(!clip)return;
 const file=[...clip.files].find(f=>f.type.startsWith('image/')||/\.(pdf|docx|png|jpg|jpeg|webp)$/i.test(f.name));
 const imageItem=[...clip.items].find(i=>i.kind==='file'&&i.type.startsWith('image/'));
 if(file||imageItem){e.preventDefault();await importFile(file||imageItem.getAsFile());return}
 const txt=clip.getData('text/plain');if(txt){e.preventDefault();insertPastedText(txt)}
}

// Native updater is outside the editor. Standalone HTML cannot update itself.
let latestUpdateStatus='idle';
function connectUpdater(){
 const button=$('update-btn'),label=$('update-label');
 const setStatus=(value,message)=>{
  latestUpdateStatus=value;button.dataset.status=value;button.title=t(message||'Check for updates');
  label.textContent=t(value==='available'?'Download update':value==='downloaded'?'Restart to update':value==='downloading'?'Downloading…':value==='checking'?'Checking…':value==='msi'?'MSI updates':value==='mac-unsigned'?'Mac updates':'Updates');
  if(['available','downloaded','error'].includes(value)&&message)toast(message);
 };
 const infoEl=$('app-runtime-info');
 if(infoEl&&typeof appRuntimeInfo==='string')infoEl.textContent=appRuntimeInfo;
 if(window.freeinkDesktop?.version){
  window.freeinkDesktop.version().then(info=>{
   if(!info?.version)return;
   appRuntimeInfo=`FreeInk v${info.version} (Electron)`;
   const el=$('app-runtime-info');if(el)el.textContent=appRuntimeInfo;
  }).catch(()=>{});
 }
 if(!window.freeinkDesktop){button.onclick=()=>toast('Automatic updates require the installed Windows NSIS version');return}
 window.freeinkDesktop.onUpdateStatus(detail=>setStatus(detail.status,detail.message));
 window.freeinkDesktop.updates('status').then(detail=>setStatus(detail.status,detail.message)).catch(console.warn);
 button.onclick=async()=>{
  if(['downloading','checking','installing'].includes(latestUpdateStatus))return;
  const action=latestUpdateStatus==='available'?'download':latestUpdateStatus==='downloaded'?'install':'check';
  try{if(action==='install')await flushSave();const r=await window.freeinkDesktop.updates(action);if(r?.message){setStatus(r.status,r.message);if(!['available','downloaded','error'].includes(r.status))toast(r.message)}}
  catch(e){toast('Could not update: '+e.message)}
 };
}

function addEvents(){
 $('language-select').value=I?.getLanguage()||'en';
 $('language-select').addEventListener('change',e=>I?.setLanguage(e.target.value));
 $('guide-btn').onclick=showManualGuide;
 document.addEventListener('freeink:language',()=>{I.apply();renderGallery();updateHeader();showSaved(state.saveError?'Save failed':state.saving?'Saving…':'Saved');syncWidth();updateToolButtons();updatePalette();const status=latestUpdateStatus;const labels={idle:'Updates',checking:'Checking…',available:'Download update',downloading:'Downloading…',downloaded:'Restart to update',msi:'MSI updates'};$('update-label').textContent=t(labels[status]||'Updates');});
 $('gallery-toggle').onclick=()=>toggleSidebar();$('sidebar-close').onclick=()=>toggleSidebar(false);$('sidebar-backdrop').onclick=()=>toggleSidebar(false);
 $('new-note').onclick=$('sidebar-new').onclick=showNewNoteModal;
 $('save-note').onclick=e=>saveMenu(e.currentTarget);$('undo').onclick=undo;$('redo').onclick=redo;
 $('saved-indicator').onclick=()=>{if(state.saveError)flushSave().catch(()=>{});else if(state.fileLinks.get(state.currentId)?.dirty)smartSave()};
 $('note-search').addEventListener('input',renderGallery);
 $('note-title').addEventListener('change',e=>{const value=e.target.value.trim()||'Untitled note';if(value!==current().title){saveHistory();current().title=value;markChanged();renderGallery();updateHeader()}});
 $('template-btn').onclick=e=>templateMenu(e.currentTarget);
 $('export-btn').onclick=()=>showExportModal();
 $('options-btn').onclick=e=>moreMenu(e.currentTarget);
 $('import-btn').onclick=()=>$('file-import').click();
 $('file-import').onchange=e=>{importFile(e.target.files[0]);e.target.value=''};$('image-import').onchange=e=>{importFile(e.target.files[0]);e.target.value=''};
 document.querySelectorAll('.tool-button[data-tool]').forEach(b=>b.addEventListener('click',()=>{if(b.id==='eraser-tool'){const open=state.popup?.id==='eraser-menu';setTool(state.eraserMode);if(open)hidePopup(true);else eraserMenu(b)}else if(b.dataset.tool==='shape'&&state.tool==='shape')shapeMenu(b);else setTool(b.dataset.tool)}));
 $('ruler-toggle').onclick=()=>{state.ruler=!state.ruler;document.querySelectorAll('.sheet').forEach(el=>el.classList.toggle('show-ruler',state.ruler));updateToolButtons();toast(state.ruler?'Ruler displayed (visual guide)':'Ruler hidden')};
 $('stroke-width').oninput=e=>setWidth(e.target.value);
 $('custom-color').onclick=e=>colorMenu(e.currentTarget);
 $('image-duplicate').onclick=duplicateSelection;$('image-delete').onclick=deleteSelection;$('image-options').onclick=e=>imageOptions(e.currentTarget);
 for(const [id,key] of [['image-width','w'],['image-height','h']]){
  const input=$(id);input.addEventListener('input',()=>input.dataset.dirty='true');input.addEventListener('change',()=>{if(!input.dataset.dirty)return;delete input.dataset.dirty;const selected=selectedImage();if(!selected)return;const value=Number(input.value);if(input.value.trim()&&Number.isFinite(value)){const box={x:selected.item.x,y:selected.item.y,w:selected.item.w,h:selected.item.h};box[key]=clamp(value,1,key==='w'?PAGE_W-box.x:PAGE_H-box.y);changeImageBox(box)}input.value=String(Math.round(selectedImage().item[key]*10)/10)});
  input.addEventListener('keydown',event=>{if(event.key==='Enter'){event.preventDefault();input.blur();focusSelectedPage()}else if(event.key==='Escape'){event.preventDefault();event.stopPropagation();const selected=selectedImage();if(selected)input.value=String(selected.item[key]);delete input.dataset.dirty;input.blur();focusSelectedPage()}});
 }
 $('add-page').onclick=()=>addPage(true);
 $('zoom-in').onclick=()=>setZoom(state.zoom+.1);$('zoom-out').onclick=()=>setZoom(state.zoom-.1);$('zoom-fit').onclick=fitZoom;
 area.addEventListener('scroll',scheduleViewport,{passive:true});
 window.addEventListener('resize',()=>{hidePopup();scheduleViewport()});
 document.addEventListener('pointerdown',event=>{state.nudgeKey=null;outsidePopup(event)});
 $('operation-cancel').onclick=()=>state.operation?.cancel();
 document.addEventListener('paste',pasteIntoCanvas);
 area.addEventListener('dragover',e=>{if(e.dataTransfer.types.includes('Files'))e.preventDefault()});area.addEventListener('drop',async e=>{
  const files=[...e.dataTransfer.files];if(!files.length)return;e.preventDefault();if(state.operation)return;
  const shell=e.target.closest('.page-shell'),index=shell?Number(shell.dataset.page):visiblePage(),rect=pageShells[index]?.getBoundingClientRect();
  const point=rect?{x:clamp((e.clientX-rect.left)/state.zoom,0,PAGE_W),y:clamp((e.clientY-rect.top)/state.zoom,0,PAGE_H)}:null;
  for(let i=0;i<files.length;i++)if(!await importFile(files[i],{index,point,offset:i*18}))break;
 });
 area.addEventListener('pointerdown',event=>{
  if(state.closing||state.operation||state.gesture||event.isPrimary===false||event.target.closest('button,input,textarea,canvas,.image-selection,[contenteditable="true"]'))return;
  if(!(state.tool==='hand'||state.spacePan||event.button===1)||event.pointerType==='mouse'&&event.button!==0&&event.button!==1)return;
  event.preventDefault();area.setPointerCapture(event.pointerId);const g={mode:'pan',viewport:true,index:visiblePage(),pointerId:event.pointerId,x:event.clientX,y:event.clientY,left:area.scrollLeft,top:area.scrollTop};
  g.finish=()=>{if(state.gesture!==g)return;state.gesture=null;area.style.cursor='';if(area.hasPointerCapture(g.pointerId))area.releasePointerCapture(g.pointerId)};state.gesture=g;area.style.cursor='grabbing';
  if(!state.spacePan&&event.button!==1){state.selection=[];redrawSelection()}
 });
 area.addEventListener('pointermove',event=>{const g=state.gesture;if(g?.viewport&&g.pointerId===event.pointerId){area.scrollLeft=g.left-(event.clientX-g.x);area.scrollTop=g.top-(event.clientY-g.y)}});
 for(const type of ['pointerup','pointercancel','lostpointercapture'])area.addEventListener(type,event=>{const g=state.gesture;if(g?.viewport&&g.pointerId===event.pointerId)g.finish()});
 document.addEventListener('keydown',e=>{if(state.closing){e.preventDefault();return}if(state.operation){if(e.key==='Escape'){e.preventDefault();state.operation.cancel()}else if(e.ctrlKey||e.metaKey)e.preventDefault();return}const editing=['INPUT','TEXTAREA'].includes(document.activeElement?.tagName)||document.activeElement?.isContentEditable;
  if(e.key==='Escape'){if(state.popup){hidePopup(true);return}finishGesture();if(state.selection.length){state.selection=[];redrawSelection();focusSelectedPage()}return}
  if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='s'){e.preventDefault();if(e.shiftKey)saveAsFreeInk();else smartSave();return}
  if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='o'){e.preventDefault();openFreeInkFile();return}
  if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='e'&&!editing){e.preventDefault();if(!document.querySelector('.modal-backdrop'))showExportModal();return}
  if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='n'){e.preventDefault();if(!document.querySelector('.modal-backdrop'))showNewNoteModal();return}
  if(editing||document.querySelector('.modal-backdrop'))return;
  if(!e.key.startsWith('Arrow'))state.nudgeKey=null;
  const canvasFocus=document.activeElement?.tagName==='CANVAS';
  if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='a'&&canvasFocus){e.preventDefault();const index=Number(document.activeElement.closest('.page-shell').dataset.page);setTool('lasso');state.selection=curPage(index).items.filter(item=>!item.locked).map(item=>item.id);state.selectionPage=index;redrawSelection();return}
  if(e.key==='?' && !e.ctrlKey && !e.metaKey){e.preventDefault();showManualGuide();return}
  if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='z'){e.preventDefault();if(e.shiftKey)redo();else undo();return}
  if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='y'){e.preventDefault();redo();return}
  if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='d'){e.preventDefault();duplicateSelection();return}
  if((e.key==='Delete'||e.key==='Backspace')&&state.selection.length){e.preventDefault();deleteSelection();return}
  if(e.key.startsWith('Arrow')&&canvasFocus&&!e.altKey&&!e.ctrlKey&&!e.metaKey){const selected=selectedImage();if(selected){
    e.preventDefault();const step=e.shiftKey?10:1,dx=e.key==='ArrowLeft'?-step:e.key==='ArrowRight'?step:0,dy=e.key==='ArrowUp'?-step:e.key==='ArrowDown'?step:0,previous=state.nudgeKey;
    changeImageBox(Images.moveBox(selected.item,dx,dy),!e.repeat||previous?.id!==selected.item.id||previous.key!==e.key);state.nudgeKey={id:selected.item.id,key:e.key};return;
  }}
  if(e.code==='Space'&&!e.repeat){e.preventDefault();state.spacePan=true;area.classList.add('direct-pan');document.querySelectorAll('.sheet canvas').forEach(canvas=>canvas.style.cursor='');document.querySelectorAll('.sheet').forEach(s=>s.dataset.tool='hand');return}
  const shortcuts={p:'pen',k:'pencil',h:'highlighter',e:state.eraserMode,l:'lasso',s:'shape',t:'text',v:'hand'};if(!e.ctrlKey&&!e.metaKey&&shortcuts[e.key.toLowerCase()]){hidePopup();setTool(e.shiftKey&&e.key.toLowerCase()==='e'?'pixel-eraser':shortcuts[e.key.toLowerCase()])}
 });
 document.addEventListener('keyup',e=>{if(e.key.startsWith('Arrow'))state.nudgeKey=null;if(e.code==='Space'){state.spacePan=false;updateToolButtons()}});
 window.addEventListener('blur',()=>{state.nudgeKey=null;state.spacePan=false;finishGesture();updateToolButtons()});
 window.addEventListener('beforeunload',e=>{finishActiveText(true);finishGesture();if(state.savedRevision<state.revision){e.preventDefault();e.returnValue='';persist().catch(()=>{})}});
}
let drainingDocuments=false,documentsPending=false;
async function drainNativeDocuments(){
 const desktop=window.freeinkDesktop;if(!desktop)return;if(drainingDocuments){documentsPending=true;return}
 drainingDocuments=true;documentsPending=false;
 try{while(!state.closing){if(state.operation)await state.operation.done;const file=await desktop.nextDocument();if(!file)break;if(file.error){toast(file.error);continue}await importFile(new File([file.bytes],file.name,{type:'application/json'}),{fileId:file.fileId||null,fileName:file.name})}}
 catch(error){console.error(error);toast(error.message)}finally{drainingDocuments=false;if(documentsPending&&!state.closing)queueMicrotask(drainNativeDocuments)}
}
function connectDesktop(){
 const desktop=window.freeinkDesktop;if(!desktop)return;
 desktop.onOpenDocument(drainNativeDocuments);
 desktop.onPrepareClose(async requestId=>{
   state.closing=true;document.querySelector('.app-topbar').inert=true;document.querySelector('.workspace').inert=true;
   try{if(state.operation){state.operation.cancel();await state.operation.done}document.querySelector('.app-topbar').inert=true;document.querySelector('.workspace').inert=true;await flushSave();desktop.closeResult({requestId,saved:true})}
   catch(error){state.closing=false;document.querySelector('.app-topbar').inert=false;document.querySelector('.workspace').inert=false;desktop.closeResult({requestId,saved:false,error:error.message});drainNativeDocuments()}
 });
 desktop.ready().then(drainNativeDocuments).catch(console.error);
}
async function main(){
 I?.apply();document.querySelector('.app-topbar').inert=true;document.querySelector('.workspace').inert=true;
 const saved=await getSaved();
 if(saved?.notes?.length){state.notes=migrateLibrary(saved).notes;state.currentId=state.notes.some(n=>n.id===saved.currentId)?saved.currentId:state.notes[0].id}
 else{state.notes=[initialNote(),newNote('Quick notes','graph')];state.currentId=state.notes[0].id;queueSave()}
 addEvents();connectUpdater();updatePalette();syncWidth();toggleSidebar(false);refreshDocument();renderGallery();setUndoButtons();updateHeader();
 document.querySelector('.app-topbar').inert=false;document.querySelector('.workspace').inert=false;connectDesktop();
 // Functional diagnostics, intentionally limited to a single read-only object.
 Object.defineProperty(window,'__freeinkDebug',{value:Object.freeze({getState:()=>({noteCount:state.notes.length,title:current()?.title,pageCount:current()?.pages.length,items:current()?.pages.map(p=>p.items.length),tool:state.tool,zoom:state.zoom}),exportPDF}),configurable:false});
}
main().catch(e=>{console.error(e);showSaved('Could not load notes');modal({title:'Could not load notes',desc:'Your saved notes could not be read. Restart FreeInk to try again. No saved data has been replaced.',action:'Retry',onConfirm:()=>location.reload()})});
})();

