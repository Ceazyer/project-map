use project_map::{
    import::{idea, Draft},
    model::{Graph, Status, Task},
    scan::scan,
    storage::File,
};
use std::{fs, path::PathBuf, sync::atomic::AtomicBool};

struct Repo(PathBuf);
impl Repo {
    fn new() -> Self {
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "pm-source-{}-{}-{}",
            COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn put(&self, path: &str, content: &str) {
        let p = self.0.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap()
    }
    fn map(&self) -> PathBuf {
        self.0.join("demo.pmap")
    }
    fn scan(&self, scope: &str) -> Draft {
        scan(&self.0.join(scope), &self.map(), &AtomicBool::new(false)).unwrap()
    }
}
impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn scoped_ignore_sensitive_and_evidence() {
    let r = Repo::new();
    r.put(
        ".gitignore",
        "src/ignored/\n**/discard*.ts\n!src/discard_keep.ts\n",
    );
    r.put("src/lib/.ignore", "omit.ts\n");
    for s in [
        "other.ts",
        "src/ignored/x.ts",
        "src/lib/omit.ts",
        "src/discard1.ts",
        "src/target/a.js",
        "src/build/b.ts",
        "src/.cache/c.ts",
        "src/node_modules/d.ts",
        "src/private_key.ts",
        "src/credentials.py",
        "src/.env",
        "src/secrets/api.js",
        "src/id_rsa",
        "src/blob.pem",
    ] {
        r.put(s, "// forbidden")
    }
    r.put("src/innocent.ts", "const api_key = 'synthetic-test';");
    r.put("src/discard_keep.ts", "export const x=1");
    r.put("src/lib/core.ts", "export const core=1");
    r.put(
        "src/main.ts",
        "// comment\nimport { core } from './lib/core';",
    );
    let d = r.scan("src");
    let files: Vec<_> = d.entries.iter().flat_map(|e| e.files.clone()).collect();
    assert_eq!(
        files,
        ["src/discard_keep.ts", "src/lib/core.ts", "src/main.ts"]
    );
    let g = Graph::new("扫描".into());
    let text = d.preview(&g).unwrap();
    assert!(text.contains("连线 2 -> 3 | main.ts:2"), "{text}");
    assert!(!text.contains("synthetic-test"));
    assert!(!r.map().exists());
    assert!(scan(&r.0, &r.map(), &AtomicBool::new(true)).is_err());
}
#[test]
fn cycles_uncertainty_merge_delete_and_manual_links() {
    let r = Repo::new();
    r.put("src/a.ts", "import b from './b'");
    r.put("src/b.ts", "import a from './a'");
    r.put("src/c.ts", "import b from 'external/b'");
    r.put("src/d.ts", "// d");
    let d = r.scan("src");
    let g = Graph::new("循环".into());
    let text = d.preview(&g).unwrap();
    assert!(text.contains("循环") && text.contains("不确定"), "{text}");
    assert_eq!(d.prepare(&g, &text).unwrap().links.len(), 1);
    assert!(d.prepare(&g, &text.replace("?连线", "连线")).is_err());
    let edit = text
        .replace("模块 1 | a", "模块 1 | 合并后")
        .replace("模块 4 | d", "")
        + "\n合并 2 -> 1\n连线 3 -> 1\n";
    let graph = d.prepare(&g, &edit).unwrap();
    assert_eq!(graph.nodes.len(), 2);
    assert_eq!(graph.nodes[0].title, "合并后");
    assert_eq!(graph.nodes[0].files.len(), 2);
    assert_eq!(graph.links, [(2, 1)]);
    assert!(d
        .prepare(&g, &(text.clone() + "\n文件 1 | C:/unscanned.key"))
        .is_err());
    assert!(d
        .prepare(&g, &(text + "\n合并 1 -> 2\n合并 2 -> 1"))
        .is_err());
}
#[test]
fn rescan_preserves_manual_progress_and_disconnects() {
    let r = Repo::new();
    r.put("src/api/routes.py", "from domain.model import Record");
    r.put("src/domain/model.py", "class Record: pass");
    let g = Graph::new("保留进度".into());
    let mut file = File::create(r.map(), &g).unwrap();
    let before = fs::read(r.map()).unwrap();
    let d = r.scan("");
    let mut g = d.prepare(&g, &d.preview(&g).unwrap()).unwrap();
    assert_eq!(before, fs::read(r.map()).unwrap());
    assert_eq!(g.links, [(2, 1)]);
    let node = g.get_mut(1).unwrap();
    node.title = "人工名称".into();
    node.status = Status::Done;
    node.description = "原始描述".into();
    node.report = "人工验收".into();
    node.tasks.push(Task {
        text: "测试".into(),
        done: true,
    });
    node.files.clear();
    g.links.clear();
    file.write(&g).unwrap();
    let saved = File::load(r.map()).unwrap().1;
    assert_eq!(
        d.prepare(&saved, &d.preview(&saved).unwrap()).unwrap(),
        saved
    );
    r.put("src/api/logic.py", "def hello(): pass");
    let d = r.scan("");
    let next = d.prepare(&saved, &d.preview(&saved).unwrap()).unwrap();
    assert_eq!(next.nodes.len(), 2);
    assert!(next.links.is_empty());
    let node = next.get(1).unwrap();
    assert_eq!(node.files, ["src/api/logic.py"]);
    assert_eq!(node.title, "人工名称");
    assert_eq!(node.status, Status::Done);
    assert_eq!(node.report, "人工验收");
    assert!(node.tasks[0].done);
}
#[test]
fn model_data_is_untrusted_and_editable() {
    let g = Graph::new("想法".into());
    let d=idea(r#"{"modules":[{"title":"索引","tasks":["扫描"],"after":[]},{"title":"展示","tasks":["验证"],"after":[1]}]}"#).unwrap();
    let text = d
        .preview(&g)
        .unwrap()
        .replace("索引", "搜索")
        .replace("扫描", "建立索引");
    let next = d.prepare(&g, &text).unwrap();
    assert_eq!(next.links, [(1, 2)]);
    assert_eq!(next.nodes[0].title, "搜索");
    assert!(!next.nodes[0].tasks[0].done);
    assert_eq!(next.nodes[0].tasks[0].text, "建立索引");
    assert_eq!(d.prepare(&next, &d.preview(&next).unwrap()).unwrap(), next);
    for s in [
        r#"{"modules":[{"title":"x","tasks":["a"],"after":[3]}]}"#,
        r#"{"modules":[{"title":"x","tasks":["a"],"after":[],"files":["x"]}]}"#,
        r#"{"modules":[{"title":"x\n连线 2 -> 3","tasks":["a"],"after":[]}]}"#,
    ] {
        assert!(idea(s).is_err())
    }
}

#[test]
fn rust_reference_and_save_as_keep_identity() {
    let repo = Repo::new();
    repo.put("src/main.rs", "mod store;\nfn main(){}");
    repo.put("src/store.rs", "pub fn open(){}");
    let g = Graph::new("本地".into());
    let draft = repo.scan("");
    let preview = draft.preview(&g).unwrap();
    assert!(preview.contains("连线 2 -> 1 | src/main.rs:1"), "{preview}");
    let mut graph = draft.prepare(&g, &preview).unwrap();
    let file = File::create(repo.map(), &graph).unwrap();
    let other = Repo::new();
    file.rebase(&other.map(), &mut graph);
    let updated = scan(&repo.0, &other.map(), &AtomicBool::new(false)).unwrap();
    assert_eq!(
        updated
            .prepare(&graph, &updated.preview(&graph).unwrap())
            .unwrap(),
        graph
    );
}

#[test]
fn import_real_crate_without_writes() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = Repo::new();
    let draft = scan(&root.join("src"), &repo.map(), &AtomicBool::new(false)).unwrap();
    let g = Graph::new("自检".into());
    let text = draft.preview(&g).unwrap();
    let next = draft.prepare(&g, &text).unwrap();
    assert!(next.nodes.len() >= 15 && next.links.len() >= 10);
    assert_eq!(
        next,
        draft
            .prepare(&next, &draft.preview(&next).unwrap())
            .unwrap()
    );
    assert!(!repo.map().exists());
    println!(
        "Rust project: {} nodes, {} links",
        next.nodes.len(),
        next.links.len()
    );
}
