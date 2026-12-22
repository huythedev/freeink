/* Reads the saved notes, one at a time, for bridge.js. It never writes to the database. */
'use strict';
(function(){
  let read=null,ids=[];
  function openDatabase(){
    return new Promise((resolve,reject)=>{
      const request=indexedDB.open('freeink-notebooks',1);
      request.onupgradeneeded=()=>request.result.createObjectStore('app');
      request.onsuccess=()=>resolve(request.result);request.onerror=()=>reject(request.error);
    });
  }
  const reader=db=>key=>new Promise((resolve,reject)=>{
    const request=db.transaction('app').objectStore('app').get(key);
    request.onsuccess=()=>resolve(request.result);request.onerror=()=>reject(request.error);
  });
  const time=value=>Math.round(Number(value))||0;
  window.FreeInkBridge={
    async list(){
      let lang='en';try{lang=localStorage.getItem('freeink-ui-language')==='vi'?'vi':'en'}catch{}
      if(lang==='vi'){
        document.getElementById('title').textContent='Đang chuyển ghi chú sang FreeInk mới…';
        document.getElementById('text').textContent='Việc này chỉ làm một lần. Ghi chú cũ vẫn được giữ nguyên.';
      }
      const saved=reader(await openDatabase());
      const index=await saved('library-index');
      if(index?.schemaVersion===3&&Array.isArray(index.noteIds)){
        ids=index.noteIds;read=id=>saved('note:'+id);
        return {count:ids.length,current:index.currentId??null,lang};
      }
      // Older versions kept everything in one record, or in localStorage when the database failed.
      const old=await saved('library')||JSON.parse(localStorage.getItem('freeink-backup')||'null');
      const notes=(old?.notes||[]).filter(note=>note&&Array.isArray(note.pages));
      ids=notes.map((_,i)=>i);read=async i=>notes[i];
      return {count:ids.length,current:old?.currentId??null,lang};
    },
    async note(i){
      const bar=document.getElementById('progress');bar.max=ids.length;bar.value=i+1;
      const note=await read(ids[i]);
      if(!note||!Array.isArray(note.pages))return {id:String(ids[i]),title:'?',error:'The saved note is missing'};
      const pages=note.pages.map(page=>({...page,template:page.template||'ruled',items:Array.isArray(page.items)?page.items:[]}));
      const title=String(note.title||'Untitled note');
      return {id:String(note.id??ids[i]),title,created:time(note.created),modified:time(note.modified),
        json:JSON.stringify({app:'FreeInk',version:2,note:{...note,title,pages}})};
    }
  };
})();
