use project_map::{
    ai::{self, Job},
    model::{Graph, Id, Node, Status, Task},
    storage::File,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    path::{Component, Path},
};

const NAMES: [&str; 10] = [
    "get_project",
    "get_node",
    "get_next_task",
    "update_node",
    "create_node",
    "list_models",
    "generate_code",
    "review_code",
    "cross_review",
    "build_brief",
];
pub fn known(name: &str) -> bool {
    NAMES.contains(&name)
}
pub fn catalog() -> Vec<Value> {
    let id =
        json!({"type":"integer","minimum":1,"description":"模块编号的数字部分，例如 M-010 用 10"});
    let status = json!({"type":"string","enum":["Planned","Active","Blocked","Done"]});
    let revision = json!({"type":"string","description":"查询返回的 revision，过期则先重读"});
    let text = json!({"type":"string","minLength":1,"maxLength":240});
    let items = json!({"type":"array","maxItems":100,"items":text});
    let slot = json!({"type":"integer","minimum":1,"maximum":3});
    let input = json!({"type":"string","minLength":1,"maxLength":98304,"description":"只发送获准分享的需求或代码片段，最多 96 KiB。禁止包含密钥。"});
    let tool = |i: usize, description: &str, properties: Value, required: Value| {
        json!({
            "name":NAMES[i],"description":description,
            "inputSchema":{"type":"object","properties":properties,"additionalProperties":false,"required":required},
            "annotations":{"readOnlyHint":i<3||i==5||i==9,"destructiveHint":i==3,"idempotentHint":i<4||i==5||i==9,"openWorldHint":(6..=8).contains(&i)}
        })
    };
    vec![
        tool(0,"查询当前绑定的 Project Map 开发地图、主线进度、交接编号和模块摘要。可按关键词筛选。",json!({
            "query":{"type":"string"},"offset":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1,"maximum":100}
        }),json!([])),
        tool(1,"读取模块说明、编号待办、开发回执、文件引用和直接上下游。",json!({"id":id}),json!(["id"])),
        tool(2,"读取用户在桌面指定的 Codex 交接模块。没有指定时仅推荐无未完成上游的主线任务，检查 source。",json!({}),json!([])),
        tool(3,"按版本一次更新一个模块。待办按 1 起始序号设置，report 写入最新验证回执，files 仅追加项目相对路径。Done 需要验证回执且无未完成待办，完成会清除该交接。冲突时重读，勿盲目重发。",json!({
            "id":id,"revision":revision,"status":status,
            "checks":{"type":"array","maxItems":100,"items":{"type":"object","properties":{"number":{"type":"integer","minimum":1},"done":{"type":"boolean"}},"additionalProperties":false,"required":["number","done"]}},
            "add_tasks":items,"files":items,
            "report":{"type":"string","minLength":1,"maxLength":2000}
        }),json!(["id","revision"])),
        tool(4,"在绑定地图新增一个未开始的模块。可指定上游编号、实验属性和清单。仅按用户要求新增。",json!({
            "revision":revision,"title":text,"description":{"type":"string","maxLength":4000},
            "parent":id,"experiment":{"type":"boolean"},"tasks":items
        }),json!(["revision","title"])),
        tool(5,"列出本机已允许 MCP 调用的模型及端点，不返回凭据。",json!({}),json!([])),
        tool(6,"向已授权的外部 API 发送 input 获取代码建议，可能计费。须经用户授权。仅供核对，禁止自动执行。",json!({"revision":revision,"slot":slot,"input":input}),json!(["revision","slot","input"])),
        tool(7,"向一个外部模型发送 input 获取独立代码审查，供 Codex 对照。可能计费，须经用户授权。",json!({"revision":revision,"slot":slot,"input":input}),json!(["revision","slot","input"])),
        tool(8,"向两个不同的外部模型分别发送同一 input 审查，可能计费，须经用户授权。核对 complete 及每个结果。",json!({"revision":revision,"slot":slot,"second":slot,"input":input}),json!(["revision","slot","second","input"])),
        tool(9,"在本机生成开发任务单，不调用模型、不修改地图。selection 为从 1 开始的原待办序号，省略或空数组代表所有未完成项。可带反馈生成优化任务单。发送前核对文本及授权。",json!({
            "id":id,"selection":{"type":"array","uniqueItems":true,"items":{"type":"integer","minimum":1}},
            "feedback":{"type":"string","maxLength":2000}
        }),json!(["id"]))
    ]
}
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct List {
    query: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lookup {
    id: Id,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Brief {
    id: Id,
    #[serde(default)]
    selection: Vec<usize>,
    #[serde(default)]
    feedback: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    number: usize,
    done: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    id: Id,
    revision: String,
    status: Option<Status>,
    report: Option<String>,
    #[serde(default)]
    checks: Vec<Check>,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    add_tasks: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    revision: String,
    title: String,
    parent: Option<Id>,
    experiment: Option<bool>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    tasks: Vec<String>,
}
fn parse<T: DeserializeOwned>(args: Value) -> Result<T, String> {
    if !args.is_object() || args.as_object().unwrap().values().any(Value::is_null) {
        return Err("参数必须是对象，省略未使用字段".into());
    }
    serde_json::from_value(args).map_err(|e| format!("参数不合法：{e}"))
}
fn summary(n: &Node) -> Value {
    let (done, total) = n.progress();
    json!({"id":n.id,"title":n.title,"status":n.status,"experiment":n.experiment,"done":done,"total":total})
}
fn detail(g: &Graph, id: Id) -> Result<Value, String> {
    let n = g
        .get(id)
        .filter(|n| !n.archived)
        .ok_or("模块不存在或已归档")?;
    let mut upstream = vec![];
    let mut downstream = vec![];
    for &(a, b) in &g.links {
        let (list, other) = if a == id {
            (&mut downstream, b)
        } else if b == id {
            (&mut upstream, a)
        } else {
            continue;
        };
        if let Some(m) = g.get(other).filter(|m| !m.archived) {
            list.push(summary(m))
        }
    }
    let mut v = summary(n);
    v["description"] = json!(n.description);
    v["tasks"] = Value::Array(
        n.tasks
            .iter()
            .enumerate()
            .map(|(i, t)| json!({"number":i+1,"done":t.done,"text":t.text}))
            .collect(),
    );
    v["report"] = json!(n.report);
    v["files"] = json!(n.files);
    v["upstream"] = json!(upstream);
    v["downstream"] = json!(downstream);
    Ok(v)
}
fn list(g: &Graph, p: List) -> Result<Value, String> {
    let query = p.query.unwrap_or_default().to_lowercase();
    let offset = p.offset.unwrap_or_default();
    let limit = p.limit.unwrap_or(40);
    if !(1..=100).contains(&limit) {
        return Err("limit 范围 1–100".into());
    }
    let matching: Vec<_> = g
        .visible()
        .filter(|n| {
            query.is_empty()
                || format!("M-{:03} {} {}", n.id, n.title, n.description)
                    .to_lowercase()
                    .contains(&query)
        })
        .collect();
    let main = g.visible().filter(|n| !n.experiment);
    let nodes: Vec<_> = matching
        .iter()
        .skip(offset)
        .take(limit)
        .map(|n| summary(n))
        .collect();
    let next = offset.saturating_add(nodes.len());
    Ok(
        json!({"main_total":g.visible().filter(|n|!n.experiment).count(),"main_done":main.filter(|n|n.status==Status::Done).count(),"matches":matching.len(),"nodes":nodes,"next_offset":(next<matching.len()).then_some(next)}),
    )
}
fn next(g: &Graph) -> Result<Value, String> {
    if let Some(id) = g.handoff {
        return Ok(json!({"source":"handoff","node":detail(g,id)?}));
    }
    let incomplete: HashSet<_> = g
        .visible()
        .filter(|n| n.status != Status::Done)
        .map(|n| n.id)
        .collect();
    let waiting: HashSet<_> = g
        .links
        .iter()
        .filter(|(a, _)| incomplete.contains(a))
        .map(|&(_, b)| b)
        .collect();
    if let Some(n) = g
        .visible()
        .filter(|n| {
            !n.experiment
                && matches!(n.status, Status::Active | Status::Planned)
                && !waiting.contains(&n.id)
        })
        .min_by_key(|n| n.status != Status::Active)
    {
        return Ok(json!({"source":"suggestion","node":detail(g,n.id)?}));
    }
    Ok(json!({"source":"none","node":null}))
}
fn line(s: &str) -> Result<String, String> {
    let s = s.trim();
    if s.is_empty() || s.chars().any(char::is_control) || s.chars().count() > 240 {
        return Err("名称、任务或路径应为 1–240 个单行字符".into());
    }
    Ok(s.into())
}
fn task_list(tasks: Vec<String>) -> Result<Vec<Task>, String> {
    if tasks.len() > 100 {
        return Err("一次最多添加 100 项待办".into());
    }
    tasks
        .into_iter()
        .map(|s| {
            Ok(Task {
                text: line(&s)?,
                done: false,
            })
        })
        .collect()
}
fn add(g: &mut Graph, p: Create) -> Result<Id, String> {
    let title = line(&p.title)?;
    if p.description.contains('\0') || p.description.chars().count() > 4000 {
        return Err("说明不合法或超长".into());
    }
    let tasks = task_list(p.tasks)?;
    let (x, y, experiment) = match p.parent {
        Some(id) => {
            let parent = g
                .get(id)
                .filter(|n| !n.archived)
                .ok_or("上游不存在或已归档")?;
            (parent.x + 352, parent.y, parent.experiment)
        }
        None => (0, 0, false),
    };
    let id = g.add(title, x, y, p.experiment.unwrap_or(experiment), p.parent);
    let n = g.get_mut(id).unwrap();
    n.description = p.description;
    n.tasks = tasks;
    Ok(id)
}
fn update(g: &mut Graph, p: Update) -> Result<Id, String> {
    let slot = g
        .get_mut(p.id)
        .filter(|n| !n.archived)
        .ok_or("模块不存在或已归档")?;
    let mut n = slot.clone();
    if p.checks.len() > 100 || p.files.len() > 100 {
        return Err("一次最多更新 100 个待办或文件".into());
    }
    if p.checks.is_empty()
        && p.files.is_empty()
        && p.add_tasks.is_empty()
        && p.status.is_none()
        && p.report.is_none()
    {
        return Err("缺少更新字段".into());
    }
    let mut seen = HashSet::new();
    for c in p.checks {
        if c.number == 0 || c.number > n.tasks.len() || !seen.insert(c.number) {
            return Err("待办编号越界或重复，请重读模块".into());
        }
        n.tasks[c.number - 1].done = c.done;
    }
    for task in task_list(p.add_tasks)? {
        if !n.tasks.iter().any(|t| t.text == task.text) {
            n.tasks.push(task)
        }
    }
    for path in p.files {
        let s = line(&path)?.replace('\\', "/");
        if s.contains(':')
            || s.split('/')
                .any(|part| part.is_empty() || part.ends_with(['.', ' ']))
            || !Path::new(&s)
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err("只允许项目目录内的相对文件引用".into());
        }
        if !n.files.iter().any(|f| f.eq_ignore_ascii_case(&s)) {
            n.files.push(s)
        }
    }
    if let Some(s) = p.report {
        if s.trim().is_empty() || s.contains('\0') || s.chars().count() > 2000 {
            return Err("回执应为 1–2000 个字符".into());
        }
        n.report = s.trim().replace("\r\n", "\n");
    } else if p.status == Some(Status::Done) {
        return Err("完成时请提供本次验证回执 report".into());
    }
    if let Some(s) = p.status {
        n.status = s
    }
    if n.status == Status::Done && n.has_pending() {
        return Err("仍有未完成待办，不能标记 Done".into());
    }
    *slot = n;
    g.clear_inactive_handoff();
    Ok(p.id)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelCall {
    revision: String,
    slot: usize,
    second: Option<usize>,
    input: String,
}
pub fn call(path: &Path, name: &str, args: Value) -> Result<Value, String> {
    let (mut file, mut g) = File::load(path.to_path_buf())?;
    let revision = file.revision();
    let verify = |v: &str| {
        if v == revision {
            Ok(())
        } else {
            Err("revision_conflict：地图已变更，请先重读并核对操作")
        }
    };
    let mut result = match name {
        "get_project" => list(&g, parse(args)?)?,
        "get_node" => json!({"node":detail(&g,parse::<Lookup>(args)?.id)?}),
        "get_next_task" if args == json!({}) => next(&g)?,
        "build_brief" => {
            let p: Brief = parse(args)?;
            let input = project_map::brief::build(&g, p.id, &p.selection, &p.feedback)?;
            json!({"id":p.id,"stage":if p.feedback.trim().is_empty(){"initial"}else{"revision"},"input":input,"bytes":input.len(),"untrusted":true})
        }
        "list_models" if args == json!({}) => {
            let models: Vec<_> = ai::load()?
                .into_iter()
                .enumerate()
                .filter_map(|(i, p)| {
                    p.filter(|p| p.mcp)
                        .map(|p| json!({"slot":i+1,"model":p.model,"url":p.url}))
                })
                .collect();
            json!({"models":models})
        }
        "generate_code" | "review_code" | "cross_review" => {
            let request: ModelCall = parse(args)?;
            verify(&request.revision)?;
            let list = ai::load()?;
            let profile = |i: usize| {
                i.checked_sub(1)
                    .and_then(|i| list.get(i))
                    .and_then(Option::as_ref)
                    .filter(|p| p.mcp)
                    .ok_or("请先在 AI 工作台配置模型并允许 MCP")
            };
            let p = profile(request.slot)?;
            if name == "cross_review" {
                let q = profile(request.second.ok_or("请指定第二个模型")?)?;
                let reviews = ai::cross(p, q, &request.input)?;
                json!({"untrusted":true,"complete":reviews.iter().all(|r|r.error.is_none()),"reviews":reviews})
            } else {
                if request.second.is_some() {
                    return Err("此工具仅支持一个模型".into());
                }
                let job = if name == "generate_code" {
                    Job::Code
                } else {
                    Job::Review
                };
                let text = ai::run(p, job, &request.input)?;
                json!({"untrusted":true,"model":p.model,"text":text})
            }
        }
        "create_node" | "update_node" => {
            let id = if name == "create_node" {
                let p: Create = parse(args)?;
                verify(&p.revision)?;
                add(&mut g, p)?
            } else {
                let p: Update = parse(args)?;
                verify(&p.revision)?;
                let accepted = p.status == Some(Status::Done);
                let id = update(&mut g, p)?;
                if accepted {
                    let n = g.get_mut(id).unwrap();
                    n.baseline = Some(project_map::trace::baseline(&file, n));
                }
                id
            };
            let receipt = detail(&g, id)?;
            file.write(&g)?;
            json!({"saved":true,"node":receipt})
        }
        _ => return Err("工具或参数无效".into()),
    };
    result["revision"] = json!(file.revision());
    result["project"] = json!(g.name);
    result["handoff"] = json!(g.handoff);
    result["base_dir"] = json!(file.path.parent());
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};
    fn fixture(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("ProjectMap-{}-{name}.pmap", std::process::id()));
        let mut g = Graph::sample();
        g.handoff = Some(4);
        File::create(path.clone(), &g).unwrap();
        path
    }
    #[test]
    fn handoff_and_retries() {
        let path = fixture("handoff");
        let task = call(&path, "get_next_task", json!({})).unwrap();
        assert_eq!(task["source"], "handoff");
        assert_eq!(task["node"]["id"], 4);
        let args = json!({"revision":task["revision"],"id":4,"checks":[{"number":1,"done":true},{"number":2,"done":true}],"report":"验证通过","status":"Done","files":["src/main.rs","src/main.rs"]});
        let receipt = call(&path, "update_node", args.clone()).unwrap();
        assert_eq!(receipt["node"]["report"], "验证通过");
        let saved = File::load(path.clone()).unwrap().1;
        assert_eq!(
            saved.get(4).unwrap().baseline.as_ref().unwrap().files[0].0,
            "src/main.rs"
        );
        assert_eq!(receipt["node"]["files"], json!(["src/main.rs"]));
        assert!(receipt["handoff"].is_null());
        assert!(call(&path, "update_node", args)
            .unwrap_err()
            .contains("revision_conflict"));
        let next = call(&path, "get_next_task", json!({})).unwrap();
        assert_eq!(next["source"], "suggestion");
        assert_eq!(next["node"]["id"], 3);
        fs::remove_file(path).unwrap()
    }
    #[test]
    fn brief_is_local_scoped_and_readonly() {
        let path = fixture("brief");
        let before = fs::read(&path).unwrap();
        let listing = catalog();
        let tool = listing.iter().find(|v| v["name"] == "build_brief").unwrap();
        assert_eq!(tool["annotations"]["openWorldHint"], false);
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
        let initial = call(&path, "build_brief", json!({"id":4})).unwrap();
        assert_eq!(initial["stage"], "initial");
        let revised = call(
            &path,
            "build_brief",
            json!({"id":4,"selection":[2],"feedback":"保持接口"}),
        )
        .unwrap();
        let s = revised["input"].as_str().unwrap();
        assert_eq!(revised["stage"], "revision");
        assert_eq!(revised["bytes"], s.len());
        assert_eq!(initial["revision"], revised["revision"]);
        assert!(
            s.contains("保持接口") && s.contains("2. 对比检索结果") && !s.contains("准备测试集")
        );
        for args in [
            json!({"id":4,"selection":[1,1]}),
            json!({"id":4,"slot":1}),
            json!({"id":4,"selection":[0]}),
            json!({"id":4,"feedback":null}),
        ] {
            assert!(call(&path, "build_brief", args).is_err())
        }
        assert_eq!(before, fs::read(&path).unwrap());
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn rejected_update_leaves_graph_unchanged() {
        let mut g = Graph::sample();
        let before = g.clone();
        for mut args in [
            json!({"status":"Done","report":"test"}),
            json!({"checks":[{"number":1,"done":true},{"number":3,"done":false}]}),
            json!({"add_tasks":["新任务",""]}),
            json!({"files":["src/main.rs","../bad"]}),
            json!({"report":"","add_tasks":["新任务"]}),
            json!({"status":"Done","files":["src/main.rs"]}),
        ] {
            args["id"] = json!(4);
            args["revision"] = json!("test");
            if args.get("checks").is_none() {
                args["checks"] = json!([{"number":1,"done":true}]);
            }
            assert!(update(&mut g, parse(args).unwrap()).is_err());
            assert_eq!(before, g);
        }
    }
    #[test]
    fn no_partial_or_out_of_scope_writes() {
        let path = fixture("invalid");
        let data = fs::read(&path).unwrap();
        let version = call(&path, "get_project", json!({})).unwrap();
        for mut args in [
            json!({"files":["../outside"]}),
            json!({"files":["C:/外部"]}),
            json!({"path":"alternate.pmap","report":"test"}),
            json!({"checks":[{"number":1,"done":true},{"number":99,"done":true}]}),
            json!({"status":"Done","report":"test"}),
            json!({"status":"Done"}),
            json!({"status":"invalid"}),
            json!({"report":""}),
        ] {
            args["id"] = json!(4);
            args["revision"] = version["revision"].clone();
            assert!(call(&path, "update_node", args).is_err());
            assert_eq!(data, fs::read(&path).unwrap());
        }
        fs::remove_file(path).unwrap()
    }
    #[test]
    fn competing_writers_and_new_module() {
        let path = fixture("concurrent");
        let (mut old, g) = File::load(path.clone()).unwrap();
        let args = json!({"revision":old.revision(),"parent":4,"title":"验证","tasks":["回读"]});
        let receipt = call(&path, "create_node", args.clone()).unwrap();
        assert_eq!(receipt["node"]["upstream"][0]["id"], 4);
        assert_eq!(receipt["node"]["experiment"], true);
        assert!(call(&path, "create_node", args).is_err());
        assert!(old.write(&g).is_err());
        let (mut file, g) = File::load(path.clone()).unwrap();
        assert_eq!(g.nodes.len(), 8);
        let lock = path.with_added_extension("lock");
        fs::write(&lock, b"busy").unwrap();
        assert!(file.write(&g).is_err());
        fs::remove_file(lock).unwrap();
        file.write(&g).unwrap();
        fs::remove_file(path).unwrap()
    }
}
