const V=require('./volley.js'),src=require('fs').readFileSync(__dirname+'/../game/player.vol','utf8'),c=require('./checks.js')(V,src);
const r=c.run();for(const x of r)console.log(x.ok?'ok  ':'FAIL',x.name,'->',x.detail);
console.log(r.filter(x=>x.ok).length+'/'+r.length);
for(const hz of[30,60,120,240]){const w=new V.World(src,{hz}),a=w.spawn('Player','A');let t=0;for(let i=0;i<hz*1.5;i++){w.tick({jump:i==2});t=Math.max(t,w.lookup(w.lookup(a).f.body).pos[1])}console.log(hz+' Hz jump apex',t.toFixed(3))}
let t=performance.now();for(let i=0;i<200;i++)V.compile(src);console.log('compile ms',((performance.now()-t)/200).toFixed(3));
const w=new V.World(src,{maxTasks:2000});for(let i=0;i<1000;i++)w.spawn('Player','P'+i);w.tick({});t=performance.now();for(let i=0;i<120;i++)w.tick({x:1,jump:i%40==0,dash:i%50==0});console.log('1000 players, ms per tick',((performance.now()-t)/120).toFixed(2));
// malformed input must always give a clean diagnostic
let bad=0,n=0;const toks=src.split(/(\s+|\b)/);let q=11;const R=m=>(q=q*48271%2147483647)%m;for(let i=0;i<20000;i++){const u=toks.slice();for(let j=0;j<1+R(3);j++){const p=R(u.length);R(2)?u.splice(p,1):u[p]=toks[R(toks.length)]}try{V.compile(u.join(''))}catch(e){n++;if(!(e instanceof V.VolleyError)){bad++;if(bad<6)console.log('CRASH',e.stack.split('\n').slice(0,3).join(' | '))}else if(!e.line)bad++}}console.log('fuzz rejected',n,'crashes or no line',bad);
