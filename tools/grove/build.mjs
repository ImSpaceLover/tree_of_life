import {mkdirSync, writeFileSync} from "node:fs";
const folder = new URL("../../godot/opening/grove/", import.meta.url);
mkdirSync(folder,{recursive:true});
function emit(name,data,faces){
  writeFileSync(new URL(name+".glb",folder),data);
  console.log(name,faces.length,"triangles");
}
// Tree of Life. Run with node tools/grove/build.mjs (no packages).
// Model in metres, Z up. Bake flat normals and square, nearest-sampled
// texels on the dominant plane. Convert to glTF Y up at the boundary.
const {sin, cos, PI, abs, floor, round, max, min, hypot} = Math;
const tau=2*PI;
const bytes = s => Uint8Array.from(s, c=>c.charCodeAt(0));
function join(...arrays) {
  const b = new Uint8Array(arrays.reduce((n,a)=>n+a.length,0));
  let i=0;
  for (const a of arrays) { b.set(a,i); i+=a.length; }
  return b;
}
function word(n, le=false) {
  const a=new Uint8Array(4);
  new DataView(a.buffer).setUint32(0,n,le);
  return a;
}
function png(w,h,stride,rgb) {
  function block(name, contents) {
    const data=join(bytes(name),contents);
    let crc=-1;
    for(const n of data) {
      crc^=n;
      for(let i=0;i<8;i++) crc=(crc>>>1)^((crc&1)?0xedb88320:0);
    }
    return join(word(contents.length),data,word(~crc));
  }
  const lines=new Uint8Array((w*stride+1)*h);
  for(let y=0;y<h;y++) lines.set(rgb.subarray(y*w*stride,(y+1)*w*stride),y*(w*stride+1)+1);
  const blocks=[[120,1]];
  for(let i=0;i<lines.length;i+=65535) {
    const n=min(lines.length-i,65535);
    blocks.push([+(i+n===lines.length),n&255,n>>8,255-(n&255),255-(n>>8)],lines.subarray(i,i+n));
  }
  let a=1,b=0;
  for(const n of lines){a=(a+n)%65521;b=(b+a)%65521;}
  return join([137,80,78,71,13,10,26,10],
    block("IHDR",join(word(w),word(h),[8,stride===4?6:2,0,0,0])),
    block("IDAT",join(...blocks,word(b*65536+a))),block("IEND",[]));
}
const add=(a,b)=>a.map((v,i)=>v+b[i]);
const sub=(a,b)=>a.map((v,i)=>v-b[i]);
const mul=(a,s)=>a.map(v=>v*s);
const unit=a=>mul(a,1/hypot(...a));
const dot=(a,b)=>a.reduce((s,v,i)=>s+v*b[i],0);
const cross=([x,y,z],[u,v,w])=>[y*w-z*v,z*u-x*w,x*v-y*u];
const xyz=([x,y,z])=>[-x,z,y];
const rgb=hex=>hex.match(/../g).map(s=>parseInt(s,16));
let seed=708;
function rand(){ seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/4294967296; }
const range=(a,b)=>a+(b-a)*rand();
const palette={
  wood:'301924 542828 8c4430 b5683b d88c4d',
  dark:'0e0b15 1d111b 2c1c24 49272a 593336',
  splint:'663522 a85f30 d79751 f0c27b ffe5aa',
  felt:'13112c 28214f 433a7a 6055a0 9184c4',
  ribbon:'4a162a 891d2b be342b eb5637 ff975a',
  leather:'361c23 693321 9f5030 c67842 ea9b56',
  gold:'602823 965025 ce802b f6b34b ffe690',
  amber:'7c2d19 b8480c e67710 fda829 ffdb76',
  moss:'0d2427 143833 25573d 477744 86ab51',
  leaf:'19332a 305939 548138 8fb744 e5d773',
  stalk:'173226 355633 5f7c38 9ca54e d8c875',
  pod:'4a2026 783321 a55b29 d5832d f5b54f',
  lichen:'224442 386257 69917a 9db995 c4ce96',
  edge:'526545 8c9357 b5c276 e1de96 f5eabe',
  sea:'10313a 11504c 158477 3bb9a0 83e2b9',
  bone:'683826 a67043 d7a262 f1cc8b fff2ca',
  shell:'0c1421 192938 314c5b 4a6873 89aead',
  rusty:'411e22 763324 b1592e d98541 f6bd69',
  violet:'26172e 51305b 77518a a778b2 e0abca',
  hood:'07070f 0a0a16 0c0c1a 101020 191728',
  underside:'0b1c21 14292c 1e4038 295543 336447'
};
function texture(mat) {
  const sw=palette[mat].split(' ').map(rgb), data=new Uint8Array(32*32*3);
  const vertical=['wood','felt','leather','splint','stalk'].includes(mat);
  const patches=Array.from({length:64},rand);
  for(let y=0;y<32;y++)for(let x=0;x<32;x++){
    let ix=x>>2, iy=y>>2;
    if(vertical){ix=((x+round(1.3*sin(y*PI/16)))&15)>>1;iy=y>>3;}
    const field=patches[ix+8*iy];
    const v=2.15+1.65*(field-.5)+.46*(rand()-.5)+.38*sin(x*.59+y*.39);
    let t=max(0,min(3.99,round(v*2)/2)),k=floor(t);
    const c=add(sw[k],mul(sub(sw[k+1],sw[k]),t-k));
    data.set(c.map(round),3*(32*y+x));
  }
  return data;
}
let faces=[];
function tri(m,a,b,c) {
  const n=cross(sub(b,a),sub(c,a));
  if(hypot(...n)>1e-8)faces.push({m,p:[a,b,c],n:unit(n)});
}
function quad(m,a,b,c,d){tri(m,a,b,c);tri(m,a,c,d);}
function bridge(m,rings) {
  const last=rings.length-1, n=rings[0].length;
  for(let j=1;j<n-1;j++){
    tri(m,rings[0][0],rings[0][j+1],rings[0][j]);
    tri(m,rings[last][0],rings[last][j],rings[last][j+1]);
  }
  for(let i=1;i<=last;i++)for(let j=0;j<n;j++){
    const a=rings[i-1],b=rings[i],k=(j+1)%n;
    quad(m,a[j],a[k],b[k],b[j]);
  }
}
function loft(m,rows,n=6,angle=0) {
  bridge(m,rows.map(([z,r,x=0,y=0,sy=1,w=0])=>Array.from({length:n},(_,i)=>{
    const a=angle+tau*i/n;
    return [x+r*cos(a),y+sy*r*sin(a),z+w*sin(3*a+.3)];
  })));
}
function tube(m,rows,n=5) {
  let ref=[0,1,0];
  const pts=rows.map(p=>p.slice(0,3));
  bridge(m,pts.map((p,j)=>{
    const d=unit(sub(pts[min(j+1,pts.length-1)],pts[max(j-1,0)]));
    if(abs(dot(d,ref))>.97)ref=abs(d[0])<.9?[1,0,0]:[0,0,1];
    const u=unit(cross(ref,d));
    ref=cross(d,u);
    return Array.from({length:n},(_,i)=>{
      const t=tau*i/n;
      return add(p,mul(add(mul(u,cos(t)),mul(ref,sin(t))),rows[j][3]));
    });
  }));
}
function leaf(m,a,b,w,lean=0) {
  let d=sub(b,a),u=unit(cross([0,1,0],d));
  const mid=add(add(a,mul(d,.46)),mul(u,lean));
  const ring=[add(mid,mul(u,w)),add(mid,[0,w*.28,0]),sub(mid,mul(u,w)),sub(mid,[0,w*.49,0])];
  for(let j=0;j<4;j++){
    tri(m,a,ring[j],ring[(j+3)%4]);tri(m,b,ring[(j+3)%4],ring[j]);
  }
}
function save(name,rate) {
  const d={asset:{version:"2.0",generator:"Tree of Life / Grove"},scene:0,scenes:[{nodes:[0]}],
    nodes:[{name,mesh:0}],meshes:[{name,primitives:[]}],materials:[],images:[],textures:[],
    samplers:[{magFilter:9728,minFilter:9728,wrapS:10497,wrapT:10497}],bufferViews:[],accessors:[],buffers:[]};
  const chunks=[];
  let offset=0;
  function view(a) {
    d.bufferViews.push({buffer:0,byteOffset:offset,byteLength:a.length});
    const pad=(4-a.length%4)%4;
    chunks.push(a,new Uint8Array(pad));offset+=a.length+pad;
    return d.bufferViews.length-1;
  }
  function acc(list){
    const width=list[0].length, data=new Float32Array(list.flat());
    if(!data.every(Number.isFinite))throw Error(name);
    const ax=(fn)=>Array.from({length:width},(_,i)=>fn(...list.map(p=>Math.fround(p[i]))));
    return d.accessors.push({bufferView:view(new Uint8Array(data.buffer)),componentType:5126,
      count:list.length,type:'VEC'+width,min:ax(min),max:ax(max)})-1;
  }
  const mats={};
  for(const m of new Set(faces.map(f=>f.m))){
    const lit=m.startsWith('*');
    const material={name:m,doubleSided:true,pbrMetallicRoughness:{metallicFactor:0,roughnessFactor:.91}};
    if(lit){
      material.emissiveFactor=rgb(m.slice(1)).map(x=>(x/255)**2.2);
      material.pbrMetallicRoughness.baseColorFactor=[...material.emissiveFactor,1];
      mats[m]={glow:rgb(m.slice(1))};
    }else{
      const data=texture(m);
      mats[m]={data};
      const index=d.images.length;
      d.images.push({name:name+'_'+m,mimeType:'image/png',bufferView:view(png(32,32,3,data))});
      d.textures.push({sampler:0,source:index});
      material.pbrMetallicRoughness.baseColorTexture={index};
    }
    const pos=[],norm=[],uv=[],color=[];
    for(const f of faces.filter(f=>f.m===m)){
      const n=f.n.map(abs),i=n.indexOf(max(...n));
      const k=lit?1:.75+.22*f.n[2]+.06*f.n[0];
      f.shade=k;f.uv=[];
      for(const p of f.p){
        pos.push(xyz(p));norm.push(xyz(f.n));color.push([k,k,k,1]);
        const t=[p[i===0?1:0]*rate/32,p[i===2?1:2]*rate/32];
        uv.push(t);f.uv.push(t);
      }
    }
    const attributes={POSITION:acc(pos),NORMAL:acc(norm),TEXCOORD_0:acc(uv),COLOR_0:acc(color)};
    d.meshes[0].primitives.push({material:d.materials.push(material)-1,attributes});
  }
  d.buffers=[{byteLength:offset}];
  let s=JSON.stringify(d);
  s=s.padEnd(4*Math.ceil(s.length/4),' ');
  const glb=join(bytes('glTF'),word(2,true),word(28+s.length+offset,true),
    word(s.length,true),bytes('JSON'),bytes(s),word(offset,true),bytes('BIN\0'),...chunks);
  emit(name,glb,faces,mats);
  faces=[];
}

