// Independent arithmetic reference, not a binding to the Rust solver.
const run=(v)=>{
let total=v.reduce((x,y)=>x+y), moves=0;
for(let r=0;r<1024;r++){
let prev=moves;
for(let x=0;x<v.length;x++){
if(!v[x])continue;
let a=x,b=x,k=0
for(let d=0;d<4;d++){
let y=x+([1,0,-1,0][(r+x+d)%4]);
if(v[y]<v[b]) b=y
}
k=Math.floor((v[x]-v[b])/2)
if(!k){
b=x;let q=[x],seen=new Set(q);
outer:for(let i=0;i<q.length;i++)for(let y of [q[i]+1,q[i]-1]){
if(seen.has(y)||v[y]===undefined)continue;
if(v[y]>v[a])a=y
if(v[y]<v[b])b=y
if(v[a]-v[b]>=2){k=1;break outer}
if(v[y]&&q.length<192){q.push(y);seen.add(y)}
}
}
if(k){let energy=v[a]**2+v[b]**2;v[a]-=k;v[b]+=k;moves++;if(v[a]**2+v[b]**2>=energy||v[a]<0||v[b]>8||v.reduce((x,y)=>x+y)!==total)throw Error()}
}
if(prev==moves)return {v,moves,r}
}
throw Error()
};
let bad=0,moves=0,max=0;
for(let i=0;i<6561;i++){
 const t=run([0,1,2,3].map(j=>Math.floor(i/9**j)%9));
 moves+=t.moves;max=Math.max(max,t.r);
 if(Math.max(...t.v)-Math.min(...t.v)>1)bad++;
}
if(bad)throw Error('unstable');
console.log({bad,moves,max});
for(const v of [[8,7,6],[8,7,6,5,4,3,2,1,0],[8,...Array(94).fill(7),6]]){
 const t=run(v);
 if(new Set(t.v).size!==1)throw Error('stairs');
 console.log(t.v.length,t.v[0],t.moves);
}

function vessel(blocked,denied){
 const cells=new Map([['0,0',8],['2,0',6],['0,-1',8],['1,-1',8],['2,-1',8]]);
 if(blocked)cells.delete('1,-1');
 const queue=[[0,0]],seen=new Set(['0,0']);
 for(const [x,y] of queue)for(const [a,b] of [[x+1,y],[x-1,y],[x,y-1],[x,y+1]]){
   const key=a+','+b;
   if(!cells.has(key)||seen.has(key)||(denied&&key==='1,-1'))continue;
   if(b===0&&cells.get(key)<=6)return true;
   seen.add(key);queue.push([a,b]);
 }
 return false;
}
if(!vessel(false,false)||vessel(true,false)||vessel(false,true))throw Error('bridge');
console.log('connected / wall / denied OK');

// 0.3.0: executable reference for the full/empty policy and scheduler.
// This checks the model and source wiring, not the Horizon executable.
const assert=require('node:assert/strict'), fs=require('node:fs');
const file=p=>fs.readFileSync(__dirname+'/'+p,'utf8');
const slot=file('src/loops/finite.rs'), lib=file('src/lib.rs');
assert.equal((slot.match(/LoopFlow::Continue/g)||[]).length,1);
assert.ok(slot.includes('_ => return LoopFlow::Continue'));
assert.ok(lib.includes('Flow::Cancel') && /fn fluid_tick[\s\S]*?pending::push[^;]+;\s*Flow::Cancel/.test(lib));
assert.ok(file('horizon-mod.toml').includes('::tick_scheduled_fluids'));
assert.ok(file('src/loops/wake.rs').includes('ScheduleResult::MissingChunk'));
assert.equal((slot.match(/schedule_fluid\(/g)||[]).length,(slot.match(/ScheduleResult::MissingChunk/g)||[]).length);
for(const name of ['kelp','kelp_plant','tall_seagrass','seagrass'])
 assert.ok(file('src/cells.rs').includes('"minecraft:'+name+'"'));
function transfer(src,dst,down,open) {
 let a=src==='wet'?8:src,b=dst==='dry'?0:dst;
 let q=0;
 if(open && a>b){
   if(dst==='dry') q=down&&a===8?8:0;
   else if(src==='wet') q=b===0?8:0;
   else q=down?Math.min(a,8-b):Math.floor((a-b)/2);
 }
 const result=[a-q,b+q];
 assert.equal(result[0]+result[1],a+b);
 assert.ok(result.every(x=>x>=0&&x<=8));
 if(src==='wet') assert.ok([0,8].includes(result[0]));
 if(dst==='dry') assert.ok([0,8].includes(result[1]));
 if(!open) assert.equal(q,0);
 return result;
}
let cases=0;
for(const a of [1,2,3,4,5,6,7,8,'wet'])
 for(const b of [0,1,2,3,4,5,6,7,8,'dry'])
  for(const down of [true,false]) for(const open of [true,false]){
    transfer(a,b,down,open);cases++;
  }
assert.deepEqual(transfer(8,0,false,true),[4,4]);
assert.deepEqual(transfer(8,'dry',true,true),[0,8]);
assert.deepEqual(transfer(7,'dry',true,true),[7,0]);
assert.deepEqual(transfer('wet',0,false,true),[0,8]);
assert.deepEqual(transfer('wet',3,false,true),[8,3]);
// Two simulated chunks. The right side gains a tick container later than
// the block data. Only wakeups drive the channel, never a full-grid sweep.
function channel(availableAt){
 const v=[8,8,0,0],pending=new Set([1]);let writes=0;
 for(let t=0;t<300 && pending.size;t++){
   const i=pending.values().next().value;pending.delete(i);
   let changed=false;
   for(const j of [i+1,i-1]){
     if(j<0||j>=v.length)continue;
     if(j>=2&&t<availableAt){pending.add(i);continue;}
     const [a,b]=transfer(v[i],v[j],false,true);
     if(v[i]===a)continue;
     v[i]=a;v[j]=b;writes++;changed=true;
     for(const k of [i-1,i,i+1,j-1,j,j+1])if(v[k])pending.add(k);
     break;
   }
   if(!changed && t>=availableAt && v.every(x=>x>0)){
     const hi=v.indexOf(Math.max(...v)),lo=v.indexOf(Math.min(...v));
     if(v[hi]-v[lo]>=2){v[hi]--;v[lo]++;pending.add(hi);pending.add(lo);}
   }
   if(t<availableAt)assert.deepEqual(v,[8,8,0,0]);
   assert.equal(v.reduce((x,y)=>x+y),16);
 }
 assert.ok(writes>0 && pending.size===0);
 assert.ok(v.every(x=>x>0));
 return v;
}
assert.deepEqual(channel(80),channel(0));
assert.deepEqual(channel(80),[4,4,4,4]);
console.log({cases,queueResume:channel(80),wiring:'OK'});
