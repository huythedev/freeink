// The notes and documents that every version gets. `note` in native.rs makes the same handwriting.
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import fs from 'node:fs';
import {deflateSync,crc32} from 'node:zlib';

export function note(id,pages,strokes){
  const r=v=>Math.round(v*100)/100,line=Math.min(960/Math.ceil(strokes/25),60);
  const stroke=(p,s)=>({kind:'stroke',id:`${id}-${p}-${s}`,inkVersion:2,tool:'pen',color:'#262e3a',width:3,
    points:Array.from({length:40},(_,i)=>{const a=i/6;return {x:r(60+(s%25)*28+a*3.137+p%7),y:r(60+Math.floor(s/25)*line+Math.sin(a*1.7)*Math.min(line,11.3)),p:r(.5+Math.cos(a*.7)*.21)}})});
  return {id,title:id,created:1760000000000,modified:1760000000000,
    pages:Array.from({length:pages},(_,p)=>({id:`${id}-${p}`,template:'ruled',items:Array.from({length:strokes},(_,s)=>stroke(p,s))}))};
}

// Papers from arXiv, 15 and 75 pages. They are not in the repository.
const PDFS={
  short:['https://arxiv.org/pdf/1706.03762v7','bdfaa68d8984f0dc02beaca527b76f207d99b666d31d1da728ee0728182df697'],
  long:['https://arxiv.org/pdf/2005.14165v4','97fd272f1fdfc18677462d0292f5fbf26ca86b4d1b485c2dba03269b643a0e83'],
};

function png(size){
  const row=y=>Buffer.concat([Buffer.from([0]),Buffer.from(Array.from({length:size*3},(_,i)=>(i*7+y*3)%256))]);
  const chunk=(type,data)=>{const body=Buffer.concat([Buffer.from(type),data]),out=Buffer.alloc(body.length+8);out.writeUInt32BE(data.length);body.copy(out,4);out.writeUInt32BE(crc32(body),body.length+4);return out};
  const head=Buffer.alloc(13);head.writeUInt32BE(size);head.writeUInt32BE(size,4);head[8]=8;head[9]=2;
  return Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),chunk('IHDR',head),chunk('IDAT',deflateSync(Buffer.concat(Array.from({length:size},(_,y)=>row(y))))),chunk('IEND',Buffer.alloc(0))]);
}

/// A worksheet: 60 exercises with headings, a table of 12 rows and a picture.
function docx(path){
  const dir=path+'.parts';fs.rmSync(dir,{recursive:true,force:true});fs.rmSync(path,{force:true});
  for(const d of ['_rels','word/_rels','word/media'])fs.mkdirSync(`${dir}/${d}`,{recursive:true});
  const p=(text,style='')=>`<w:p>${style?`<w:pPr><w:pStyle w:val="${style}"/></w:pPr>`:''}<w:r><w:t xml:space="preserve">${text}</w:t></w:r></w:p>`;
  const exercise=i=>p(`Exercise ${i+1}`,'Heading1')+p(`A body starts at ${i+2} m/s and speeds up by ${(i%5)+1} m/s². How far does it get in ${i%9+3} s? Bài tập này có dấu tiếng Việt.`)+p('Show every step of your work, and name the law that you use.')+p('');
  const cell=t=>`<w:tc><w:tcPr><w:tcW w:w="2300" w:type="dxa"/></w:tcPr>${p(t)}</w:tc>`;
  const table=`<w:tbl><w:tblPr><w:tblBorders>${['top','left','bottom','right','insideH','insideV'].map(b=>`<w:${b} w:val="single" w:sz="4" w:color="666666"/>`).join('')}</w:tblBorders></w:tblPr><w:tblGrid>${'<w:gridCol w:w="2300"/>'.repeat(4)}</w:tblGrid>${Array.from({length:12},(_,r)=>`<w:tr>${[0,1,2,3].map(c=>cell(`r${r+1} c${c+1}`)).join('')}</w:tr>`).join('')}</w:tbl>`;
  const picture='<w:p><w:r><w:drawing><wp:inline><wp:extent cx="2857500" cy="2857500"/><wp:docPr id="1" name="Picture"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="p.png"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="2857500" cy="2857500"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>';
  const ns='xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"';
  const xml='<?xml version="1.0" encoding="UTF-8" standalone="yes"?>',rels='http://schemas.openxmlformats.org/package/2006/relationships',office='http://schemas.openxmlformats.org/officeDocument/2006/relationships';
  const body=Array.from({length:60},(_,i)=>exercise(i)+(i===9?table:i===19?picture:'')).join('');
  const files={
    '[Content_Types].xml':`${xml}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>`,
    '_rels/.rels':`${xml}<Relationships xmlns="${rels}"><Relationship Id="rId1" Type="${office}/officeDocument" Target="word/document.xml"/></Relationships>`,
    'word/_rels/document.xml.rels':`${xml}<Relationships xmlns="${rels}"><Relationship Id="rId1" Type="${office}/image" Target="media/p.png"/><Relationship Id="rId2" Type="${office}/styles" Target="styles.xml"/></Relationships>`,
    'word/styles.xml':`${xml}<w:styles ${ns}><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:rPr><w:sz w:val="24"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style></w:styles>`,
    'word/document.xml':`${xml}<w:document ${ns}><w:body>${body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134"/></w:sectPr></w:body></w:document>`,
  };
  for(const [name,text] of Object.entries(files))fs.writeFileSync(`${dir}/${name}`,text);
  fs.writeFileSync(`${dir}/word/media/p.png`,png(300));
  execFileSync('zip',['-q','-X','-r',path,...Object.keys(files),'word/media'],{cwd:dir});
  fs.rmSync(dir,{recursive:true});
}

export async function files(folder){
  fs.mkdirSync(folder,{recursive:true});
  for(const [name,[url,known]] of Object.entries(PDFS)){
    const path=`${folder}/${name}.pdf`;
    if(!fs.existsSync(path))fs.writeFileSync(path,Buffer.from(await (await fetch(url)).arrayBuffer()));
    const sum=createHash('sha256').update(fs.readFileSync(path)).digest('hex');
    if(known!==sum)throw Error(`${name}.pdf is another file: ${sum}`);
  }
  if(!fs.existsSync(folder+'/document.docx'))docx(folder+'/document.docx');
}