// Short loose fibres above a break. Keep the stained bark beneath them.
for(const [x,y,t,h,w] of [[0,.02,-.27,.93,.118],[.17,.11,.21,.6,.089],[-.17,-.05,-.36,.53,.084],[.01,-.12,.06,.71,.077]])
  tube("splint",[[x,y,-.18,w*1.22],[x+t*.59,y,h*.71,w*.73],[x+t,y+.05,h,.009]],4);
save("splinters",25);
for(const s of [-1,1])
  tube("wood",[[s*.19,-.79,-.08,.087],[s*.24,-.22,.03,.146],[s*.23,.26,.08,.134],[s*.13,.7,-.06,.08]]);
tube("dark",[[0,-.8,-.04,.04],[0,0,-.043,.16],[0,.7,-.06,.06]],4);
save("seam",18);
tube("rusty",[[.03,-.83,-.064,.068],[.08,-.32,-.064,.126],[-.04,.04,-.067,.106],[.09,.61,-.063,.151],[-.02,.92,-.053,.06]]);
save("spill",21);
loft("amber",[[-.094,.12],[.025,.205],[.174,.159,-.024],[.239,.074,-.057]],6,.28);
save("amber",42);
const path=[[-.09,0,-.035,.045],[-.056,0,.136,.025]];
for(let j=0;j<9;j++) {
  const t=-1.54+j*.702,r=.125-j*.0105;
  path.push([.026+r*cos(t),0,.345+r*sin(t),.03-.0014*j]);
}
tube("leaf",path,4);
leaf("moss",[-.05,.006,.117],[-.184,0,.299],.068,.025);
leaf("leaf",[-.079,.004,.065],[.167,.01,.183],.061,-.037);
leaf("leaf",[-.069,-.008,.04],[-.238,-.05,.119],.04,.032);
save("bast",48);

