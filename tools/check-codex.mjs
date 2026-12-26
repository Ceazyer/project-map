// Smoke test the installed Codex MCP client without starting a model turn.
// Requires Node 22+ and the local Codex CLI. Default run only reads the map.
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import assert from "node:assert/strict";

const root = fileURLToPath(new URL("../", import.meta.url));
export async function withProjectMap(test) {
  const server = "project-map";
  const proc = spawn("codex", ["app-server", "--stdio"], {
    cwd: root, windowsHide: true, stdio: ["pipe","pipe","ignore"]
  });
  let serial = 0;
  const pending = new Map();
  function fail(error) {
    for (const request of pending.values()) request.reject(error);
    pending.clear();
  }
  proc.once("error",fail);
  proc.once("exit",code => fail(new Error("Codex app-server exited: " + code)));
  proc.stdin.on("error",fail);
  const send = value => proc.stdin.write(JSON.stringify(value)+"\n");
  const lines=createInterface({input:proc.stdout});
  lines.on("line",line=>{
    const message=JSON.parse(line);
    if (message.method || message.id == null) return;
    const request=pending.get(message.id);
    if (!request) return;
    pending.delete(message.id);
    if (message.error) request.reject(new Error(message.error.message));
    else request.resolve(message.result);
  });
  async function rpc(method,params){
    const id=++serial;
    const timeout=setTimeout(()=>pending.get(id)?.reject(new Error("Timeout: "+method)),150000);
    try {
      return await new Promise((resolve,reject)=>{
        pending.set(id,{resolve,reject});
        send({id,method,params});
      });
    }finally{ clearTimeout(timeout);pending.delete(id); }
  }
  try{
    await rpc("initialize",{clientInfo:{name:"project_map_check",title:"Project Map",version:"0.4.0"},capabilities:{experimentalApi:true}});
    send({method:"initialized"});
    const {thread}=await rpc("thread/start",{cwd:root,ephemeral:true});
    const threadId=thread.id;
    let service;
    for(let i=0;i<20;i++){
      const status=await rpc("mcpServerStatus/list",{threadId,serverName:server});
      service=status.data.find(s=>s.name===server);
      if(service && (service.runtimeStatus==="connected" || service.toolsError || Object.keys(service.tools).length))break;
      await delay(350);
    }
    assert.ok(service,"Project Map registration not found in this project");
    if(service.toolsError) throw new Error(service.toolsError);
    const names=Object.keys(service.tools);
    console.log("Codex MCP",service.runtimeStatus,names.join(", "));
    for(const name of ["get_project","get_node","get_next_task","create_node","update_node","list_models","generate_code","review_code","cross_review","build_brief"])assert.ok(names.includes(name),name);
    async function call(tool,args={}){
      const result=await rpc("mcpServer/tool/call",{threadId,server,tool,arguments:args});
      if(result.isError)throw new Error(result.content[0].text);
      return result.structuredContent??JSON.parse(result.content[0].text);
    }
    const overview=await call("get_project");
    assert.equal(resolve(overview.base_dir).toLowerCase(),resolve(root).toLowerCase());
    return await test(call,overview);
  }finally{
    proc.stdin.end();
    const kill=setTimeout(()=>proc.kill(),1800);
    kill.unref();
  }
}
if (resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await withProjectMap(async (call,overview)=>{
    const next=await call("get_next_task");
    const id=next.node?.id??overview.nodes[0]?.id;
    const detail=id && await call("get_node",{id});
    console.log({project:overview.project,modules:overview.matches,source:next.source,id,title:detail?.node.title});
  });
}
