'use strict';
// Windows runs the real thing in scripts/test-update.mjs.
if(process.platform==='win32')process.exit(0);
const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {createBridge}=require('../bridge');
(async()=>{
 const dir=fs.mkdtempSync(path.join(os.tmpdir(),'freeink bridge ê-'));
 try{
  const bundled=path.join(dir,'app','FreeInk'),home=path.join(dir,'home'),userData=path.join(dir,'data');
  fs.mkdirSync(path.dirname(bundled));fs.mkdirSync(userData);
  // A stand-in for the native app: `code` runs with the folder or file in $1.
  const native=code=>{fs.rmSync(home,{recursive:true,force:true});fs.writeFileSync(bundled,'#!/bin/sh\n'+code+'\n',{mode:0o755})};
  const make=(version='1.1.0')=>createBridge({bundled,home,userData,version});
  const notes=[{id:'a',title:'Một',created:1,modified:2,json:'{"note":"ễ"}'},{id:'b',title:'gone',error:'The saved note is missing'},{id:'c',title:'Ba',created:3,modified:4,json:'{}'}];
  const page=async code=>code.includes('list')?{count:3,current:'c',lang:'vi'}:notes[Number(code.match(/\d+/)[0])];

  assert.equal(make().shouldMove,false,'a build without the native app stays the old editor');
  native('echo \'{"moved":2,"failed":["x: bad"],"error":null}\' > "$1/result.json"; sleep 1');
  let bridge=make();assert(bridge.shouldMove&&!bridge.moved);
  assert.deepEqual(await bridge.move(page,8000),{moved:2,failed:['gone: The saved note is missing','x: bad'],lang:'vi'});
  const library=JSON.parse(fs.readFileSync(path.join(bridge.folder,'library.json')));
  assert.deepEqual(library,{current:'c',lang:'vi',notes:[{id:'a',title:'Một',created:1,modified:2,file:'00001.freeink'},{id:'c',title:'Ba',created:3,modified:4,file:'00003.freeink'}]});
  assert.equal(fs.readFileSync(path.join(bridge.folder,'00001.freeink'),'utf8'),notes[0].json);
  bridge.finish();bridge=make();assert(bridge.moved&&!bridge.shouldMove);

  // An updated native app is not replaced by the older bundled one.
  fs.writeFileSync(path.join(home,'FreeInk'),`#!/bin/sh\necho "$1" > "${dir}/opened"\n`);
  assert.equal(await bridge.start(['/x y.freeink'],3000),true);
  assert.equal(fs.readFileSync(path.join(dir,'opened'),'utf8'),'/x y.freeink\n');
  native('sleep 2');assert.equal(await bridge.start([],300),true,'still running means that it works');
  native('exit 3');assert.equal(await bridge.start([],3000),false);

  // Failures leave the old editor in charge until the next version.
  fs.rmSync(path.join(userData,'native-app.json'));
  await assert.rejects(make().move(page,8000),/stopped \(3\)/);
  native('echo \'{"moved":0,"failed":[],"error":"disk full"}\' > "$1/result.json"');await assert.rejects(make().move(page,8000),/disk full/);
  native('sleep 5');await assert.rejects(make().move(page,600),/did not answer/);
  make().giveUp();assert.equal(make().shouldMove,false);assert.equal(make('1.1.1').shouldMove,true);
  console.log('Bridge: notes are copied and checked, the native app is confirmed, and every failure keeps the old editor.');
 }finally{fs.rmSync(dir,{recursive:true,force:true})}
})().catch(error=>{console.error(error);process.exitCode=1});