// A split moult. Raised rust margins, open dark interior, one broken horn.
for(const s of [-1,1]) {
  const rows=[[-.72,.23,.09],[-.25,.57,.45],[.32,.54,.48],[.70,.26,.18]].map(([y,w,h])=>
    [[0,1],[.48,.97],[.93,.59],[1.12,-.28]].map(([x,z])=>[s*(x*w+.065),y,z*h-.027]));
  for(let i=1;i<rows.length;i++)for(let j=0;j<3;j++){
    const a=rows[i-1],b=rows[i];
    let ring=[a[j],a[j+1],b[j+1],b[j]];
    if(s<0)ring.reverse();
    quad(j?"shell":"rusty",...ring);
    quad("dark",...ring.reverse());
  }
  tube("shell",[[s*.43,.48,.04,.16],[s*.32,.75,.19,.12],[s*.31,.97,.211,.085],[s*.14,1.19,s>0?.33:.185,.02]],5);
}
for(const y of [.6,.79,.96])tube("dark",[[-.25,y,-.04,.079],[0,y,.10,.079],[.25,y,-.04,.068]],4);
const spine=[[-1.68,-.46,-.08,0],[-1.23,-.52,.25,.49],[-.69,-.61,.62,.68],
  [.03,-.56,.74,.72],[.59,-.41,.63,.54],[1.11,-.18,.27,.39],[1.38,.13,0,0]];
