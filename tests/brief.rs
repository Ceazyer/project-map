use project_map::{
    brief::build,
    model::{Graph, Status},
};
fn sample() -> Graph {
    let mut g = Graph::new("内部项目".into());
    let id = g.add("温度换算".into(), 0, 0, false, None);
    let n = g.get_mut(id).unwrap();
    n.description = "摄氏度与华氏度互转".into();
    n.set_checklist("[x] 设计签名\n加入换算函数\n补充边界\n运行用例");
    n.report = "内部回执".into();
    n.files = vec!["不应读取.rs".into()];
    g.add("其他节点".into(), 0, 0, false, None);
    g
}
#[test]
fn scoped_ordered_and_read_only() {
    let g = sample();
    let before = g.clone();
    let s = build(&g, 1, &[4, 2], "  ").unwrap();
    for word in [
        "开发初稿",
        "M-001",
        "温度换算",
        "摄氏度与华氏度互转",
        "2. 加入换算函数",
        "4. 运行用例",
        "验收",
        "测试",
    ] {
        assert!(s.contains(word), "missing {word}: {s}");
    }
    for word in [
        "内部项目",
        "其他节点",
        "不应读取.rs",
        "内部回执",
        "设计签名",
        "补充边界",
    ] {
        assert!(!s.contains(word));
    }
    assert!(s.find("2. ") < s.find("4. "));
    assert_eq!(g, before);
    assert!(build(&g, 1, &[], "").unwrap().contains("3. 补充边界"));
}
#[test]
fn reject_unusable_selections() {
    let mut g = sample();
    for sel in [&[0][..], &[2, 2], &[2, 9], &[2, 1], &[usize::MAX]] {
        assert!(build(&g, 1, sel, "").is_err());
    }
    assert!(build(&g, 99, &[], "").is_err());
    g.get_mut(1).unwrap().archived = true;
    assert!(build(&g, 1, &[], "").is_err());
    let n = g.get_mut(1).unwrap();
    n.archived = false;
    n.status = Status::Done;
    assert!(build(&g, 1, &[], "").is_err());
}
#[test]
fn feedback_uses_unicode_length() {
    let g = sample();
    let note = "🧪".repeat(2000);
    let s = build(&g, 1, &[2], &note).unwrap();
    assert!(s.contains("反馈优化") && s.contains(&note));
    assert!(build(&g, 1, &[2], &(note + "字")).is_err());
}
#[test]
fn empty_completed_and_oversize() {
    let mut g = sample();
    g.get_mut(1).unwrap().set_checklist("[x] 已办");
    assert!(build(&g, 1, &[], "").is_err());
    g.get_mut(1).unwrap().tasks.clear();
    assert!(build(&g, 1, &[], "").is_ok());
    g.get_mut(1).unwrap().description = " ".into();
    assert!(build(&g, 1, &[], "").is_err());
    g.get_mut(1).unwrap().description = "测".repeat(32768);
    assert!(build(&g, 1, &[], "").is_err());
}

#[test]
fn reject_ambiguous_or_invisible_data() {
    let mut g = sample();
    assert!(build(&g, 1, &[], "备注\0尾部").is_err());
    g.get_mut(1).unwrap().tasks[1].text = "伪装\n3. 插入".into();
    assert!(build(&g, 1, &[2], "").is_err());
    assert!(build(&g, 1, &[3], "").is_ok());
    g.get_mut(1).unwrap().tasks[1].text = "   ".into();
    assert!(build(&g, 1, &[], "").is_err());
    g.get_mut(1).unwrap().description = "说明\0尾部".into();
    assert!(build(&g, 1, &[3], "").is_err());
}
#[test]
fn exact_byte_limit_and_lf() {
    let mut g = sample();
    g.get_mut(1).unwrap().description = "第一行\r\n第二行\r末行".into();
    let s = build(&g, 1, &[], "意见\r\n修改").unwrap();
    assert!(s.contains("第一行\n第二行\n末行") && !s.contains('\r'));
    g.get_mut(1)
        .unwrap()
        .description
        .push_str(&"x".repeat(96 * 1024 - s.len()));
    assert_eq!(build(&g, 1, &[], "意见\r\n修改").unwrap().len(), 96 * 1024);
    g.get_mut(1).unwrap().description.push('界');
    assert!(build(&g, 1, &[], "意见\r\n修改").is_err());
}
