'use strict';
const path=require('node:path');
const fs=require('node:fs/promises');
const crypto=require('node:crypto');
const MAX_BYTES=75*1024*1024;
const MAX_REGISTRY_ENTRIES=128;

function sanitizeFileName(name,fallback='FreeInk Note'){
  const base=path.basename(String(name||'')).replace(/[\\/:*?"<>|\x00-\x1f]/g,'_').replace(/^\.+/, '').trim().slice(0,120);
  return base||fallback;
}
function toBytes(input){
  if(input instanceof Uint8Array)return input;
  if(ArrayBuffer.isView(input))return new Uint8Array(input.buffer,input.byteOffset,input.byteLength);
  if(input instanceof ArrayBuffer)return new Uint8Array(input);
  throw Error('Invalid binary file payload');
}
async function readBoundedFile(file,io=fs){
  let handle;
  try{
    handle=await io.open(file,'r');const stat=await handle.stat();
    if(!stat.isFile()||stat.size>MAX_BYTES)throw Error('FreeInk files must be smaller than 75 MB');
    const bytes=new Uint8Array(stat.size);let offset=0;
    while(offset<bytes.length){const result=await handle.read(bytes,offset,bytes.length-offset,offset);if(!result.bytesRead)throw Error('File changed while opening');offset+=result.bytesRead}
    return {name:path.basename(file),bytes};
  }finally{try{await handle?.close()}catch{}}
}
function createFileRegistry({io=fs}={}){
  const byId=new Map(),byPath=new Map();
  const evict=()=>{
    if(byId.size<=MAX_REGISTRY_ENTRIES)return;
    for(const [id,entry] of byId){if(!entry.linkable){byId.delete(id);byPath.delete(entry.path);return}}
    const first=byId.entries().next().value;if(first){byId.delete(first[0]);byPath.delete(first[1].path)}
  };
  return {
    register(filePath,{linkable=false,format=''}={}){
      const resolved=path.resolve(String(filePath));
      const existingId=byPath.get(resolved);
      if(existingId){
        const entry=byId.get(existingId);
        if(linkable)entry.linkable=true;
        if(format)entry.format=format;
        return existingId;
      }
      const id=typeof crypto.randomUUID==='function'?crypto.randomUUID():`f-${Date.now()}-${Math.random().toString(36).slice(2)}`;
      byId.set(id,{path:resolved,name:path.basename(resolved),linkable:!!linkable,format});
      byPath.set(resolved,id);
      evict();
      return id;
    },
    get(id){
      if(typeof id!=='string'||!byId.has(id))return null;
      return {...byId.get(id)};
    },
    async readFreeInk(filePath){
      return readBoundedFile(path.resolve(String(filePath)),io);
    },
    async writeAtomic(filePath,rawBytes){
      const resolved=path.resolve(String(filePath));
      const bytes=toBytes(rawBytes);
      if(bytes.byteLength>MAX_BYTES)throw Error('File exceeds the 75 MB save limit');
      const tmp=`${resolved}.freeink-${Date.now()}-${Math.random().toString(36).slice(2,8)}.tmp`;
      try{
        await io.writeFile(tmp,bytes);
        try{await io.rename(tmp,resolved)}
        catch(err){
          if(err&&(err.code==='EXDEV'||err.code==='EPERM'||err.code==='EACCES')){
            await io.writeFile(resolved,bytes);
            try{await io.unlink(tmp)}catch{}
          }else throw err;
        }
      }catch(error){
        try{await io.unlink(tmp)}catch{}
        throw error;
      }
      return {name:path.basename(resolved),bytesWritten:bytes.byteLength};
    },
    get size(){return byId.size}
  };
}
// Only OS launch arguments enter this queue. The renderer cannot supply paths.
function createDocumentQueue({notify=()=>{},io=fs,registry=null}={}){
  const pending=[];
  return {
    enqueue(args,cwd=process.cwd()){
      for(const arg of args){
        if(typeof arg!=='string'||arg.startsWith('-')||path.extname(arg).toLowerCase()!=='.freeink')continue;
        const file=path.resolve(cwd,arg);
        if(pending.length<32&&!pending.includes(file))pending.push(file);
      }
      if(pending.length)notify();
    },
    async next(){
      const file=pending.shift();if(!file)return null;
      try{
        const opened=await readBoundedFile(file,io);
        const fileId=registry?registry.register(file,{linkable:true,format:'freeink'}):undefined;
        return fileId?{fileId,...opened}:opened;
      }catch(error){return {error:`Could not open ${path.basename(file)}: ${error.message}`}}
    },
    get length(){return pending.length}
  };
}
module.exports={createDocumentQueue,createFileRegistry,sanitizeFileName,MAX_BYTES};
