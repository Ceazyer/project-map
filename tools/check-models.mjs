// Local-only integration test. No real model calls or changes to the development map.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtemp, readFile, writeFile, rm } from "node:fs/promises";
import { createInterface } from "node:readline";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { once } from "node:events";
const root=fileURLToPath(new URL("../",import.meta.url));
const dir=await mkdtemp(join(tmpdir(),"pmap-model-"));
const map=join(dir,"sample.pmap");
const original=await readFile(join(root,"ProjectMap.pmap"));
await writeFile(map,original);
const received=[];
const server=createServer(async (req,res)=>{
  let raw="";
  for await(const chunk of req)raw+=chunk;
  received.push({path:req.url,raw});
  const {model,messages}=JSON.parse(raw);
  const text=messages[1].content;
  if (text==="redirect"){
    res.writeHead(307,{location:"/other"});res.end();return;
  }
  if (text==="malformed"){res.end("bad json");return;}
  if (text==="partial" && model==="model-b"){
    res.writeHead(429);res.end("private debug information");return;
  }
  if (text==="large"){res.end("x".repeat(2100000));return;}
  res.end(JSON.stringify({choices:[{message:{content:"response from "+model},finish_reason:"stop"}]}));
});
server.listen(0,"127.0.0.1");await once(server,"listening");
const url="http://127.0.0.1:"+server.address().port+"/v1/chat/completions";
await writeFile(join(dir,"models.json"),JSON.stringify(["a","b","c"].map(s=>({model:"model-"+s,url,mcp:s!=="c"}))));
const proc=spawn(join(root,"release","project-map-mcp.exe"),["--map",map],{windowsHide:true,env:{...process.env,PROJECT_MAP_HOME:dir}});
const lines=createInterface({input:proc.stdout})[Symbol.asyncIterator]();
let id=0;
async function rpc(method,params){
  proc.stdin.write(JSON.stringify({jsonrpc:"2.0",id:++id,method,params})+"\n");
  const message=JSON.parse((await lines.next()).value);
  assert.equal(message.id,id);
  assert.ok(message.result);return message.result;
}
const call=(name,args={})=>rpc("tools/call",{name,arguments:args});
try{
  await rpc("initialize",{protocolVersion:"2025-06-18"});
  const {revision,models}= (await call("list_models")).structuredContent;
  assert.equal(models.length,2);
  const input={slot:1,revision,input:"synthetic sample"};
  for(const args of [{slot:3},{revision:"stale"},{url:"http://localhost"},{slot:0},{input:""}]){
    assert.ok((await call("generate_code",{...input,...args})).isError);
  }
  assert.ok((await call("cross_review",{...input,second:1})).isError);
  assert.equal(received.length,0);
  for(const tool of ["generate_code","review_code"]){
    const result=(await call(tool,input)).structuredContent;
    assert.ok(result.untrusted);assert.equal(result.text,"response from model-a");
  }
  const pair=(await call("cross_review",{...input,second:2})).structuredContent;
  assert.ok(pair.complete);
  assert.deepEqual(pair.reviews.map(r=>r.text),["response from model-a","response from model-b"]);
  const bodies=received.slice(-2).map(r=>JSON.parse(r.raw).messages);
  assert.deepEqual(...bodies);
  assert.equal(bodies[0][1].content,input.input);
  assert.ok(!JSON.stringify(bodies).includes("Project Map"));
  const partial=(await call("cross_review",{...input,input:"partial",second:2})).structuredContent;
  assert.equal(partial.complete,false);assert.match(partial.reviews[1].error,/429/);
  assert.ok(!JSON.stringify(partial).includes("private debug"));
  for(const text of ["redirect","malformed","large"]){
    assert.ok((await call("review_code",{...input,input:text})).isError);
  }
  assert.equal(received.length,9);
  assert.ok(received.every(r=>r.path==="/v1/chat/completions"));
  assert.deepEqual(await readFile(map),original);
  console.log("PASS MCP permission, stale revision, code, independent reviews, partial 429, redirect, bad JSON, response limit, unchanged map");
}finally{
  proc.stdin.end();server.close();
  await rm(dir,{recursive:true,force:true});
}
