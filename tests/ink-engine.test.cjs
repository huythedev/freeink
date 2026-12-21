'use strict';
const assert=require('node:assert/strict');
const ink=require('../ink-engine.js');
const PDF=require('../vector-pdf.js');
(async()=>{
  const pen={kind:'stroke',inkVersion:2,tool:'pen',color:'#397cda',width:5,points:[
    {x:10,y:10,p:.1,tx:0,ty:0,t:0},
    {x:15,y:10,p:.4,tx:0,ty:0,t:10},
    {x:20,y:10,p:.9,tx:0,ty:0,t:20},
    {x:26,y:10,p:.8,tx:0,ty:0,t:40}
  ]};
  assert.equal(ink.STABILIZATION_MS,24);
  assert.equal(ink.visibleSamples(pen.points,30).length,2,'visible tip should interpolate smoothly behind the pen');
  assert.equal(ink.visibleSamples(pen.points,30).at(-1).x,13,'delayed pen tip must move between real samples');
  assert.equal(ink.visibleSamples(pen.points,70).length,4,'delayed samples catch up');

  // Expressive non-linear pressure curve anchored at p=0.5 -> exact 1.0*base.
  assert.equal(ink.widthAt([{x:0,y:0,p:.5}],0,{tool:'pen',width:40}),40,'neutral p=0.5 must stay exact base width');
  assert(ink.widthAt([{x:0,y:0,p:.03}],0,{tool:'pen',width:10})<4,'feather-light touch must taper finely');
  assert(ink.widthAt([{x:0,y:0,p:1}],0,{tool:'pen',width:10})>14,'firm press must produce a rich downstroke');
  assert.equal(ink.widthAt(pen.points,2,pen)>ink.widthAt(pen.points,0,pen),true,'stylus pressure must change ink width');
  const tilted=pen.points.map(p=>({...p,tx:0,ty:75}));
  assert(ink.widthAt(tilted,1,pen)>ink.widthAt(pen.points,1,pen),'perpendicular tilt must affect nib width');
  const o=ink.outline(pen.points,pen);
  assert(o.ribbons.length>=1&&o.left.length===o.points.length,'outline must produce smooth ribbon geometry');
  const p=[];assert(ink.appendSample(p,{x:10,y:10,p:.5}));assert.equal(ink.appendSample(p,{x:10,y:10,p:.5}),false);
  assert(ink.appendSample(p,{x:10.001,y:10,p:.5}),'tiny valid movements must reach the delayed tip');

  // Fast curved strokes (points ~30px apart on a quarter circle) must be
  // smoothly subdivided onto the arc instead of straight polygonal chords.
  const arc=[];
  for(let i=0;i<=4;i++){
    const a=(Math.PI/2)*(i/4);
    arc.push({x:100+Math.cos(a)*80,y:100+Math.sin(a)*80,p:.5});
  }
  const arcOutline=ink.outline(arc,{...pen,width:4});
  assert(arcOutline.points.length>arc.length*2,'fast curves must be spline-subdivided, not straight segments');
  assert.equal(arcOutline.ribbons.length,1,'a smooth curve must render as one continuous ribbon without seams');
  const midCurve=arcOutline.points[Math.floor(arcOutline.points.length/2)];
  const midRadius=Math.hypot(midCurve.x-100,midCurve.y-100);
  assert(Math.abs(midRadius-80)<2.5,'interpolated curve points must follow the smooth arc closely');

  // Organic entry/exit tapering on multi-point strokes (>=16px), while 2-point
  // straight lines stay untapered for exact pixel-eraser compatibility.
  assert(arcOutline.radii[0]<arcOutline.radii[Math.floor(arcOutline.radii.length/2)],'pen stroke should gently taper at entry');
  assert(arcOutline.radii.at(-1)<arcOutline.radii[Math.floor(arcOutline.radii.length/2)],'pen stroke should gracefully taper at exit');
  const twoPt=ink.outline([{x:50,y:100,p:.5},{x:300,y:100,p:.5}],{tool:'pen',width:40});
  assert.equal(twoPt.radii[0],20,'2-point straight strokes must remain untapered');
  assert.equal(twoPt.radii.at(-1),20);

  // Hand-tremor / high-frequency wobble rejection across arc length.
  const wobbly=[];
  for(let i=0;i<=60;i++)wobbly.push({x:20+i*1.5,y:100+Math.sin(i*1.7)*1.5,p:.5,t:i*8});
  const smoothedWobble=ink.smoothPoints(wobbly,'natural');
  const wobbleMax=Math.max(...smoothedWobble.slice(6,-6).map(pt=>Math.abs(pt.y-100)));
  assert(wobbleMax<.55,'arc-length Gaussian + One-Euro filter must suppress hand tremor');

  // 1px mouse/digitizer staircase must be smoothed rather than skipped.
  const stairs=[];
  for(let i=0;i<20;i++){stairs.push({x:10+i,y:10+i,p:.5},{x:11+i,y:10+i,p:.5})}
  const smoothedStairs=ink.smoothPoints(stairs,'natural');
  const maxErr=Math.max(...smoothedStairs.slice(2,-2).map(pt=>Math.abs((pt.x-pt.y)-.5)));
  assert(maxErr<.2,'pixel staircases must be smoothed out instead of staying jagged 90-degree steps');

  // Deliberate sharp corners (e.g. a crisp 'V') must stay crisp at the apex.
  const vStroke=[{x:20,y:20,p:.5},{x:40,y:50,p:.5},{x:60,y:80,p:.5},{x:80,y:50,p:.5},{x:100,y:20,p:.5}];
  const vSmoothed=ink.smoothPoints(vStroke,'natural');
  assert.equal(vSmoothed[2].x,60,'deliberate sharp corner apex x must be preserved');
  assert.equal(vSmoothed[2].y,80,'deliberate sharp corner apex y must be preserved');
  const vOutline=ink.outline(vStroke,pen);
  assert(vOutline.ribbons.length>=2,'sharp corner should split cleanly into joined smooth ribbons');

  // Slow handwriting can contain hundreds of fractional movements, repeated
  // pressure-only events, and brief direction reversals. It must never split.
  const slow=[];
  for(let i=0;i<45;i++){
    slow.push({x:50+i*.075,y:82+Math.sin(i*.37)*.18,p:.3+(i%4)*.14,tx:15,ty:25,t:i*11});
  }
  slow.push({x:53.3,y:82.2,p:.8,t:502},{x:53.3,y:82.2,p:.2,t:513});
  slow.push({x:53.0,y:81.9,p:.8,t:530});
  const delayedA=ink.visibleSamples(slow,210,ink.STABILIZATION_MS);
  const delayedB=ink.visibleSamples(slow,215,ink.STABILIZATION_MS);
  assert(delayedB.at(-1).t>=delayedA.at(-1).t,'stabilized tip should progress over time');
  assert.notDeepEqual(delayedA.at(-1),delayedB.at(-1),'tip must animate without needing new pointer events');
  const slowOutline=ink.outline(slow,pen);
  assert(slowOutline.points.length<slow.length,'subpixel events should not create overlapping nibs for every event');
  assert.equal(slowOutline.points[0].x,slow[0].x);assert.equal(slowOutline.points[0].y,slow[0].y);
  assert.equal(slowOutline.points.at(-1).x,slow.at(-1).x,'the final x position must not be shortened');
  assert.equal(slowOutline.points.at(-1).y,slow.at(-1).y,'the final y position must not be shortened');
  assert(slowOutline.segments.every(q=>q.length===4&&q.every(v=>Number.isFinite(v.x)&&Number.isFinite(v.y))));
  for(const sample of slow)assert(slowOutline.points.some((point,i)=>
    Math.hypot(sample.x-point.x,sample.y-point.y)<=slowOutline.radii[i]),
    'discarding redundant geometry must preserve ink coverage at every raw sample');

  const dense=Array.from({length:10000},(_,i)=>({x:50+10*i/9999,y:82+Math.sin(i*.3)*.05,p:.5}));
  const before=JSON.stringify(dense),denseOutline=ink.outline(dense,pen);
  assert(denseOutline.points.length<50,'geometry cost must follow distance, not the input event rate');
  assert.equal(JSON.stringify(dense),before,'raw editable samples must remain intact');

  const stationary=ink.outline([{x:50,y:82,p:.2},{x:50,y:82,p:.9},{x:50,y:82,p:.1}],pen);
  assert.equal(stationary.points.length,1,'pressure-only input must not stack duplicate circles');
  assert.equal(stationary.points[0].p,.9,'stationary pressure retains the widest dot');
  assert.equal(stationary.ribbons[0].type,'dot');

  const commands={fills:[],arcs:0,quads:0,composites:[],blendModes:[],parts:0};
  const paint={globalAlpha:1,setTransform(){},clearRect(){},beginPath(){commands.parts=0},moveTo(){},lineTo(){},quadraticCurveTo(){commands.quads++},closePath(){commands.parts++},arc(){commands.arcs++},fill(){commands.fills.push(commands.parts);assert.equal(this.globalAlpha,1)}};
  global.OffscreenCanvas=class{constructor(w,h){this.width=w;this.height=h}getContext(){return paint}};
  const context={canvas:{width:300,height:200},globalAlpha:1,globalCompositeOperation:'source-over',getTransform(){return {a:1,b:0,c:0,d:1,e:0,f:0}},save(){this.savedAlpha=this.globalAlpha;this.savedOp=this.globalCompositeOperation},restore(){this.globalAlpha=this.savedAlpha;this.globalCompositeOperation=this.savedOp},setTransform(){},drawImage(){commands.composites.push(this.globalAlpha);commands.blendModes.push(this.globalCompositeOperation)}};
  ink.drawCanvas(context,arc,{...pen,tool:'highlighter',paperTemplate:'ruled'});
  assert.deepEqual(commands.composites,[.28],'stroke opacity must be applied once after opaque accumulation');
  assert.deepEqual(commands.blendModes,['multiply'],'highlighter on light paper must use multiply blending');
  assert(commands.quads>0,'smooth ribbons must trace quadratic Bezier edges');
  assert(commands.arcs>=2,'ribbon endpoints must have round caps');
  ink.drawCanvas(context,arc,{...pen,tool:'highlighter',paperTemplate:'dark'});
  assert.equal(commands.blendModes.at(-1),'source-over','highlighter on dark blackboard stays source-over');
  const reversals=Array.from({length:600},(_,i)=>({x:50+(i%2)*30,y:82,p:.5}));
  ink.drawCanvas(context,reversals,pen);
  assert(commands.fills.length>1);
  assert(commands.fills.every(parts=>parts<=ink.PATH_BATCH_SIZE),'even repeated retracing must have bounded path overlap');
  assert.equal(context.globalAlpha,1,'rendering must restore the caller state');
  assert.equal(context.globalCompositeOperation,'source-over','rendering must restore composite mode');

  const slowPdf=await PDF.createVectorPdf([{template:'blank',items:[{...pen,points:slow}]}]);
  const pdfStream=Buffer.from(await slowPdf.arrayBuffer()).toString('latin1');
  assert.equal((pdfStream.match(/\/S \/Transparency/g)||[]).length,1,'PDF uses one isolated group per stroke');
  assert.match(pdfStream,/\/GS100 gs \/Ink0 Do Q/,'PDF composites the complete stroke once');
  assert(!pdfStream.includes('/Subtype /Image'),'PDF slow ink must stay vector');

  const bytes=await PDF.createVectorPdf([{template:'blank',items:[pen]}]);
  const str=Buffer.from(await bytes.arrayBuffer()).toString('latin1');
  assert(str.includes('/Subtype /Form')&&str.includes('f\nQ\n'), 'new ink must use vector-filled outline paths');
  assert(!str.includes('/Subtype /Image'),'ink must not be rasterized');
  console.log('One-Euro + arc-length Gaussian, RDP knots, tapering, quadratic ribbons, multiply highlighter and vector PDF tests pass.');
})().catch(e=>{console.error(e);process.exitCode=1});