for(const s of [-1,1]){
  const ribs=spine.map(([x,y,z,w])=>[[x,y,z],[x+.07,y+s*w*.62,z-.16*w],[x+.13,y+s*w,z-w*(s===1?.48:1.26)]]);
  for(let i=1;i<ribs.length;i++)for(let j=0;j<2;j++){
    const a=ribs[i-1],b=ribs[i],q=[a[j],b[j],b[j+1],a[j+1]];
    if(s<0)q.reverse();
    quad("rusty",...q);quad("wood",...q.reverse());
  }
}
tube("bone",spine.map(([x,y,z])=>[x,y,z,.041]),4);
save("moult",15);

// Scale transition from a low cushion to stalks that hide the horizon.
for(let i=0;i<6;i++) {
  const th=tau*i/5,x=i<5?.48*cos(th):0,y=i<5?.48*sin(th):0;
  const h=i<5?range(.19,.39):.52,w=range(.33,.56);
  loft("moss",[[-.47,w*.52,x,y],[.03,w,x,y],[h*.77,.76*w,x,y],[h,w*.34,x,y]],5,th);
  for(let k=0;k<4;k++){
    const t=th+k*1.64,u=cos(t),v=sin(t);
    leaf(k%2?"moss":"leaf",[x+.112*u,y+.112*v,h*.46],[x+u*.36,y+v*.36,h+range(.04,.31)],.097,.04);
  }
}
save("tuft",16);
for(const [x,y,h,dx,dy] of [[-.35,.2,2.52,-.41,.16],[.12,-.1,3.8,.46,-.22],[.44,.35,1.94,.18,.38],[-.28,-.43,3.24,-.13,-.39]]){
  const a=x+dx,b=y+dy;
  tube("stalk",[[x,y,-.26,.105],[x-dx*.39,y-dy*.31,h*.49,.063],[x+dx*.13,y+dy*.14,h*.92,.047],[a,b,h,.038]]);
  tube("pod",[[a-dx*.23,b-dy*.23,h-.027,.053],[a+dx*.48,b+dy*.48,h-.007,.141],
    [a+dx,b+dy,h-.166,.117],[a+dx*1.16,b+dy*1.16,h-.278,.026]]);
  for(const s of [-1,1])leaf("leaf",[x,y,.11],[x+s*.43,y+.09,.95+h*.07],.16,-s*.093);
}
save("stalks",14);
for(const [x,y,h,r] of [[0,0,.68,.33],[.33,.14,.38,.195],[-.29,.17,.22,.134],[.15,-.35,.27,.11]]){
  tube("bone",[[x+.04,y,-.17,r*.31],[x-.04,y,h*.42,r*.19],[x,y,h,r*.13]]);
  loft("*88ffe1",[[h-r*.09,r*.42,x,y],[h,r,x,y],[h+.115*r,.97*r,x,y]],7);
  loft("sea",[[h+.08*r,r,x,y],[h+r*.52,r*.68,x-.028,y],[h+r*.65,.24*r,x-.035,y]],7);
}
save("caps",29);

