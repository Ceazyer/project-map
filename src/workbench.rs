use super::*;
use project_map::ai::{self, Job, Profile, Profiles};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Idea,
    Open,
    Close,
    Choose(usize),
    Configure,
    Key,
    Permit,
    Discover,
    Brief,
    Scope,
    CopyBrief,
    Send(Field),
    Handoff,
}
#[derive(Default)]
pub struct Workbench {
    pub open: bool,
    slot: usize,
    profiles: Profiles,
    pending: Option<Receiver<Result<(Field, String), String>>>,
    retry: Option<(Field, String)>,
    keyed: bool,
    scope: String,
    previous: String,
    back: Option<(Field, String)>,
}
fn scope_text(g: &Graph, id: Id, options: &str, previous: &str) -> Result<String, String> {
    let (numbers, feedback) = options.split_once('\n').unwrap_or((options, ""));
    let selection = if numbers.trim() == "*" {
        Vec::new()
    } else {
        numbers
            .split([',', '，'])
            .map(|s| {
                s.trim()
                    .parse::<usize>()
                    .map_err(|_| "首行请填写待办编号，例如 2,4 或 *")
            })
            .collect::<Result<Vec<_>, _>>()?
    };
    if !previous.is_empty() && feedback.trim().is_empty() {
        return Err("请在第二行填写需要修改的内容".into());
    }
    let mut text = project_map::brief::build(g, id, &selection, feedback)?;
    if !previous.is_empty() {
        text.push_str("\n## 上一版输出（仅供审查和修改）\n");
        text.push_str(previous);
    }
    Ok(text)
}
impl Workbench {
    fn reset_brief(&mut self) {
        self.previous.clear();
        self.scope.clear();
        self.back = None;
    }
    fn current(&self) -> Result<&Profile, String> {
        self.profiles[self.slot]
            .as_ref()
            .ok_or_else(|| "请先配置当前模型".into())
    }
    fn partner(&self) -> Option<&Profile> {
        let current = self.current().ok()?;
        (1..3)
            .filter_map(|i| self.profiles[(self.slot + i) % 3].as_ref())
            .find(|p| !p.model.eq_ignore_ascii_case(&current.model))
    }
    fn reload(&mut self) -> Result<(), String> {
        self.profiles = ai::load()?;
        self.keyed = self
            .current()
            .ok()
            .map(Profile::has_key)
            .transpose()?
            .unwrap_or(false);
        Ok(())
    }
    fn replace(&mut self, p: Option<Profile>) -> Result<(), String> {
        let mut next = self.profiles.clone();
        next[self.slot] = p;
        ai::save(&self.profiles, &next)?;
        self.reload()
    }
}
impl App {
    pub fn cancel_edit(&mut self) {
        self.cancel_generation();
        let back = self.ai.back.take();
        self.close_editor();
        if let Some((field, text)) = back {
            self.start_text(field, text)
        } else {
            self.ai.reset_brief()
        }
    }
    fn ai_request(
        &mut self,
        request: impl FnOnce() -> Result<(Field, String), String> + Send + 'static,
    ) -> Result<(), String> {
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .spawn(move || {
                let _ = tx.send(request());
            })
            .map_err(|_| "无法创建请求线程")?;
        self.ai.pending = Some(rx);
        unsafe {
            SetTimer(self.hwnd, 3, 120, None);
        }
        Ok(())
    }
    pub fn ai_command(&mut self, c: Command) -> Result<(), String> {
        use Command::*;
        if self.ai.pending.is_some() && c != Close {
            return Ok(());
        }
        if self.editor.is_some() && !matches!(c, Handoff | Scope | CopyBrief) {
            return Ok(());
        }
        if !self.ai.open && !matches!(c, Open | Idea) {
            return Ok(());
        }
        match c {
            Idea => {
                self.ai.reload()?;
                self.ai.open = true;
                if self.ai.current().is_ok() {
                    self.start_text(Field::Idea, String::new());
                } else {
                    self.notify("请配置或选择模型，再点击「一句话建图」")
                }
            }
            Open => {
                self.ai.reload()?;
                self.ai.open = true;
            }
            Close => {
                self.ai.reset_brief();
                self.ai.open = false;
                self.ai.pending = None;
                self.ai.retry = None;
                unsafe {
                    KillTimer(self.hwnd, 3);
                }
            }
            Brief => {
                self.ai.reset_brief();
                self.ai.scope = "*".into();
                let text = scope_text(&self.g, self.selected, "*", "")?;
                self.start_text(Field::Brief, text);
            }
            Scope => {
                let Some(field) = self.editor.as_ref().map(|e| e.field) else {
                    return Ok(());
                };
                if !matches!(field, Field::Brief | Field::Proposal) {
                    return Ok(());
                }
                let original = self.edit_text().replace("\r\n", "\n");
                self.ai.back = Some((field, original));
                let options = if field == Field::Proposal {
                    format!("{}\n", self.ai.scope.lines().next().unwrap_or("*"))
                } else {
                    self.ai.scope.clone()
                };
                self.close_editor();
                self.start_text(Field::Scope, options);
            }
            CopyBrief => {
                if self
                    .editor
                    .as_ref()
                    .is_some_and(|e| e.field == Field::Brief)
                {
                    if !self.clipboard(&self.edit_text().replace("\r\n", "\n")) {
                        return Err("复制失败".into());
                    }
                    self.close_editor();
                    self.ai.reset_brief();
                    self.notify("已复制开发任务单");
                }
            }
            Choose(i) => {
                self.ai.slot = i;
                self.ai.reload()?;
            }
            Configure => {
                let text = self
                    .ai
                    .current()
                    .map(|p| format!("{}\n{}", p.model, p.url))
                    .unwrap_or_default();
                self.start_text(Field::Profile, text)
            }
            Key => {
                self.ai.current()?;
                self.start_editor(Field::Secret)
            }
            Discover => {
                let url = self.ai.current()?.url.clone();
                let base = url
                    .strip_suffix("/chat/completions")
                    .ok_or("模型地址格式不正确")?;
                if self.confirm(&format!(
                    "使用此端点的凭据查询可用模型？不发送地图内容。\n{base}/models"
                )) {
                    self.ai_request(move || {
                        let names = ai::models(&url)?;
                        if names.is_empty() {
                            return Err("当前端点未列出可用模型".into());
                        }
                        Ok((Field::Output, names.join("\n")))
                    })?;
                }
            }
            Permit => {
                let mut p = self.ai.current()?.clone();
                if !p.mcp && !self.confirm(&format!("允许本机 Project Map MCP 将调用者提供的文本发送给 {}？\n{}\n此设置对本机所有地图生效，调用可能计费。",p.model,p.url)){return Ok(())}
                p.mcp = !p.mcp;
                self.ai.replace(Some(p))?
            }
            Send(field) => {
                self.ai.current()?;
                if field == Field::Cross && self.ai.partner().is_none() {
                    return Err("请在另一栏配置不同的模型 ID，再使用交叉审查。也可以使用单模型审查与 Codex 对照。".into());
                }
                let n = self.active().ok_or("请先选择模块")?;
                if field == Field::Plan && n.status == Status::Done {
                    return Err("请先将模块改为未完成状态".into());
                }
                let text = if matches!(field, Field::Plan | Field::Code) {
                    format!("{}\n{}\n{}", n.title, n.description, n.checklist())
                } else {
                    String::new()
                };
                self.start_text(field, text);
            }
            Handoff => {
                if self
                    .editor
                    .as_ref()
                    .is_some_and(|e| e.field == Field::Draft)
                {
                    self.ai_apply(Field::Draft, &self.edit_text().replace("\r\n", "\n"), true)?;
                }
            }
        }
        Ok(())
    }
    pub fn ai_apply(&mut self, f: Field, value: &str, handoff: bool) -> Result<(), String> {
        match f {
            Field::Scope => {
                let previous = match &self.ai.back {
                    Some((Field::Proposal, s)) => s.as_str(),
                    _ => &self.ai.previous,
                };
                let text = scope_text(&self.g, self.selected, value, previous)?;
                if let Some((Field::Proposal, s)) = self.ai.back.take() {
                    self.ai.previous = s;
                }
                self.ai.scope = value.to_owned();
                self.close_editor();
                self.start_text(Field::Brief, text);
                return Ok(());
            }
            Field::Profile => {
                if value.is_empty() {
                    if !self.confirm(
                        "移除此配置？同端点共用的凭据会保留，如需删除请先在密钥设置中清除。",
                    ) {
                        return Ok(());
                    }
                    self.ai.replace(None)?
                } else {
                    self.ai.replace(Some(Profile::from_text(value)?))?
                }
            }
            Field::Secret => {
                if value.is_empty() && !self.confirm("清除此端点的共用密钥？") {
                    return Ok(());
                }
                ai::set_key(&self.ai.current()?.url, value)?;
                self.ai.reload()?;
            }
            Field::Draft => {
                if self.dirty || self.file.path.as_os_str().is_empty() {
                    return Err("请先保存地图再应用计划".into());
                }
                let mut next = self.g.clone();
                ai::merge(next.get_mut(self.selected).ok_or("模块不存在")?, value)?;
                if handoff {
                    if next.handoff.is_some_and(|id| id != self.selected)
                        && !self.confirm("替换当前交接任务并应用计划？")
                    {
                        return Ok(());
                    }
                    next.handoff = Some(self.selected);
                }
                // The file lock compares the original bytes before replacing. On conflict keep the draft open.
                self.file.write(&next).map_err(|e| {
                    format!("应用失败，草稿已保留。请复制草稿后关闭工作台，刷新地图再核对。\n{e}")
                })?;
                self.checkpoint();
                self.g = next;
                self.ai.open = false;
                self.scroll = 0;
                self.notify(if handoff {
                    "计划已应用。请在 Codex 中说「读取并处理交接任务」"
                } else {
                    "计划已应用，已保留原有待办"
                });
            }
            Field::Output | Field::Proposal => {
                if !self.clipboard(value) {
                    return Err("复制失败".into());
                }
                self.ai.reset_brief();
            }
            Field::Idea
            | Field::Brief
            | Field::Code
            | Field::Plan
            | Field::Review
            | Field::Cross => {
                let p = self.ai.current()?.clone();
                let second = if f == Field::Cross {
                    Some(self.ai.partner().ok_or("需要第二个模型")?.clone())
                } else {
                    None
                };
                if value.is_empty() || value.len() > 98304 {
                    return Err("请输入 1 至 98304 字节的内容".into());
                }
                let mut to = format!("{}\n{}", p.model, p.url);
                if let Some(q) = &second {
                    to.push_str(&format!("\n{}\n{}", q.model, q.url));
                }
                let consent = if f == Field::Idea {
                    if value.chars().count() > 2000 {
                        return Err("项目想法最多 2000 字".into());
                    }
                    format!("发送给以下模型？调用可能计费。\n{to}\n\n范围：固定规划要求和下方想法（{} 字节）。不发送地图、关联路径或源码。\n\n{}",value.len(),value)
                } else {
                    format!("确认发送编辑框中的文字？调用可能计费。\n{to}")
                };
                if !self.confirm(&consent) {
                    return Ok(());
                }
                let input = value.to_owned();
                self.ai_request(move || {
                    if let Some(q) = second {
                        ai::cross(&p, &q, &input).map(|reviews| {
                            let text = reviews
                                .into_iter()
                                .map(|r| {
                                    format!(
                                        "【{}】\n{}",
                                        r.model,
                                        r.text.unwrap_or_else(|| format!(
                                            "审查失败 · {}",
                                            r.error.unwrap_or_default()
                                        ))
                                    )
                                })
                                .collect::<Vec<_>>()
                                .join("\n\n");
                            (Field::Output, text)
                        })
                    } else {
                        let job = match f {
                            Field::Idea => Job::Map,
                            Field::Plan => Job::Plan,
                            Field::Code | Field::Brief => Job::Code,
                            _ => Job::Review,
                        };
                        ai::run(&p, job, &input).map(|s| {
                            if f == Field::Idea {
                                (Field::Import, s)
                            } else if f == Field::Plan {
                                (Field::Draft, s)
                            } else if f == Field::Brief {
                                (Field::Proposal, s)
                            } else {
                                (Field::Output, format!("【{}】\n{s}", p.model))
                            }
                        })
                    }
                })?;
                self.ai.retry = Some((f, value.to_owned()));
            }
            _ => return Err("操作不可用".into()),
        }
        self.close_editor();
        Ok(())
    }
    pub fn ai_poll(&mut self) {
        let Some(rx) = &self.ai.pending else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(_) => Err("模型请求已中断".into()),
        };
        self.ai.pending = None;
        unsafe {
            KillTimer(self.hwnd, 3);
        }
        let retry = self.ai.retry.take();
        match result {
            Ok((Field::Import, text)) => {
                if let Err(e) =
                    project_map::import::idea(&text).and_then(|draft| self.preview_import(draft))
                {
                    self.alert(&e);
                    if let Some((f, text)) = retry {
                        self.start_text(f, text)
                    }
                }
            }
            Ok((field, text)) => self.start_text(field, text),
            Err(e) => {
                self.alert(&e);
                if let Some((f, text)) = retry {
                    self.start_text(f, text);
                }
            }
        }
        self.redraw();
    }
    pub fn draw_ai(&mut self, d: &mut Draw) {
        use Action::Ai;
        use Command::*;
        self.hits.clear();
        d.veil(R(0, 0, self.w, self.h), 140);
        let (w, h) = (718, 468);
        let (x, y) = ((self.w - w) / 2, (self.h - h) / 2);
        let r = R(x, y, w, h);
        d.fill(R(x + 5, y + 5, w, h), PRESS);
        d.fill(r, SILVER);
        d.border(r, FRAME);
        d.frame(r, 18, ACTION);
        d.label(R(x + 26, y + 16, 190, 36), "AI 工作台", 21, 1, INK);
        d.label(
            R(x + 168, y + 18, 164, 34),
            &format!(
                "M-{:03}    /    {}",
                self.selected,
                self.active().map_or("", |n| &n.title)
            ),
            14,
            0,
            MUTED,
        );
        self.button(d, R(x + w - 108, y + 20, 80, 30), "关闭", Ai(Close), false);
        if self.ai.pending.is_some() {
            d.center(R(x, y + 180, w, 56), "正在等待模型返回…", 20, 1, ACTION);
            d.center(
                R(x, y + 236, w, 38),
                "关闭会丢弃结果，已发出的请求仍可能产生费用。",
                14,
                0,
                MUTED,
            );
            return;
        }
        self.button(
            d,
            R(x + 336, y + 20, 120, 30),
            "一句话建图",
            Ai(Idea),
            false,
        );
        self.button(
            d,
            R(x + 467, y + 20, 126, 30),
            "开发任务单",
            Ai(Brief),
            false,
        );
        for i in 0..3 {
            let label = format!(
                "0{}    {}",
                i + 1,
                self.ai.profiles[i].as_ref().map_or("未配置", |p| &p.model)
            );
            self.button(
                d,
                R(x + 26 + i as i32 * 226, y + 73, 212, 38),
                &label,
                Ai(Choose(i)),
                self.ai.slot == i,
            );
        }
        d.fill(R(x + 26, y + 133, w - 52, 119), PAPER);
        let p = self.ai.current().ok();
        d.label(
            R(x + 42, y + 142, w - 84, 26),
            p.map_or(
                "选择「配置模型」，填入模型 ID 和兼容 OpenAI 的服务地址。",
                |p| &p.url,
            ),
            14,
            0,
            INK,
        );
        let allowed = p.is_some_and(|p| p.mcp);
        d.label(
            R(x + 42, y + 170, w - 84, 26),
            &format!(
                "凭据  {}      /      MCP  {}      /      交叉审查搭档  {}",
                if self.ai.keyed {
                    "已保存"
                } else {
                    "未设置"
                },
                if allowed { "已允许" } else { "未允许" },
                self.ai.partner().map_or("未配置", |p| &p.model)
            ),
            13,
            0,
            MUTED,
        );
        self.button(
            d,
            R(x + 42, y + 205, 115, 31),
            "配置模型",
            Ai(Configure),
            false,
        );
        self.button(d, R(x + 171, y + 205, 115, 31), "设置密钥", Ai(Key), false);
        self.button(
            d,
            R(x + 300, y + 205, 124, 31),
            if allowed { "关闭 MCP" } else { "允许 MCP" },
            Ai(Permit),
            false,
        );
        self.button(
            d,
            R(x + 438, y + 205, 115, 31),
            "查询模型",
            Ai(Discover),
            false,
        );
        d.label(R(x + 26, y + 270, w - 52, 30), "开发与审查", 16, 1, INK);
        d.label(
            R(x + 26, y + 302, w - 52, 26),
            "发送前可编辑内容。交叉审查会同时请求当前模型和下一项不同的模型。",
            13,
            0,
            MUTED,
        );
        for (i, (s, f)) in [
            ("润色并拆分", Field::Plan),
            ("代码建议", Field::Code),
            ("独立审查", Field::Review),
            ("交叉审查", Field::Cross),
        ]
        .into_iter()
        .enumerate()
        {
            self.button(
                d,
                R(x + 26 + i as i32 * 169, y + 344, 156, 40),
                s,
                Ai(Send(f)),
                i == 0,
            )
        }
        d.fill(R(x + 26, y + 409, w - 52, 1), RULE);
        d.label(
            R(x + 26, y + 416, w - 52, 36),
            "不读取附件。模型配置仅存于本机，密钥由 Windows 凭据管理器保管。",
            13,
            0,
            MUTED,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scope_parser_and_followup() {
        let g = Graph::sample();
        let text = scope_text(&g, 4, "2，1\n只改核心", "初版函数").unwrap();
        assert!(text.contains("初版函数") && text.contains("只改核心"));
        assert!(text.find("1. 准备测试集") < text.find("2. 对比检索结果"));
        assert!(scope_text(&g, 4, "*", "原始代码").is_err());
        for number in ["", ",2", "1,", "A", "1,1", "0", "3"] {
            assert!(scope_text(&g, 4, number, "").is_err())
        }
    }
}
