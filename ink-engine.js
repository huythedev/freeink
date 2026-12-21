/* FreeInk's platform-neutral stabilized ink geometry. No network or dependencies.
 * Keeps raw samples for editable notes and builds smooth, calligraphic spline
 * ribbon outlines for both live wet/dry canvas rendering and vector PDF export. */
(function (root, factory) {
  const api = factory();
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  root.FreeInkInk = api;
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';
  const clamp=(x,a,b)=>Math.max(a,Math.min(b,x));
  const STABILIZATION_MS=24;
  const PATH_BATCH_SIZE=64;
  const MAX_RIBBON_SAMPLES=180;
  const SMOOTHING_PRESETS=Object.freeze({
    off:Object.freeze({sigma:0,rdp:0,pSigma:1.5}),
    natural:Object.freeze({sigma:2.0,rdp:.35,pSigma:4.0}),
    smooth:Object.freeze({sigma:3.6,rdp:.65,pSigma:6.0})
  });
  const presetFor=level=>SMOOTHING_PRESETS[level]||SMOOTHING_PRESETS.natural;

  // Geometry is spaced in page units, not event counts. A slow digitizer can
  // report thousands of samples in one pixel; keep those raw samples for
  // editing, but do not feed thousands of overlapping contours to the rasterizer.
  function geometryPoints(raw,stroke){
    const spacing=clamp((Number(stroke.width)||3)*.2,.35,1.25),points=[];
    let tip=null;
    for(const sample of raw||[]){
      if(!sample||!Number.isFinite(sample.x)||!Number.isFinite(sample.y))continue;
      tip=sample;
      const last=points[points.length-1];
      if(!last||Math.hypot(sample.x-last.x,sample.y-last.y)>=spacing){points.push({...sample});continue}
      // Pressure-only samples at rest must retain the widest impression.
      if((sample.p??.5)>(last.p??.5))last.p=sample.p;
    }
    const last=points[points.length-1];
    if(last&&tip&&(tip.x!==last.x||tip.y!==last.y))points.push({...tip});
    return points;
  }
  function appendSample(points,point) {
    if (!point || !Number.isFinite(point.x) || !Number.isFinite(point.y)) return false;
    const prev=points[points.length-1];
    if (prev && point.x===prev.x && point.y===prev.y &&
        (point.p??.5)===(prev.p??.5) && (point.tx??0)===(prev.tx??0) &&
        (point.ty??0)===(prev.ty??0) && (point.twist??0)===(prev.twist??0)) return false;
    points.push(point);return true;
  }
  // Display an interpolated delayed tip when classic trailing delay is enabled.
  function visibleSamples(points,now,delay=STABILIZATION_MS){
    if(!points?.length)return [];
    if(!delay)return points;
    const end=now-delay;
    if(end<(points[0].t??0))return [points[0]];
    let i=0;
    while(i<points.length&&(points[i].t??0)<=end)i++;
    if(i>=points.length)return points.slice();
    const result=points.slice(0,i),a=points[i-1],b=points[i];
    const span=(b.t??0)-(a.t??0);
    if(span>0){
      const w=clamp((end-(a.t??0))/span,0,1);
      if(w>0&&w<1){
        result.push({...a,x:a.x+(b.x-a.x)*w,y:a.y+(b.y-a.y)*w,
          p:(a.p??.5)+((b.p??.5)-(a.p??.5))*w,
          tx:(a.tx??0)+((b.tx??0)-(a.tx??0))*w,
          ty:(a.ty??0)+((b.ty??0)-(a.ty??0))*w,
          twist:(a.twist??0)+((b.twist??0)-(a.twist??0))*w,t:end});
      }
    }
    return result;
  }
  // Measure corner angles over a >=5px chord so 1px mouse/digitizer staircases
  // are smoothed out while deliberate sharp corners (V, M, A, cusps) stay crisp.
  function detectCorners(points){
    const n=points.length,corners=new Array(n).fill(false);
    for(let i=1;i<n-1;i++){
      const p=points[i],prev=points[i-1],next=points[i+1];
      const ab=Math.hypot(p.x-prev.x,p.y-prev.y),bc=Math.hypot(next.x-p.x,next.y-p.y);
      if(ab>.2&&bc>.2){
        const localDot=((p.x-prev.x)*(next.x-p.x)+(p.y-prev.y)*(next.y-p.y))/(ab*bc);
        if(localDot<-.5){corners[i]=true;continue}
      }
      let b=i-1;while(b>0&&Math.hypot(p.x-points[b].x,p.y-points[b].y)<5)b--;
      let f=i+1;while(f<n-1&&Math.hypot(points[f].x-p.x,points[f].y-p.y)<5)f++;
      const l1=Math.hypot(p.x-points[b].x,p.y-points[b].y),l2=Math.hypot(points[f].x-p.x,points[f].y-p.y);
      if(l1>1e-4&&l2>1e-4){
        const dot=((p.x-points[b].x)*(points[f].x-p.x)+(p.y-points[b].y)*(points[f].y-p.y))/(l1*l2);
        if(dot<.32)corners[i]=true;
      }
    }
    return corners;
  }
  // Speed-adaptive One-Euro Filter for live timestamped input: heavy jitter
  // rejection when writing slowly, minimal lag during rapid strokes.
  function oneEuroFilter(points,corners){
    if(points.length<4)return points;
    let hasTime=true;
    for(let i=1;i<points.length;i++){
      if(!Number.isFinite(points[i].t)||!Number.isFinite(points[i-1].t)||points[i].t<=points[i-1].t){hasTime=false;break}
    }
    if(!hasTime)return points;
    const minCutoff=1.6,beta=.012,dCutoff=1.0;
    const alpha=(cutoff,dt)=>{const tau=1/(2*Math.PI*cutoff);return 1/(1+tau/dt)};
    const out=points.map(p=>({...p}));
    let xHat=out[0].x,yHat=out[0].y,dxHat=0,dyHat=0;
    for(let i=1;i<out.length-1;i++){
      const p=out[i];
      if(corners[i]){xHat=p.x;yHat=p.y;dxHat=0;dyHat=0;continue}
      const dt=clamp((p.t-out[i-1].t)/1000,.001,.1);
      const aD=alpha(dCutoff,dt);
      const dx=(p.x-xHat)/dt,dy=(p.y-yHat)/dt;
      dxHat=aD*dx+(1-aD)*dxHat;dyHat=aD*dy+(1-aD)*dyHat;
      const speed=Math.hypot(dxHat,dyHat);
      const a=alpha(minCutoff+beta*speed,dt);
      xHat=a*p.x+(1-a)*xHat;yHat=a*p.y+(1-a)*yHat;
      p.x=xHat;p.y=yHat;
    }
    return out;
  }
  // Zero-phase arc-length Gaussian smoothing: polling-rate independent (60Hz
  // mouse == 240Hz stylus), zero phase lag, and never bleeds across sharp corners.
  function smoothPoints(points,level='natural'){
    if(!Array.isArray(points)||points.length<3)return (points||[]).map(x=>({...x}));
    const preset=presetFor(level);
    const corners=detectCorners(points);
    const src=preset.sigma>0?oneEuroFilter(points,corners):points.map(x=>({...x}));
    const n=src.length,s=new Float64Array(n);
    for(let i=1;i<n;i++)s[i]=s[i-1]+Math.hypot(src[i].x-src[i-1].x,src[i].y-src[i-1].y);
    const segW=new Float64Array(n);
    for(let i=0;i<n;i++){
      const dl=i>0?s[i]-s[i-1]:0,dr=i<n-1?s[i+1]-s[i]:0;
      segW[i]=Math.max(.2,(dl+dr)*.5);
    }
    const out=src.map(x=>({...x}));
    const sigma=preset.sigma,pSigma=preset.pSigma;
    for(let i=1;i<n-1;i++){
      if(sigma>0&&!corners[i]){
        const maxAdj=Math.max(s[i]-s[i-1],s[i+1]-s[i]);
        const pull=maxAdj>=14?0:maxAdj<=8?1:(14-maxAdj)/6;
        if(pull>0){
          const reach=sigma*3,inv2s2=.5/(sigma*sigma);
          let wx=0,wy=0,wSum=0;
          for(let j=i;j>=0;j--){
            const ds=s[i]-s[j];if(ds>reach)break;
            const w=Math.exp(-ds*ds*inv2s2)*segW[j];
            wx+=src[j].x*w;wy+=src[j].y*w;wSum+=w;
            if(j<i&&corners[j])break;
          }
          for(let j=i+1;j<n;j++){
            const ds=s[j]-s[i];if(ds>reach)break;
            const w=Math.exp(-ds*ds*inv2s2)*segW[j];
            wx+=src[j].x*w;wy+=src[j].y*w;wSum+=w;
            if(corners[j])break;
          }
          if(wSum>0){
            out[i].x=src[i].x*(1-pull)+(wx/wSum)*pull;
            out[i].y=src[i].y*(1-pull)+(wy/wSum)*pull;
          }
        }
      }
      if(pSigma>0){
        const reach=pSigma*3,inv2s2=.5/(pSigma*pSigma);
        let wp=0,wtx=0,wty=0,wSum=0;
        for(let j=i;j>=0;j--){
          const ds=s[i]-s[j];if(ds>reach)break;
          const w=Math.exp(-ds*ds*inv2s2)*segW[j];
          wp+=(src[j].p??.5)*w;wtx+=(src[j].tx??0)*w;wty+=(src[j].ty??0)*w;wSum+=w;
        }
        for(let j=i+1;j<n;j++){
          const ds=s[j]-s[i];if(ds>reach)break;
          const w=Math.exp(-ds*ds*inv2s2)*segW[j];
          wp+=(src[j].p??.5)*w;wtx+=(src[j].tx??0)*w;wty+=(src[j].ty??0)*w;wSum+=w;
        }
        if(wSum>0){
          out[i].p=clamp(wp/wSum,.03,1);
          out[i].tx=wtx/wSum;out[i].ty=wty/wSum;
        }
      }
    }
    return out;
  }
  function pointLineDist(p,a,b){
    const dx=b.x-a.x,dy=b.y-a.y,lenSq=dx*dx+dy*dy;
    if(lenSq<1e-8)return Math.hypot(p.x-a.x,p.y-a.y);
    const t=clamp(((p.x-a.x)*dx+(p.y-a.y)*dy)/lenSq,0,1);
    return Math.hypot(p.x-(a.x+t*dx),p.y-(a.y+t*dy));
  }
  // Corner-preserving RDP knot simplification (FitToCurve-style): removes
  // micro-wobble knots so Catmull-Rom fits sweeping, confident arcs.
  function simplifyKnots(points,corners,epsilon){
    const n=points.length;
    if(epsilon<=0||n<=4)return {points,corners};
    const anchors=[0];
    for(let i=1;i<n-1;i++){
      if(corners[i]){anchors.push(i);continue}
      const pAvg=((points[i-1].p??.5)+(points[i+1].p??.5))*.5;
      if(Math.abs((points[i].p??.5)-pAvg)>.12)anchors.push(i);
    }
    anchors.push(n-1);
    const keep=new Uint8Array(n);keep[0]=1;keep[n-1]=1;
    for(let a=0;a<anchors.length-1;a++){
      const start=anchors[a],end=anchors[a+1];
      keep[start]=1;keep[end]=1;
      if(end-start<=1)continue;
      const stack=[[start,end]];
      while(stack.length){
        const [s,e]=stack.pop();
        let maxD=0,idx=-1;
        for(let i=s+1;i<e;i++){
          const d=pointLineDist(points[i],points[s],points[e]);
          if(d>maxD){maxD=d;idx=i}
        }
        if(maxD>epsilon&&idx>=0){keep[idx]=1;stack.push([s,idx],[idx,e])}
      }
    }
    const outPts=[],outCorners=[];
    for(let i=0;i<n;i++)if(keep[i]){outPts.push(points[i]);outCorners.push(corners[i])}
    return {points:outPts,corners:outCorners};
  }
  function widthAt(points,index,stroke){
    const pt=points[index],base=Number(stroke.width)||3;
    const pressure=clamp(Number.isFinite(pt.p)?pt.p:.5,.03,1);
    if(stroke.tool==='highlighter')return base*5; // Fixed broad marker nib.
    const pFactor=stroke.tool==='pencil'
      ?(pressure<=.5?.28+.72*Math.pow(pressure/.5,.85):1+.58*Math.pow((pressure-.5)/.5,.9))
      :(pressure<=.5?.22+.78*Math.pow(pressure/.5,.8):1+.55*Math.pow((pressure-.5)/.5,.9));
    const tx=clamp(Number(pt.tx)||0,-90,90),ty=clamp(Number(pt.ty)||0,-90,90);
    const magnitude=clamp(Math.hypot(tx,ty)/90,0,1);
    let cross=0;
    if(magnitude>.001&&points.length>1){
      const before=points[Math.max(0,index-1)],after=points[Math.min(points.length-1,index+1)];
      const angle=Math.atan2(after.y-before.y,after.x-before.x);
      cross=Math.abs(Math.sin(angle-Math.atan2(ty,tx)));
    }
    const tiltFactor=1+(stroke.tool==='pencil'?.58:.28)*magnitude*cross;
    return clamp(base*pFactor*tiltFactor,base*.16,base*2.2);
  }
  // Centripetal Catmull-Rom (alpha = 0.5) via Barry-Goldman prevents cusps and
  // loop overshoots even when writing speed changes rapidly between samples.
  function catmullRom(p0,p1,p2,p3,u){
    const d01=Math.sqrt(Math.max(Math.hypot(p1.x-p0.x,p1.y-p0.y),1e-4));
    const d12=Math.sqrt(Math.max(Math.hypot(p2.x-p1.x,p2.y-p1.y),1e-4));
    const d23=Math.sqrt(Math.max(Math.hypot(p3.x-p2.x,p3.y-p2.y),1e-4));
    const t1=d01,t2=t1+d12,t3=t2+d23,t=t1+u*d12;
    const lerp=(a,b,ta,tb)=>{const s=tb-ta;if(s<1e-6)return a;const f=(t-ta)/s;return {x:a.x+(b.x-a.x)*f,y:a.y+(b.y-a.y)*f}};
    const a1=lerp(p0,p1,0,t1),a2=lerp(p1,p2,t1,t2),a3=lerp(p2,p3,t2,t3);
    const b1=lerp(a1,a2,0,t2),b2=lerp(a2,a3,t1,t3);
    return lerp(b1,b2,t1,t2);
  }
  function subdivideSpline(points,radii,corners){
    if(!points.length)return [];
    const out=[{x:points[0].x,y:points[0].y,r:radii[0],corner:false}];
    if(points.length===1)return out;
    const last=points.length-1;
    for(let i=0;i<last;i++){
      const p1=points[i],p2=points[i+1],r1=radii[i],r2=radii[i+1];
      const len=Math.hypot(p2.x-p1.x,p2.y-p1.y);
      if(len<1e-4)continue;
      const p0=(i===0||corners[i])?{x:2*p1.x-p2.x,y:2*p1.y-p2.y}:points[i-1];
      const p3=(i+1===last||corners[i+1])?{x:2*p2.x-p1.x,y:2*p2.y-p1.y}:points[i+2];
      const mid=catmullRom(p0,p1,p2,p3,.5);
      const dev=Math.hypot(mid.x-(p1.x+p2.x)/2,mid.y-(p1.y+p2.y)/2);
      const dr=Math.abs(r2-r1);
      const steps=(dev<.08&&dr<.15)?1:clamp(Math.max(Math.ceil(len/2.2),Math.ceil(Math.sqrt(dev/.06)*2),Math.ceil(dr/.35)),2,16);
      for(let s=1;s<=steps;s++){
        const u=s/steps;
        const pt=s===steps?{x:p2.x,y:p2.y}:catmullRom(p0,p1,p2,p3,u);
        out.push({x:pt.x,y:pt.y,r:r1+(r2-r1)*u,corner:s===steps&&!!corners[i+1]});
      }
    }
    return out;
  }
  // Subtle organic start/end tapering eliminates blunt sausage-tube tips on
  // multi-point pen/pencil strokes while keeping short strokes & 2-point lines exact.
  function applyTaper(spline,stroke,rawCount){
    if(stroke.tool==='highlighter'||rawCount<3||spline.length<4)return;
    const n=spline.length,s=new Float64Array(n);
    for(let i=1;i<n;i++)s[i]=s[i-1]+Math.hypot(spline[i].x-spline[i-1].x,spline[i].y-spline[i-1].y);
    const total=s[n-1];
    if(total<16)return;
    const base=Number(stroke.width)||3;
    const taperIn=Math.min(total*.10,base*2.2),taperOut=Math.min(total*.16,base*3.8);
    const minEnd=stroke.tool==='pen'?.38:.55,floorR=Math.max(.25,base*.12);
    const ease=u=>{const v=1-clamp(u,0,1);return 1-v*v*v};
    for(let i=0;i<n;i++){
      const inMul=stroke.tool==='pen'&&taperIn>0&&s[i]<taperIn?.62+.38*ease(s[i]/taperIn):1;
      const distEnd=total-s[i];
      const outMul=taperOut>0&&distEnd<taperOut?minEnd+(1-minEnd)*ease(distEnd/taperOut):1;
      spline[i].r=Math.max(floorR,spline[i].r*Math.min(inMul,outMul));
    }
  }
  function makeRibbon(run){
    // Filter interior samples completely enclosed by the previous circle so
    // ribbon edges never fold backward on rapid width drops.
    const clean=[run[0]];
    for(let i=1;i<run.length;i++){
      const prev=clean[clean.length-1],cur=run[i],dist=Math.hypot(cur.x-prev.x,cur.y-prev.y);
      if(i<run.length-1&&dist+cur.r<=prev.r+1e-4)continue;
      if(dist<1e-4){if(cur.r>prev.r)prev.r=cur.r;continue}
      clean.push(cur);
    }
    if(clean.length===1)return {type:'dot',x:clean[0].x,y:clean[0].y,r:clean[0].r};
    const m=clean.length,left=[],right=[],radii=[];
    for(let i=0;i<m;i++){
      const pt=clean[i],prev=clean[Math.max(0,i-1)],next=clean[Math.min(m-1,i+1)];
      const dx=next.x-prev.x,dy=next.y-prev.y,span=Math.hypot(dx,dy)||1;
      const tx=dx/span,ty=dy/span,nx=-ty,ny=tx,r=pt.r;
      const drDs=clamp((next.r-prev.r)/span,-.85,.85);
      const sinA=-drDs,cosA=Math.sqrt(Math.max(.05,1-drDs*drDs));
      left.push({x:pt.x+r*(sinA*tx+cosA*nx),y:pt.y+r*(sinA*ty+cosA*ny)});
      right.push({x:pt.x+r*(sinA*tx-cosA*nx),y:pt.y+r*(sinA*ty-cosA*ny)});
      radii.push(r);
    }
    const start=clean[0],end=clean[m-1];
    return {
      type:'ribbon',points:clean,radii,left,right,
      endLeftAngle:Math.atan2(left[m-1].y-end.y,left[m-1].x-end.x),
      endRightAngle:Math.atan2(right[m-1].y-end.y,right[m-1].x-end.x),
      startRightAngle:Math.atan2(right[0].y-start.y,right[0].x-start.x),
      startLeftAngle:Math.atan2(left[0].y-start.y,left[0].x-start.x)
    };
  }
  function buildRibbons(samples){
    if(!samples.length)return [];
    if(samples.length===1)return [{type:'dot',x:samples[0].x,y:samples[0].y,r:samples[0].r}];
    const ribbons=[];
    let run=[samples[0]];
    for(let i=1;i<samples.length;i++){
      const cur=samples[i];
      run.push(cur);
      let split=false;
      if(cur.corner||run.length>=MAX_RIBBON_SAMPLES){split=true}
      else if(i<samples.length-1){
        const prev=samples[i-1],next=samples[i+1];
        const l1=Math.hypot(cur.x-prev.x,cur.y-prev.y),l2=Math.hypot(next.x-cur.x,next.y-cur.y);
        if(l1>1e-4&&l2>1e-4){
          const dot=clamp(((cur.x-prev.x)*(next.x-cur.x)+(cur.y-prev.y)*(next.y-cur.y))/(l1*l2),-1,1);
          if(dot<.2||cur.r*Math.acos(dot)>.7*Math.min(l1,l2))split=true;
        }
      }
      if(split&&i<samples.length-1){
        ribbons.push(makeRibbon(run));
        run=[cur];
      }
    }
    if(run.length)ribbons.push(makeRibbon(run));
    return ribbons;
  }
  function outline(raw,stroke){
    const level=stroke.smoothing||'natural',preset=presetFor(level);
    const geom=geometryPoints(raw,stroke);
    const smoothed=smoothPoints(geom,level);
    if(!smoothed.length)return {points:[],left:[],right:[],radii:[],segments:[],ribbons:[]};
    const rawCorners=detectCorners(smoothed);
    const {points:knots,corners}=simplifyKnots(smoothed,rawCorners,preset.rdp);
    const knotRadii=knots.map((_,i)=>widthAt(knots,i,stroke)/2);
    const spline=subdivideSpline(knots,knotRadii,corners);
    applyTaper(spline,stroke,geom.length);
    const ribbons=buildRibbons(spline);
    const points=[],left=[],right=[],radii=[],segments=[];
    for(let i=0;i<spline.length;i++){
      const pt=spline[i],prev=spline[Math.max(0,i-1)],next=spline[Math.min(i+1,spline.length-1)];
      const dx=next.x-prev.x,dy=next.y-prev.y,len=Math.hypot(dx,dy)||1;
      const nx=-dy/len,ny=dx/len,r=pt.r;
      points.push(pt);
      left.push({x:pt.x+nx*r,y:pt.y+ny*r});
      right.push({x:pt.x-nx*r,y:pt.y-ny*r});
      radii.push(r);
    }
    for(let i=1;i<points.length;i++){
      const a=points[i-1],b=points[i],dx=b.x-a.x,dy=b.y-a.y,len=Math.hypot(dx,dy);
      if(len<1e-5)continue;
      const nx=-dy/len,ny=dx/len,r0=radii[i-1],r1=radii[i];
      segments.push([
        {x:a.x+nx*r0,y:a.y+ny*r0},
        {x:a.x-nx*r0,y:a.y-ny*r0},
        {x:b.x-nx*r1,y:b.y-ny*r1},
        {x:b.x+nx*r1,y:b.y+ny*r1}
      ]);
    }
    if(points.length===1&&smoothed.length===1)points[0]={...smoothed[0],r:knotRadii[0]};
    return {points,left,right,radii,segments,ribbons};
  }
  function traceRibbon(paint,ribbon){
    if(ribbon.type==='dot'){
      paint.moveTo(ribbon.x+ribbon.r,ribbon.y);
      paint.arc(ribbon.x,ribbon.y,ribbon.r,0,Math.PI*2);
      paint.closePath();
      return;
    }
    const lp=ribbon.left,rp=ribbon.right,pts=ribbon.points,end=pts[pts.length-1],start=pts[0];
    const hasQuad=typeof paint.quadraticCurveTo==='function';
    paint.moveTo(lp[0].x,lp[0].y);
    if(hasQuad&&lp.length>2){
      for(let i=1;i<lp.length-1;i++){
        paint.quadraticCurveTo(lp[i].x,lp[i].y,(lp[i].x+lp[i+1].x)*.5,(lp[i].y+lp[i+1].y)*.5);
      }
      paint.lineTo(lp[lp.length-1].x,lp[lp.length-1].y);
    }else{
      for(let i=1;i<lp.length;i++)paint.lineTo(lp[i].x,lp[i].y);
    }
    paint.arc(end.x,end.y,end.r,ribbon.endLeftAngle,ribbon.endRightAngle,true);
    if(hasQuad&&rp.length>2){
      paint.lineTo(rp[rp.length-1].x,rp[rp.length-1].y);
      for(let i=rp.length-2;i>0;i--){
        paint.quadraticCurveTo(rp[i].x,rp[i].y,(rp[i].x+rp[i-1].x)*.5,(rp[i].y+rp[i-1].y)*.5);
      }
      paint.lineTo(rp[0].x,rp[0].y);
    }else{
      for(let i=rp.length-1;i>=0;i--)paint.lineTo(rp[i].x,rp[i].y);
    }
    paint.arc(start.x,start.y,start.r,ribbon.startRightAngle,ribbon.startLeftAngle,true);
    paint.closePath();
  }
  // Accumulate bounded paths opaquely, then apply stroke opacity once. This
  // avoids both dense compound-path winding limits and dark marker overlaps.
  let surface=null,surfaceUsedW=0,surfaceUsedH=0,maskSurface=null;
  function drawCanvas(ctx,raw,stroke){
    const o=outline(raw,stroke);if(!o.ribbons.length)return;
    const alpha=stroke.tool==='highlighter'?.28:stroke.tool==='pencil'?.72:1;
    // Direct zero-copy fast path for single-ribbon opaque pen strokes.
    if(alpha===1&&o.ribbons.length===1&&typeof ctx.beginPath==='function'&&typeof ctx.quadraticCurveTo==='function'&&(!ctx.globalCompositeOperation||ctx.globalCompositeOperation==='source-over')&&(ctx.globalAlpha??1)===1){
      ctx.save();
      ctx.fillStyle=stroke.color||'#262e3a';
      ctx.beginPath();traceRibbon(ctx,o.ribbons[0]);ctx.fill();
      ctx.restore();
      return;
    }
    const m=ctx.getTransform();
    let left=Infinity,top=Infinity,right=-Infinity,bottom=-Infinity;
    for(let i=0;i<o.points.length;i++){
      const p=o.points[i],r=o.radii[i];
      left=Math.min(left,p.x-r);top=Math.min(top,p.y-r);
      right=Math.max(right,p.x+r);bottom=Math.max(bottom,p.y+r);
    }
    const corners=[[left,top],[right,top],[left,bottom],[right,bottom]].map(([x,y])=>({x:m.a*x+m.c*y+m.e,y:m.b*x+m.d*y+m.f}));
    const x=Math.max(0,Math.floor(Math.min(...corners.map(p=>p.x)))-2);
    const y=Math.max(0,Math.floor(Math.min(...corners.map(p=>p.y)))-2);
    const w=Math.min(ctx.canvas.width,Math.ceil(Math.max(...corners.map(p=>p.x)))+2)-x;
    const h=Math.min(ctx.canvas.height,Math.ceil(Math.max(...corners.map(p=>p.y)))+2)-y;
    if(w<=0||h<=0)return;
    if(!surface){
      if(typeof OffscreenCanvas!=='undefined')surface=new OffscreenCanvas(w,h);
      else if(ctx.canvas.ownerDocument)surface=ctx.canvas.ownerDocument.createElement('canvas');
      else throw Error('An offscreen canvas is required to render ink');
    }
    // Reuse a single surface, growing in blocks instead of allocating per sample.
    if(surface.width<w)surface.width=Math.ceil(w/64)*64;
    if(surface.height<h)surface.height=Math.ceil(h/64)*64;
    const paint=surface.getContext('2d');
    paint.setTransform(1,0,0,1,0,0);paint.clearRect(0,0,Math.max(surfaceUsedW,w),Math.max(surfaceUsedH,h));surfaceUsedW=w;surfaceUsedH=h;
    paint.setTransform(m.a,m.b,m.c,m.d,m.e-x,m.f-y);
    paint.globalAlpha=1;paint.fillStyle=stroke.color||'#262e3a';
    let parts=0;paint.beginPath();
    const added=()=>{if(++parts===PATH_BATCH_SIZE){paint.fill();paint.beginPath();parts=0}};
    for(const ribbon of o.ribbons){
      traceRibbon(paint,ribbon);added();
    }
    if(parts)paint.fill();
    ctx.save();ctx.setTransform(1,0,0,1,0,0);
    if(stroke.tool==='highlighter'&&stroke.paperTemplate!=='dark'&&(!ctx.globalCompositeOperation||ctx.globalCompositeOperation==='source-over')){
      ctx.globalCompositeOperation='multiply';
    }
    ctx.globalAlpha*=alpha;
    ctx.drawImage(surface,0,0,w,h,x,y,w,h);ctx.restore();
  }
  function eraseCanvas(ctx,points,width){
    ctx.save();ctx.globalCompositeOperation='destination-out';ctx.globalAlpha=1;
    drawCanvas(ctx,points.map(p=>({x:p.x,y:p.y,p:.5})),{tool:'pen',width,color:'#000000',smoothing:'off'});ctx.restore();
  }
  function drawMasked(ctx,masks,draw,bounds){
    const m=ctx.getTransform(),corners=[[bounds.x,bounds.y],[bounds.x+bounds.w,bounds.y],[bounds.x,bounds.y+bounds.h],[bounds.x+bounds.w,bounds.y+bounds.h]].map(([x,y])=>({x:m.a*x+m.c*y+m.e,y:m.b*x+m.d*y+m.f}));
    const x=Math.max(0,Math.floor(Math.min(...corners.map(p=>p.x)))-2),y=Math.max(0,Math.floor(Math.min(...corners.map(p=>p.y)))-2);
    const w=Math.min(ctx.canvas.width,Math.ceil(Math.max(...corners.map(p=>p.x)))+2)-x,h=Math.min(ctx.canvas.height,Math.ceil(Math.max(...corners.map(p=>p.y)))+2)-y;
    if(w<=0||h<=0)return;
    if(!maskSurface){if(typeof OffscreenCanvas!=='undefined')maskSurface=new OffscreenCanvas(w,h);else maskSurface=ctx.canvas.ownerDocument.createElement('canvas')}
    if(maskSurface.width<w)maskSurface.width=Math.ceil(w/64)*64;if(maskSurface.height<h)maskSurface.height=Math.ceil(h/64)*64;
    const paint=maskSurface.getContext('2d');paint.setTransform(1,0,0,1,0,0);paint.clearRect(0,0,maskSurface.width,maskSurface.height);paint.setTransform(m.a,m.b,m.c,m.d,m.e-x,m.f-y);
    draw(paint);for(const mask of masks){const aspect=mask.aspect||1;paint.save();paint.scale(1,aspect);eraseCanvas(paint,aspect===1?mask.points:mask.points.map(p=>({x:p.x,y:p.y/aspect})),mask.width);paint.restore()}
    ctx.save();ctx.setTransform(1,0,0,1,0,0);ctx.drawImage(maskSurface,0,0,w,h,x,y,w,h);ctx.restore();
  }
  function releaseBuffers(){if(surface)surface.width=surface.height=1;if(maskSurface)maskSurface.width=maskSurface.height=1;surfaceUsedW=surfaceUsedH=0}
  return {STABILIZATION_MS,PATH_BATCH_SIZE,SMOOTHING_PRESETS,appendSample,visibleSamples,smoothPoints,widthAt,outline,drawCanvas,eraseCanvas,drawMasked,releaseBuffers};
});