// Separate lobes curl out from the same centre. Dark reverse, pale growing edge.
for(let i=0;i<12;i++){
  const angle=i*tau/7+(i>=7?.25:0);
  const across=(i>=7?.39:.71)*range(.82,1.22),rise=i>=7?.07:0,curl=range(.02,.13);
  const rows=[[.04,.18,-.099],[.53,.43,.09+rise],[.92,.49,.07+rise+curl],[1,.45,.107+rise+curl]].map(
    ([r,w,z])=>[-1,0,1].map(j=>{
      const a=angle+w*j,d=r*across*(j===0?.91:1);
      return [cos(a)*d,sin(a)*d,z+.052*j*j];
    }));
  for(let k=0;k<3;k++)for(let j=0;j<2;j++){
    const a=rows[k],b=rows[k+1],q=[a[j],b[j],b[j+1],a[j+1]];
    quad(k===2?"edge":"lichen",...q);quad("underside",...q.reverse());
  }
}
save("lichen",21);
loft("moss",[[-.03,.04],[.058,.131],[.117,.14]],5);
loft("sea",[[.08,.089],[.155,.165],[.266,.117,-.012],[.323,.036,-.025]]);
for(const s of [-1,1])leaf("leaf",[s*.055,-.074,.032],[s*.196,-.06,.239],.045,s*.027);
tube("gold",[[-.02,0,.31,.034],[-.065,0,.388,.022],[.013,0,.46,.009]],4);
leaf("moss",[-.047,.002,.405],[.13,.021,.427],.051,-.024);
save("seed",48);

loft("violet",[[0,.054,-.034],[.08,.122,-.034],[.18,.119,-.034],[.268,.038,-.034]],7);
loft("shell",[[.03,.037,.075],[.113,.088,.075],[.199,.035,.075]],6);
tube("rusty",[[-.11,.048,.095,.024],[-.026,.058,.051,.035],[.095,.046,.044,.036],[.148,0,.183,.027],[.115,0,.272,.017]]);
save("bolt_gland",65);

loft("wood",[[-.057,.194],[.128,.11],[.232,.202]],7);
loft("rusty",[[.18,.166],[.219,.226],[.264,.205]],7);
loft("gold",[[.253,.213],[.269,.207],[.27,.18]],7);
loft("sea",[[.267,.183],[.274,.18]],7);
for(let i=0;i<4;i++){
  const a=tau*(i+.5)/4;
  tube("wood",[[.17,.124,.042],[.047,.191,.062],[-.018,.289,.016]].map(([z,r,w])=>[r*cos(a),r*sin(a),z,w]),4);
}
for(const k of [-1,1]){
  tube("wood",[[k*.085,0,.035,.079],[k*.229,0,.205,.054],[k*.21,.03,.371,.044]]);
  tube("bone",[[k*.212,.03,.354,.046],[k*.17,.024,.431,.032],[k*.103,.02,.453,.007]],4);
  leaf("moss",[k*.186,0,.19],[k*.34,.018,.299],.052,-.03*k);
}
loft("*ffa449",[[.27,.042],[.294,.05],[.314,.022]],5);
save("graft",53);

