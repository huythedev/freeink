const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const os=require('node:os');
const {createVectorPdf}=require('../vector-pdf.js');
(async()=>{
  const one=[{template:'ruled',items:[
    {kind:'stroke',tool:'pen',color:'#1260a5',width:3,points:[{x:50,y:130,p:.5},{x:80,y:100,p:.5},{x:120,y:140,p:.5},{x:145,y:90,p:.5}]},
    {kind:'shape',shape:'ellipse',color:'#ed4455',width:3,x:150,y:180,x2:450,y2:320},
    {kind:'text',x:80,y:380,w:600,size:22,color:'#1b2c3d',text:'VECTOR PDF CHECK'}
  ]},{template:'graph',items:[{kind:'stroke',tool:'highlighter',color:'#fbbc28',width:8,points:[{x:100,y:200},{x:200,y:290}]}]}];
  const out=await createVectorPdf(one);const buf=Buffer.from(await out.arrayBuffer());
  const text=buf.toString('latin1');
  assert.equal(buf.slice(0,8).toString(),'%PDF-1.4');assert.match(text,/BT \/F1 22 Tf/);
  assert.match(text,/ c\n/);assert.equal((text.match(/\/Type \/Page /g)||[]).length,2);
  assert.match(text,/72 0 m 72 1056 l S/,'ruled margin must match canvas x=72');
  const hlPdf=await createVectorPdf([{template:'ruled',items:[{kind:'stroke',inkVersion:2,tool:'highlighter',color:'#fbbc28',width:8,points:[{x:100,y:200,p:.5},{x:150,y:220,p:.5},{x:220,y:210,p:.5}]}]}]);
  const hlText=Buffer.from(await hlPdf.arrayBuffer()).toString('latin1');
  assert.match(hlText,/\/BM \/Multiply/,'highlighter PDF must declare Multiply blend mode');
  assert.match(hlText,/\/GS28M gs/,'highlighter on light paper must use multiply ExtGState');
  const noBg=await createVectorPdf(one,{includeBackground:false});
  const noBgText=Buffer.from(await noBg.arrayBuffer()).toString('latin1');
  assert(!noBgText.includes('72 0 m 72 1056 l S'),'includeBackground:false must omit ruled paper lines');
  const outPath=path.join(os.tmpdir(),'freeink-vector-smoke.pdf');
  fs.writeFileSync(outPath,buf);
  console.log('PDF test passes: 2 pages, vector strokes, text objects, aligned templates and background toggle.');
})().catch(e=>{console.error(e);process.exitCode=1});