// W2. Keep the wide broken brim and narrow the coat at the belt.
for(const s of [-1,1]){
  const x=s*.127;
  loft("dark",[[0,.079,x,-.044,1.3],[.065,.104,x,-.047,1.32],[.125,.089,x,0,1.03],[.265,.08,x]],7);
  loft("gold",[[.129,.09,x],[.158,.087,x]],7);
}
loft("felt",[[.177,.393,0,.052,.83,.048],[.239,.375,0,.044,.84,.042],
  [.481,.247,0,0,.89],[.641,.205],[.838,.278,0,.009,.87],[.928,.214]],10);
loft("gold",[[.189,.398,0,.052,.83,.048],[.212,.394,0,.052,.84,.048]],10);
loft("leather",[[.581,.23],[.663,.224]],10);
loft("gold",[[.573,.018,0,-.224],[.622,.049,0,-.224],[.666,.018,0,-.224]],6);
loft("felt",[[.887,.186],[1.034,.23],[1.193,.258],[1.35,.175]],9);
loft("hood",[[.934,.147,0,-.126,.65],[1.094,.202,0,-.124,.69],[1.247,.184,0,-.094,.77]],8);
for(const s of [-1,1]){
  const z=s===1?0:.061,y=s===1?-.033:-.159;
  tube("felt",[[s*.21,.002,.878,.081],[s*.282,y*.47,.762+z*.5,.107],[s*.35,y,.588+z,.132]],7);
  tube("gold",[[s*.337,y*.9,.611+z,.134],[s*.365,y,.566+z,.138]],7);
  tube("dark",[[s*.349,y,.585+z,.094],[s*.373,y-.032,.491+z,.10],[s*.371,y-.051,.438+z,.055]],7);
  loft("*ff993b",[[1.024,.003,s*.073,-.258],[1.06,.021,s*.073,-.258],[1.105,.005,s*.073,-.258]],5);
}
// Left hip, offset far enough to read behind the sleeve.
tube("leather",[[.202,.059,.648,.042],[.35,.16,.442,.039]],4);
loft("leather",[[.238,.066,.379,.125],[.28,.136,.37,.11,.84],[.459,.14,.369,.111,.87],[.51,.113,.36,.111,.81]],7);
loft("wood",[[.38,.149,.369,.116,.92],[.474,.147,.366,.112,.92],[.506,.125,.36,.11,.9]],7);
loft("gold",[[.357,.019,.448,.209],[.389,.034,.448,.209],[.423,.014,.448,.209]],6);
loft("felt",[[1.212,.542,0,0,.889,.042],[1.238,.568,0,0,.903,.047],
  [1.315,.286,0,0,.943,.015],[1.44,.224,-.024],[1.605,.15,-.075],
  [1.744,.078,-.151,.017],[1.767,.008,-.348,.027]],10);
loft("ribbon",[[1.307,.303,-.003,0,.946,.015],[1.374,.267,-.016,0,.974,.009]],10);
tube("gold",[[-.348,.027,1.766,.006],[-.348,.027,1.626,.005]],4);
loft("*ff9336",[[1.54,.004,-.348,.027],[1.591,.039,-.348,.027],[1.651,.005,-.348,.027]],6);
save("wick",38);

tube("wood",[[0,0,-.21,.028],[.015,.016,.213,.023],[0,0,.51,.035]],6);
for(const s of [-1,1])
  tube("leather",[[0,0,.408,.035],[s*.075,0,.485,.021],[s*.096,0,.567,.005]],5);
for(const z of [-.128,.134,.366,.402])loft("gold",[[z,.037],[z+.019,.037]],6);
loft("*ff953a",[[.471,.012],[.542,.061],[.643,.006,-.025]],6);
save("ash_wand",55);
