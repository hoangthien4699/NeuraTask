use crate::model::{Phase::*, *};
use anyhow::{bail, ensure, Context, Result};
use reqwest::blocking::{multipart, Client};
use serde_json::{json, Value as V};
use std::path::Path;
pub fn vault() -> Result<keyring::Entry> {
    Ok(keyring::Entry::new("TaskBotTHS", "clickup")?)
}
pub fn id(v: &V) -> String {
    v.as_str()
        .map(String::from)
        .or_else(|| v.as_u64().map(|n| n.to_string()))
        .unwrap_or_default()
}
pub struct Api(Client, String, String);
impl Api {
    pub fn new() -> Result<Self> {
        Self::with_token(vault()?.get_password()?)
    }
    pub fn with_token(token: String) -> Result<Self> {
        Ok(Self(
            Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(90))
                .build()?,
            token,
            "https://api.clickup.com/api/v2".into(),
        ))
    }
    fn req(&self, m: &str, path: &str) -> reqwest::blocking::RequestBuilder {
        self.0
            .request(m.parse().unwrap(), format!("{}/{path}", self.2))
            .header("Authorization", &self.1)
    }
    fn get(&self, path: &str) -> Result<V> {
        Ok(self.req("GET", path).send()?.error_for_status()?.json()?)
    }
    pub fn discover(&self, d: &mut Data, selection: &str) -> Result<bool> {
        let response = self.req("GET", "team").send()?;
        if matches!(response.status().as_u16(), 401 | 403) {
            bail!("ClickUp từ chối token. Hãy kiểm tra token và quyền truy cập.")
        }
        let result: V = response.error_for_status()?.json()?;
        let list = result["teams"]
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("Không đọc được danh sách Workspace từ ClickUp"))?;
        let mut choices = Vec::new();
        for team in list {
            let key = id(&team["id"]);
            ensure!(
                !key.is_empty() && key.bytes().all(|c| c.is_ascii_digit()),
                "ClickUp trả về định danh Workspace không hợp lệ"
            );
            if choices.iter().any(|x: &Workspace| x.id == key) {
                continue;
            }
            let name = id(&team["name"]);
            choices.push(Workspace {
                id: key,
                name: if name.trim().is_empty() {
                    "Workspace".into()
                } else {
                    name
                },
            });
        }
        ensure!(
            !choices.is_empty(),
            "Token chưa có quyền truy cập Workspace nào."
        );
        let requested = if d.team.is_empty() {
            selection
        } else {
            &d.team
        };
        if requested.is_empty() && choices.len() > 1 {
            d.choices = choices;
            return Ok(false);
        }
        let selected = choices
            .into_iter()
            .find(|w| requested.is_empty() || w.id == requested)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "Token không có quyền vào Workspace đã chọn. Kiểm tra lại tài khoản ClickUp."
                )
            })?;
        d.team = selected.id;
        d.workspace_name = selected.name;
        d.choices.clear();
        Ok(true)
    }
    fn assigned_path(d: &Data, page: usize) -> String {
        format!(
            "team/{}/task?assignees[]={}&include_closed=false&subtasks=true&page={page}",
            d.team, d.me
        )
    }
    pub fn sync(&self, d: &mut Data) -> Result<()> {
        let me = id(&self.get("user")?["user"]["id"]);
        ensure!(
            !me.is_empty() && (d.me.is_empty() || d.me == me),
            "Tài khoản ClickUp đã thay đổi"
        );
        d.me = me;
        let mut seen = std::collections::HashSet::new();
        for page in 0..1000 {
            let r = self.get(&Self::assigned_path(d, page))?;
            let tasks = r["tasks"]
                .as_array()
                .ok_or(anyhow::anyhow!("Thiếu danh sách task"))?;
            for t in tasks {
                let key = id(&t["id"]);
                ensure!(
                    !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric()),
                    "Thiếu ID"
                );
                seen.insert(key.clone());
                let pos = d.jobs.iter().position(|j| j.id == key).unwrap_or_else(|| {
                    d.jobs.push(Job {
                        id: key,
                        ..Job::default()
                    });
                    d.jobs.len() - 1
                });
                let j = &mut d.jobs[pos];
                if let Ok(created_at) = id(&t["date_created"]).parse::<u64>() {
                    if created_at > 0
                        && i64::try_from(created_at)
                            .ok()
                            .and_then(chrono::DateTime::from_timestamp_millis)
                            .is_some()
                    {
                        j.created_at = Some(created_at);
                    }
                }
                j.updated = id(&t["date_updated"]);
                j.inactive = false;
                j.clickup_listed = Some(true);
                j.owner = d.me.clone();
                j.task_tester = task_tester(t, &d.me);
                j.creator = id(&t["creator"]["id"]);
                j.deadline = id(&t["due_date"]).parse().unwrap_or(0);
                j.original_estimate = id(&t["time_estimate"]).parse().unwrap_or(0);
                let title_changed = j.title != id(&t["name"]);
                j.title = id(&t["name"]);
                Self::apply_task_status(j, t);
                Self::tester_update(j, t);
                let mut recheck_reply = false;
                if j.start == 0 && !j.inquiry.thread.is_empty() && j.inquiry.reply.is_empty() {
                    if let Ok(r) = self.get(&format!("comment/{}/reply", j.inquiry.thread)) {
                        if let Some(answer) = reply(&r, &j.inquiry.tester, &d.me) {
                            if safe_context(&answer).is_ok() {
                                j.inquiry.reply = answer;
                                recheck_reply = d.projects.iter().any(|p| p.id == j.list && p.android_auto);
                                j.revision += 1;
                                if j.phase == Ready {
                                    j.step(Info);
                                }
                                j.log.push(
                                    "Tester đã trả lời. Chọn Phân tích lại để cập nhật báo cáo."
                                        .into(),
                                );
                            }
                        }
                    }
                }
                if j.start == 0 {
                    let desc = id(&t["description"]);
                    let candidates = keys(t);
                    let mapping_changed = j.keys.first() != candidates.first()
                        || d.projects
                            .iter()
                            .any(|p| j.keys.contains(&p.id) != candidates.contains(&p.id));
                    let changed = title_changed || hash(&j.desc) != hash(&desc) || mapping_changed;
                    j.desc = desc;
                    j.keys = candidates;
                    j.name = id(&t["list"]["name"]);
                    if changed || recheck_reply || j.phase == Link && j.error.is_empty() {
                        if let Err(e) = resolve_with(j, &d.projects, Some(self)) {
                            j.error = e.to_string()
                        }
                    }
                } else if j.phase == Wait && j.error.is_empty() {
                    let r = self.get(&format!("comment/{}/reply", j.question))?;
                    if let Some(a) = reply(&r, &j.cfg.as_ref().unwrap().tester, &d.me) {
                        j.output = format!("Phản hồi cần xác nhận từ tester\n{a}");
                        j.answer = a;
                        j.verified_reply = true;
                        j.step(Tech)
                    }
                }
                j.group_name = ["folder", "space"]
                    .into_iter()
                    .find(|k| j.list == format!("{}:{}", k, id(&t[*k]["id"])))
                    .map(|k| id(&t[k]["name"]))
                    .unwrap_or_default();
            }
            if tasks.len() < 100 || r["last_page"] == true {
                break;
            }
        }
        self.reconcile_omitted(d, &seen, std::time::Duration::from_secs(8));
        d.synced = now();
        Ok(())
    }

    fn apply_task_status(job: &mut Job, task: &V) {
        let status = id(&task["status"]["status"]);
        if status.trim().is_empty() {
            return;
        }
        let color = id(&task["status"]["color"]);
        if job.remote != status || !color.is_empty() {
            job.remote_color = color;
        }
        job.remote = status;
    }

    fn tester_update(job: &mut Job, task: &V) {
        if job.phase != Tester || !job.pending.is_empty() || job.uploaded.is_empty() {
            return;
        }
        let Some(project) = job.cfg.as_ref() else { return };
        let status_type = task["status"]["type"].as_str();
        if matches!(status_type, Some("closed" | "done"))
            || job.remote.eq_ignore_ascii_case(&project.done)
        {
            job.step(Done);
            return;
        }
        let desc = id(&task["description"]);
        if !job.inactive && (job.remote.eq_ignore_ascii_case(&project.active)
            || job.workflow.testing_status().is_some_and(|status| job.remote.eq_ignore_ascii_case(status))
            || !job.qa_delivery_status.is_empty() && job.remote.eq_ignore_ascii_case(&job.qa_delivery_status))
            && !desc.trim().is_empty() && hash(&desc) != hash(&job.desc)
            && matches_project(task, &job.list)
        {
            job.desc = desc;
            job.answer = format!("Mô tả ClickUp cập nhật sau khi tester nhận APK:\n{}", job.desc);
            job.digest.clear();
            job.uploaded.clear();
            job.qa_delivery_status.clear();
            job.passed.clear();
            job.error.clear();
            job.verified_reply = true;
            job.step(Tech);
        }
    }

    pub fn watch_tasks(&self, previous: &Data) -> Result<Data> {
        use std::time::{Duration, Instant};

        let deadline = Instant::now() + Duration::from_secs(8);
        let mut next = previous.clone();
        let mut seen = std::collections::HashSet::new();
        let mut complete = false;
        for page in 0..1000 {
            let remaining = deadline.saturating_duration_since(Instant::now());
            ensure!(!remaining.is_zero(), "Hết thời gian kiểm tra ClickUp");
            let r: V = self
                .req("GET", &Self::assigned_path(&next, page))
                .timeout(remaining)
                .send()?
                .error_for_status()?
                .json()?;
            let tasks = r["tasks"].as_array().context("Thiếu danh sách task")?;
            for task in tasks {
                let key = id(&task["id"]);
                ensure!(
                    !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric()),
                    "Thiếu ID"
                );
                seen.insert(key.clone());
                let index = next
                    .jobs
                    .iter()
                    .position(|job| job.id == key)
                    .unwrap_or_else(|| {
                        next.jobs.push(Job {
                            id: key,
                            ..Job::default()
                        });
                        next.jobs.len() - 1
                    });
                let job = &mut next.jobs[index];
                job.title = id(&task["name"]);
                job.name = id(&task["list"]["name"]);
                if job.list.is_empty() {
                    job.list = id(&task["list"]["id"]);
                }
                Self::apply_task_status(job, task);
                job.updated = id(&task["date_updated"]);
                job.clickup_listed = Some(true);
                job.inactive = false;
                job.deadline = id(&task["due_date"]).parse().unwrap_or_default();
                if job.start == 0 || job.phase == Tester {
                    job.desc = id(&task["description"]);
                }
                job.keys = keys(task);
            }
            if tasks.len() < 100 || r["last_page"] == true {
                complete = true;
                break;
            }
        }
        ensure!(complete, "Chưa đọc hết danh sách ClickUp");
        self.reconcile_omitted(
            &mut next,
            &seen,
            deadline.saturating_duration_since(Instant::now()),
        );
        next.synced = now().max(previous.synced.saturating_add(1));
        Ok(next)
    }

    fn reconcile_omitted(
        &self,
        d: &mut Data,
        seen: &std::collections::HashSet<String>,
        budget: std::time::Duration,
    ) {
        let deadline = std::time::Instant::now() + budget;
        for j in &mut d.jobs {
            if seen.contains(&j.id) {
                continue;
            }
            if j.listed_on_clickup()
                && !j.id.is_empty()
                && j.id.bytes().all(|b| b.is_ascii_alphanumeric())
            {
                // The open-task feed omits closed tasks. Verify the last known status
                // before reporting that a tracked task left the list.
                j.clickup_listed = Some(true);
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if !remaining.is_zero() {
                    if let Ok(task) =
                        self.omitted_task(&j.id, remaining.min(std::time::Duration::from_secs(3)))
                    {
                        if let Some(task) = task {
                            Self::apply_task_status(j, &task);
                            if matches!(task["status"]["type"].as_str(), Some("closed" | "done"))
                                || j.cfg.as_ref().is_some_and(|p| j.remote.eq_ignore_ascii_case(&p.done))
                            {
                                Self::tester_update(j, &task);
                            }
                            let updated = id(&task["date_updated"]);
                            if !updated.is_empty() {
                                j.updated = updated;
                            }
                        }
                        j.clickup_listed = Some(false);
                    }
                }
            }
            j.inactive = !matches!(j.phase, Done | Close | Tester);
        }
    }
    fn omitted_task(&self, task_id: &str, timeout: std::time::Duration) -> Result<Option<V>> {
        let response = self
            .req("GET", &format!("task/{task_id}"))
            .timeout(timeout)
            .send()?;
        if matches!(response.status().as_u16(), 403 | 404 | 410) {
            return Ok(None);
        }
        let task: V = response.error_for_status()?.json()?;
        ensure!(id(&task["id"]) == task_id, "ClickUp trả về sai task");
        Ok(Some(task))
    }
    pub fn workflow(&self, task: &V) -> Result<Workflow> {
        let key = id(&task["list"]["id"]);
        ensure!(
            !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit()),
            "Thiếu List của task"
        );
        let list = self.get(&format!("list/{key}"))?;
        Ok(workflow(&list))
    }
    pub fn evidence(&self, j: &mut Job, include: bool) -> Result<crate::evidence::Blocks> {
        let task = self.remote(j)?;
        let comments = self.get(&format!("task/{}/comment", j.id))?;
        j.watchers = task["watchers"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| id(&v["username"]))
            .collect();
        let mut rows = Vec::new();
        let mut threads = vec![];
        if !j.question.is_empty() {
            threads.push(j.question.clone())
        }
        if !j.inquiry.thread.is_empty() && !threads.contains(&j.inquiry.thread) {
            threads.push(j.inquiry.thread.clone());
        }
        let top: Vec<_> = comments["comments"]
            .as_array()
            .into_iter()
            .flatten()
            .take(10)
            .cloned()
            .collect();
        for c in &top {
            let key = id(&c["id"]);
            if id(&c["reply_count"]).parse::<u64>().unwrap_or(0) > 0 && !threads.contains(&key) {
                threads.push(key);
            }
        }
        let mut missed = 0;
        for key in threads.into_iter().take(10) {
            if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric()) {
                continue;
            }
            match self.get(&format!("comment/{key}/reply")) {
                Ok(result) => {
                    let mut replies: Vec<_> = result["comments"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .cloned()
                        .collect();
                    replies.sort_by_key(|r| {
                        std::cmp::Reverse(id(&r["date"]).parse::<u64>().unwrap_or_default())
                    });
                    if key == j.inquiry.thread {
                        replies.retain(|r| id(&r["user"]["id"]) == j.inquiry.tester);
                    }
                    if key == j.question {
                        if let Some(cfg) = &j.cfg {
                            replies.retain(|r| id(&r["user"]["id"]) == cfg.tester);
                        }
                    }
                    rows.extend(replies.into_iter().take(10));
                }
                Err(_) => missed += 1,
            }
        }
        rows.extend(top);
        let blocks = crate::evidence::gather(j, &task, &rows, include)?;
        if missed > 0 {
            j.file_status
                .push(format!("Không đọc được {missed} luồng trả lời"));
        }
        Ok(blocks)
    }
    pub fn remote(&self, j: &Job) -> Result<V> {
        self.get(&format!("task/{}", j.id))
    }
    pub fn write(&self, j: &Job, data: V) -> Result<V> {
        Ok(self
            .req("PUT", &format!("task/{}", j.id))
            .json(&data)
            .send()?
            .error_for_status()?
            .json()?)
    }
    pub fn ask_brief(
        &self,
        j: &mut Job,
        tester: &str,
        body: &str,
        persist: &mut dyn FnMut(&Job) -> Result<()>,
    ) -> Result<()> {
        let path = format!("task/{}/comment", j.id);
        let checking = !j.inquiry.tag.is_empty() && j.inquiry.thread.is_empty();
        let tag = if checking {
            j.inquiry.tag.clone()
        } else {
            ensure!(
                j.start == 0
                    && matches!(j.phase, Info | Ready)
                    && !j.inactive
                    && !j.report.is_empty(),
                "Chỉ hỏi tester trên task đã phân tích"
            );
            ensure!(
                j.inquiry.thread.is_empty() || !j.inquiry.reply.is_empty(),
                "Đang chờ tester trả lời"
            );
            ensure!(
                tester != j.owner
                    && tester.bytes().all(|b| b.is_ascii_digit())
                    && tester.parse::<u64>().unwrap_or(0) > 0,
                "Chọn ID tester hợp lệ, khác tài khoản đang dùng"
            );
            ensure!(
                !body.trim().is_empty() && body == crate::report::brief(j),
                "Báo cáo đã thay đổi. Vui lòng xem lại."
            );
            safe_context(body)?;
            format!("[THS-Q-{}-{}]", j.id, j.revision)
        };
        let comments = self.get(&path)?;
        let items = comments["comments"]
            .as_array()
            .context("Không đọc được bình luận")?;
        let found = items
            .iter()
            .find(|c| id(&c["user"]["id"]) == j.owner && id(&c["comment_text"]).starts_with(&tag))
            .map(|c| id(&c["id"]));
        if checking && found.is_none() {
            bail!("Chưa thấy bình luận đã gửi. Hãy kiểm tra trực tiếp trên ClickUp trước khi thử lại.")
        }
        if !checking {
            j.inquiry = Inquiry {
                tag: tag.clone(),
                tester: tester.into(),
                ..Default::default()
            };
        }
        let thread = if let Some(key) = found {
            key
        } else {
            persist(j)?;
            let result:V=self.req("POST",&path).json(&json!({"comment_text":format!("{tag} {body}\nVui lòng trả lời trong luồng này."),"assignee":tester.parse::<u64>()?,"notify_all":false})).send()?.error_for_status()?.json()?;
            id(&result["id"])
        };
        ensure!(!thread.is_empty(), "Chưa nhận được xác nhận gửi từ ClickUp");
        j.inquiry.thread = thread;
        j.revision += 1;
        j.log
            .push(format!("Đã hỏi tester {} trên ClickUp", j.inquiry.tester));
        Ok(())
    }
    pub fn ask(&self, j: &mut Job, persist: &mut dyn FnMut(&Job) -> Result<()>) -> Result<()> {
        let tester = &j.cfg.as_ref().unwrap().tester;
        ensure!(*tester != j.owner, "Người trả lời phải khác tài khoản bot");
        ensure!(
            !tester.is_empty() && tester.bytes().all(|b| b.is_ascii_digit()),
            "Thiếu tester ID"
        );
        let tag = format!("[THS-{}-{}]", j.start, j.revision);
        let path = format!("task/{}/comment", j.id);
        let comments = self.get(&path)?;
        if let Some(c) = comments["comments"].as_array().and_then(|cs| {
            cs.iter().find(|c| {
                id(&c["comment_text"]).starts_with(&tag) && id(&c["user"]["id"]) == j.owner
            })
        }) {
            j.question = id(&c["id"])
        } else {
            ensure!(
                j.pending.is_empty(),
                "Chưa rõ kết quả gửi, hãy đối chiếu ClickUp"
            );
            j.pending = tag.clone();
            persist(j)?;
            let r:V=self.req("POST",&path).json(&json!({"comment_text":format!("{tag} {}\nVui lòng trả lời trong luồng này.",j.output),"assignee":tester.parse::<u64>()?,"notify_all":false})).send()?.error_for_status()?.json()?;
            j.question = id(&r["id"])
        }
        ensure!(!j.question.is_empty(), "Không nhận được ID câu hỏi");
        j.pending.clear();
        j.step(Wait);
        Ok(())
    }
    pub fn upload(
        &self,
        j: &mut Job,
        file: &Path,
        persist: &mut dyn FnMut(&Job) -> Result<()>,
    ) -> Result<()> {
        let name = if !j.pending.is_empty() {
            j.pending.clone()
        } else if j.digest.is_empty() {
            format!("ths-{}-{}.apk", j.id, j.start)
        } else {
            format!("ths-{}-{}-{}.apk", j.id, j.start, j.digest)
        };
        let r = self.remote(j)?;
        if !j.qa_delivery_status.is_empty() && !j.uploaded.is_empty() {
            return self.finish_tester_delivery(j, &r);
        }
        if j.cfg.as_ref().is_some_and(Project::device_testing) || !j.qa_delivery_status.is_empty() {
            ensure!(!matches!(r["status"]["type"].as_str(), Some("closed" | "done"))
                && hash(&id(&r["description"])) == hash(&j.desc)
                && matches_project(&r, &j.list),
                "Task đã đổi hoặc đã đóng trong lúc kiểm thử. Hãy kiểm tra trước khi gửi APK.");
        }
        let existing = r["attachments"]
            .as_array()
            .ok_or(anyhow::anyhow!("Không xác minh được tệp đính kèm"))?
            .iter()
            .find(|x| x["title"] == name);
        if let Some(x) = existing {
            j.uploaded = id(&x["id"])
        } else {
            if !j.pending.is_empty() {
                bail!("Chưa xác định kết quả tải lên. Hãy đối chiếu ClickUp.")
            }
            ensure!(
                file.canonicalize()?
                    .starts_with(crate::engine::work(j).canonicalize()?)
                    && !j.digest.is_empty()
                    && apk_digest(file)? == j.digest,
                "APK thay đổi sau khi build, cần build lại"
            );
            let part = multipart::Part::file(file)?.file_name(name.clone());
            j.pending = name;
            persist(j)?;
            let v: V = self
                .req("POST", &format!("task/{}/attachment", j.id))
                .multipart(multipart::Form::new().part("attachment", part))
                .send()?
                .error_for_status()?
                .json()?;
            j.uploaded = id(&v["id"])
        }
        ensure!(!j.uploaded.is_empty(), "Thiếu ID tệp");
        j.pending.clear();
        if !j.qa_delivery_status.is_empty() {
            persist(j)?;
            return self.finish_tester_delivery(j, &self.remote(j)?);
        }
        j.step(if j.cfg.as_ref().is_some_and(Project::device_testing) { Tester } else { Close });
        Ok(())
    }

    fn finish_tester_delivery(&self, j: &mut Job, remote: &V) -> Result<()> {
        ensure!(matches_project(remote, &j.list), "Task đã chuyển dự án trên ClickUp");
        ensure!(remote["attachments"].as_array().is_some_and(|rows|
            rows.iter().any(|row| id(&row["id"]) == j.uploaded)),
            "ClickUp chưa xác nhận tệp APK đã gửi");
        if matches!(remote["status"]["type"].as_str(), Some("closed" | "done")) {
            Self::apply_task_status(j, remote);
            j.step(Done);
            return Ok(());
        }
        ensure!(hash(&id(&remote["description"])) == hash(&j.desc),
            "Mô tả task đã đổi trước khi cập nhật trạng thái và EST");
        let confirmed = |task: &V| {
            id(&task["status"]["status"]).eq_ignore_ascii_case(&j.qa_delivery_status)
                && id(&task["time_estimate"]) == j.estimate.to_string()
        };
        let result = if confirmed(remote) {
            remote.clone()
        } else {
            self.write(j, json!({"status":j.qa_delivery_status,"time_estimate":j.estimate}))?
        };
        ensure!(confirmed(&result), "ClickUp chưa xác nhận trạng thái hoặc EST");
        Self::apply_task_status(j, &result);
        j.original_estimate = j.estimate;
        j.step(Tester);
        Ok(())
    }
}
pub fn reply(v: &V, tester: &str, me: &str) -> Option<String> {
    if tester.is_empty() || tester == me {
        return None;
    }
    v["comments"]
        .as_array()?
        .iter()
        .filter(|x| {
            id(&x["user"]["id"]) == tester
                && (!id(&x["comment_text"]).trim().is_empty() || crate::evidence::attached(x))
        })
        .max_by_key(|x| id(&x["date"]).parse::<u64>().unwrap_or(0))
        .map(|x| {
            let mut text = id(&x["comment_text"]);
            if crate::evidence::attached(x) {
                text.push_str(" [Tester đã gửi tệp đính kèm]")
            }
            text
        })
}

pub fn completed(r: &V, j: &Job, p: &Project) -> bool {
    id(&r["status"]["status"]).eq_ignore_ascii_case(&p.done)
        && id(&r["time_estimate"]) == j.estimate.to_string()
}
pub fn apk_digest(file: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(file)?;
    let mut header = [0; 4];
    f.read_exact(&mut header)?;
    ensure!(header == *b"PK\x03\x04", "Tệp không có định dạng APK/ZIP");
    let mut sha = Sha256::new();
    sha.update(header);
    std::io::copy(&mut f, &mut sha)?;
    Ok(format!("{:x}", sha.finalize()))
}
fn keys(t: &V) -> Vec<String> {
    let mut keys = vec![id(&t["list"]["id"])];
    for k in ["space", "folder"] {
        let n = id(&t[k]["id"]);
        if !n.is_empty() && n != "0" {
            keys.push(format!("{k}:{n}"))
        }
    }
    if let Some(fields) = t["custom_fields"].as_array() {
        for f in fields {
            let key = format!("field:{}:{}", id(&f["id"]), id(&f["value"]));
            if valid_key(&key) {
                keys.push(key)
            }
        }
    }
    keys
}
pub fn matches_project(t: &V, key: &str) -> bool {
    keys(t).iter().any(|v| v == key)
}
pub fn resolve(j: &mut Job, projects: &[Project]) -> Result<()> {
    resolve_with(j, projects, None)
}
fn resolve_with(j: &mut Job, projects: &[Project], api: Option<&Api>) -> Result<()> {
    let hits: Vec<_> = projects.iter().filter(|p| j.keys.contains(&p.id)).collect();
    j.error.clear();
    j.list = j.keys.first().cloned().unwrap_or_default();
    if hits.len() > 1 {
        j.phase = Link;
        j.error = format!(
            "Nhiều liên kết trùng phạm vi • {}. Gỡ liên kết thừa trước khi chạy.",
            hits.iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        return Ok(());
    }
    if let Some(p) = hits.first() {
        j.list = p.id.clone();
        j.phase = Analyze;
        j.report.clear();
        j.analyze_using(p, api)?
    } else if j.phase != Link {
        j.step(Link)
    }
    Ok(())
}
impl Api {
    pub fn reconcile(&self, j: &mut Job) -> Result<()> {
        let existing = match j.phase {
            Question => {
                let comments = self.get(&format!("task/{}/comment", j.id))?;
                let rows = comments["comments"]
                    .as_array()
                    .ok_or(anyhow::anyhow!("Chưa xác minh được bình luận"))?;
                let found = rows.iter().find(|c| {
                    id(&c["comment_text"]).starts_with(&j.pending)
                        && id(&c["user"]["id"]) == j.owner
                });
                ensure!(
                    found.is_some() || rows.len() < 25,
                    "Cần đối chiếu thêm lịch sử bình luận, chưa gửi lại"
                );
                found.map(|v| id(&v["id"]))
            }
            Upload => {
                let detail = self.remote(j)?;
                let rows = detail["attachments"]
                    .as_array()
                    .ok_or(anyhow::anyhow!("Thiếu dữ liệu đính kèm"))?;
                rows.iter()
                    .find(|x| x["title"] == j.pending)
                    .map(|v| id(&v["id"]))
            }
            _ => bail!("Sai bước khôi phục"),
        };
        if let Some(found) = existing {
            ensure!(!found.is_empty(), "Thiếu ID xác nhận");
            if j.phase == Question {
                j.question = found;
                j.step(Wait)
            } else {
                j.uploaded = found;
                if j.qa_delivery_status.is_empty() {
                    j.step(if j.cfg.as_ref().is_some_and(Project::device_testing) { Tester } else { Close });
                }
            }
        } else {
            j.log
                .push("Đã kiểm tra ClickUp, người dùng xác nhận chưa gửi. Có thể thử lại.".into());
        }
        j.pending.clear();
        j.error.clear();
        Ok(())
    }
}

#[cfg(test)]
mod simulations {
    use super::*;
    use crate::engine::{run, work};
    use std::{
        fs,
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        thread,
    };
    pub(super) fn fake(steps: Vec<(&'static str, V)>) -> (Api, thread::JoinHandle<()>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let api = Api(
            Client::builder()
                .no_proxy()
                .timeout(std::time::Duration::from_secs(4))
                .build()
                .unwrap(),
            "fake".into(),
            format!("http://{}", l.local_addr().unwrap()),
        );
        let handle = thread::spawn(move || {
            for (expected, v) in steps {
                let (mut s, _) = l.accept().unwrap();
                let mut r = BufReader::new(&mut s);
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                assert!(line.starts_with(expected), "{line} vs {expected}");
                let mut len = 0;
                loop {
                    line.clear();
                    assert!(r.read_line(&mut line).unwrap() > 0);
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                        len = n.trim().parse().unwrap()
                    }
                }
                let mut body = vec![0; len];
                r.read_exact(&mut body).unwrap();
                if expected == "POST /task/brief/comment" {
                    let payload: V = serde_json::from_slice(&body).unwrap();
                    assert_eq!(payload["assignee"], 2);
                    assert!(id(&payload["comment_text"]).contains("Màn hình nào?"));
                    assert!(!id(&payload["comment_text"]).contains("PRIVATE"));
                }
                if expected.starts_with("PUT /task/") {
                    let payload: V = serde_json::from_slice(&body).unwrap();
                    assert!(
                        payload.get("due_date").is_none() && payload.get("due_date_time").is_none()
                    );
                    if expected == "PUT /task/skipqa" {
                        assert_eq!(payload["status"], "Testing");
                        assert!(payload["time_estimate"].as_u64().unwrap() >= 60_000);
                    }
                }
                if v.is_null() {
                    continue;
                }
                let body = v.to_string();
                write!(s,"HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
            }
        });
        (api, handle)
    }
    #[test]
    fn skipped_qa_upload_resumes_status_and_estimate_without_resending_apk() -> Result<()> {
        let mut job = Job {
            id: "skipqa".into(), list: "123".into(), desc: "Fix cart".into(),
            start: now().saturating_sub(70_000), phase: Check, deadline: 91,
            workflow: Workflow { active: vec!["in progress".into(), "Testing".into()], done: vec!["Closed".into()] },
            cfg: Some(Project { apk_dir: "apk".into(), active: "in progress".into(),
                done: "Closed".into(), ..Default::default() }),
            ..Default::default()
        };
        job.skip_qa()?;
        assert_eq!(job.phase, Build);
        assert_eq!(job.qa_delivery_status, "Testing");
        assert!(job.log.iter().any(|line| line.contains("Review hoặc QA chưa đạt")));
        assert!(job.skip_qa().is_err());
        let dir = work(&job);
        fs::create_dir_all(&dir)?;
        let file = dir.join("fixture.apk");
        let mut archive = zip::ZipWriter::new(fs::File::create(&file)?);
        archive.start_file("AndroidManifest.xml", zip::write::SimpleFileOptions::default())?;
        archive.write_all(b"fixture manifest")?;
        archive.finish()?;
        job.digest = apk_digest(&file)?;
        job.step(Upload);
        let task = json!({"list":{"id":"123"},"description":"Fix cart",
            "status":{"status":"in progress","type":"custom"},"attachments":[]});
        let confirmed = json!({"list":{"id":"123"},"description":"Fix cart",
            "status":{"status":"Testing","type":"custom"},"attachments":[{"id":"apk-1"}],
            "time_estimate":job.estimate});
        let (api, server) = fake(vec![
            ("GET /task/skipqa", task.clone()),
            ("POST /task/skipqa/attachment", json!({"id":"apk-1"})),
            ("GET /task/skipqa", json!({"list":{"id":"123"},"description":"Fix cart",
                "status":{"type":"custom","status":"in progress"},"attachments":[{"id":"apk-1"}]})),
            ("PUT /task/skipqa", json!({"status":{"status":"Testing"}})),
            ("GET /task/skipqa", confirmed.clone()),
        ]);
        let mut persisted = None;
        assert!(api.upload(&mut job, &file, &mut |j| { persisted = Some(j.clone()); Ok(()) }).is_err());
        let mut job = persisted.unwrap();
        assert_eq!(job.phase, Upload);
        assert_eq!(job.uploaded, "apk-1");
        api.upload(&mut job, &file, &mut |_| panic!("APK was already uploaded"))?;
        assert_eq!((job.phase, job.remote.as_str(), job.deadline), (Tester, "Testing", 91));
        assert_eq!(job.original_estimate, job.estimate);
        let mut feedback = confirmed;
        feedback["description"] = json!("Tester reports a bug");
        Api::tester_update(&mut job, &feedback);
        assert_eq!(job.phase, Tech);
        assert!(job.verified_reply && job.qa_delivery_status.is_empty());
        server.join().unwrap();
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn ask_from_analysis_does_not_send_notes_or_start_work() {
        let mut j = Job {
            id: "brief".into(),
            owner: "1".into(),
            phase: Info,
            report: "PRIVATE report".into(),
            note: "PRIVATE note".into(),
            tester_brief: "Màn hình nào?".into(),
            ..Default::default()
        };
        let (api, h) = fake(vec![
            ("GET /task/brief/comment", json!({"comments":[]})),
            ("POST /task/brief/comment", json!({"id":123})),
        ]);
        let mut pending = None;
        api.ask_brief(&mut j, "2", "Màn hình nào?", &mut |j| {
            pending = Some(j.clone());
            Ok(())
        })
        .unwrap();
        h.join().unwrap();
        assert_eq!(j.inquiry.thread, "123");
        assert_eq!(j.phase, Info);
        assert_eq!(j.start, 0);
        assert!(api
            .ask_brief(&mut j, "2", "Màn hình nào?", &mut |_| Ok(()))
            .is_err());
        let mut retry = pending.unwrap();
        let (api, h) = fake(vec![(
            "GET /task/brief/comment",
            json!({"comments":[{"id":123,"user":{"id":1},"comment_text":retry.inquiry.tag}]}),
        )]);
        api.ask_brief(&mut retry, "", "", &mut |_| Ok(())).unwrap();
        assert_eq!(retry.inquiry.thread, "123");
        h.join().unwrap();
    }
    #[test]
    fn tester_files_and_replies() {
        let fixture = json!({"comments":[{"user":{"id":2},"date":"50","comment":[{"type":"attachment","attachment":{"id":"x","title":"bug.png","url":"https://attachments.clickup.com/bug.png"}}]},{"user":{"id":3},"date":"90","comment_text":"not tester"}]});
        assert!(reply(&fixture, "2", "1").unwrap().contains("đính kèm"));
        assert!(reply(&fixture, "4", "1").is_none());
        let (api, h) = fake(vec![
            (
                "GET /task/abc",
                json!({"attachments":[{"id":"x","title":"bug.png"}]}),
            ),
            (
                "GET /task/abc/comment",
                json!({"comments":[{"id":"456","reply_count":1,"comment_text":"task notes"}]}),
            ),
            ("GET /comment/456/reply", fixture),
        ]);
        let mut j = Job {
            id: "abc".into(),
            question: "456".into(),
            cfg: Some(Project {
                tester: "2".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(api.evidence(&mut j, false).unwrap().is_empty());
        assert_eq!(j.attachments, vec!["bug.png"]);
        assert_eq!(j.comments.len(), 1);
        assert!(j.comments[0].contains("task notes"));
        h.join().unwrap();
    }
    #[test]
    fn ambiguous_mapping() {
        let t = json!({"list":{"id":1},"space":{"id":2},"folder":{"id":3},"custom_fields":[{"id":"f","value":"M"}]});
        assert!(matches_project(&t, "field:f:M"));
        assert!(matches_project(&t, "folder:3"));
        let mut j = Job {
            keys: keys(&t),
            ..Default::default()
        };
        resolve(&mut j, &[crate::blank("1"), crate::blank("space:2")]).unwrap();
        assert_eq!(j.phase, Link);
        assert!(!j.error.is_empty())
    }
    #[test]
    fn poll_unchanged_then_changed() {
        let user = json!({"user":{"id":7}});
        let task = |desc: &str, created: V| json!({"tasks":[{"id":"abc","list":{"id":"9"},"due_date":"1999","date_created":created,"description":desc}]});
        let (api, h) = fake(vec![
            ("GET /user", user.clone()),
            ("GET /team/1/task", task("same", json!("1766505600000"))),
            ("GET /user", user),
            ("GET /team/1/task", task("changed", V::Null)),
            ("GET /task/abc", json!({})),
            ("GET /task/abc/comment", json!({"comments":[]})),
        ]);
        let mut d = Data {
            team: "1".into(),
            projects: vec![crate::blank("9")],
            jobs: vec![Job {
                id: "abc".into(),
                keys: vec!["9".into()],
                list: "9".into(),
                desc: "same".into(),
                phase: Info,
                ..Default::default()
            }],
            ..Default::default()
        };
        api.sync(&mut d).unwrap();
        assert_eq!(d.jobs[0].phase, Info);
        assert_eq!(d.jobs[0].revision, 0);
        assert_eq!(d.jobs[0].deadline, 1999);
        assert_eq!(d.jobs[0].created_at, Some(1_766_505_600_000));
        api.sync(&mut d).unwrap();
        assert_eq!(d.jobs[0].desc, "changed");
        assert_eq!(d.jobs[0].created_at, Some(1_766_505_600_000));
        assert!(!d.jobs[0].error.is_empty());
        h.join().unwrap()
    }
    #[test]
    fn sync_confirms_remote_status_when_task_leaves_open_feed() {
        let (api, handle) = fake(vec![
            ("GET /user", json!({"user":{"id":7}})),
            ("GET /team/1/task", json!({"tasks":[]})),
            (
                "GET /task/abc",
                json!({"id":"abc","status":{"status":"Closed","type":"closed","color":"#008844"}}),
            ),
            ("GET /user", json!({"user":{"id":7}})),
            ("GET /team/1/task", json!({"tasks":[]})),
        ]);
        let mut data = Data {
            team: "1".into(),
            me: "7".into(),
            synced: 1,
            jobs: vec![Job {
                id: "abc".into(),
                remote: "Testing".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let previous = data.clone();
        api.sync(&mut data).unwrap();
        assert!(data.jobs[0].inactive);
        assert_eq!(data.jobs[0].remote, "Closed");
        assert_eq!(data.jobs[0].remote_color, "#008844");
        let mut pet = crate::pet::Pet::default();
        assert_eq!(pet.sync(&previous, &data), 1);
        assert_eq!(pet.alerts[0].message(), "Đã chuyển sang Closed");
        let previous = data.clone();
        api.sync(&mut data).unwrap();
        assert_eq!(pet.sync(&previous, &data), 0);
        handle.join().unwrap();
    }
    #[test]
    fn quick_watch_checks_status_without_loading_comments_or_project() {
        let (api, handle) = fake(vec![(
            "GET /team/1/task?assignees[]=7&include_closed=false",
            json!({"tasks":[{"id":"abc","name":"Đơn hàng","status":{"status":"Testing"},"list":{"id":"11","name":"Mobile"},"date_updated":"200"}]}),
        )]);
        let old = Data {
            team: "1".into(),
            me: "7".into(),
            synced: 100,
            jobs: vec![Job {
                id: "abc".into(),
                remote: "Open".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let updated = api.watch_tasks(&old).unwrap();
        let mut pet = crate::pet::Pet::default();
        assert_eq!(pet.sync(&old, &updated), 1);
        assert_eq!(pet.alerts[0].message(), "Đã chuyển sang Testing");
        assert_eq!(pet.alerts[0].project, "Mobile");
        handle.join().unwrap();
    }
    #[test]
    fn lost_comment_ack_does_not_post_twice() {
        let mut p = crate::blank("1");
        p.tester = "2".into();
        let mut j = Job {
            id: "a".into(),
            owner: "1".into(),
            cfg: Some(p),
            phase: Question,
            start: 55,
            ..Default::default()
        };
        let (api, h) = fake(vec![
            ("GET /task/a/comment", json!({"comments":[]})),
            ("POST /task/a/comment", V::Null),
            (
                "GET /task/a/comment",
                json!({"comments":[{"id":8,"user":{"id":1},"comment_text":"[THS-55-0] test"}]}),
            ),
        ]);
        let mut saved = None;
        assert!(api
            .ask(&mut j, &mut |j| {
                saved = Some(j.clone());
                Ok(())
            })
            .is_err());
        let mut restored = saved.unwrap();
        api.ask(&mut restored, &mut |_| panic!()).unwrap();
        assert_eq!(restored.question, "8");
        assert_eq!(restored.phase, Wait);
        h.join().unwrap()
    }
    #[test]
    fn lost_upload_and_close_ack() {
        let mut p = crate::blank("1");
        p.done = "complete".into();
        p.apk = "app.apk".into();
        let mut j = Job {
            id: "test".into(),
            phase: Upload,
            start: now(),
            estimate: 200,
            cfg: Some(p),
            ..Default::default()
        };
        let dir = work(&j);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("app.apk");
        fs::write(&file, b"PK\x03\x04fixture").unwrap();
        j.digest = apk_digest(&file).unwrap();
        let name = format!("ths-test-{}-{}.apk", j.start, j.digest);
        let attached = json!({"attachments":[{"id":"att","title":name}]});
        let mut done = attached.clone();
        done["status"] = json!({"status":"complete"});
        done["time_estimate"] = json!(200);
        let (api, h) = fake(vec![
            ("GET /task/test", json!({"attachments":[]})),
            ("POST /task/test/attachment", V::Null),
            ("GET /task/test", attached.clone()),
            ("GET /task/test", attached),
            ("PUT /task/test", V::Null),
            ("GET /task/test", done),
        ]);
        let mut saved = None;
        assert!(run(&mut j, &api, &mut |job| {
            saved = Some(serde_json::to_string(job)?);
            Ok(())
        })
        .is_err());
        let mut restored: Job = serde_json::from_str(&saved.unwrap()).unwrap();
        run(&mut restored, &api, &mut |_| panic!()).unwrap();
        assert_eq!(restored.phase, Close);
        assert!(run(&mut restored, &api, &mut |_| panic!()).is_err());
        run(&mut restored, &api, &mut |_| panic!()).unwrap();
        assert_eq!(restored.phase, Done);
        h.join().unwrap();
        fs::remove_dir_all(dir).unwrap()
    }
}

#[cfg(all(test, unix))]
mod integration {
    use super::*;
    use crate::engine::{home, run, work};
    use std::{fs, os::unix::fs::PermissionsExt, process::Command};
    #[test]
    fn git_cli_build_upload_complete() {
        let root = home().join("dự án thử");
        fs::create_dir_all(&root).unwrap();
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .current_dir(&root)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        git(&["init", "-b", "develop"]);
        fs::write(root.join("cart.rs"), "fn payment() {}").unwrap();
        git(&["add", "cart.rs"]);
        git(&[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-m",
            "fixture",
        ]);
        let mut p = crate::blank("123");
        p.repo = root.display().to_string();
        let c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE state(id INTEGER PRIMARY KEY,body TEXT)")
            .unwrap();
        let mut data = Data::default();
        crate::engine::handle(&c, &mut data, crate::engine::Action::Link(p), &mut |_| {}).unwrap();
        let mut p = data.projects.pop().unwrap();
        assert_eq!(p.branch, "develop");
        assert!(p.md.is_empty() && p.active.is_empty() && p.done.is_empty() && p.tester.is_empty());
        let (api, h) = super::simulations::fake(vec![(
            "GET /list/123",
            json!({"statuses":[{"type":"custom","status":"in progress"},{"type":"closed","status":"complete"}]}),
        )]);
        let w = api.workflow(&json!({"list":{"id":"123"}})).unwrap();
        (p.active, p.done) = w.choose(&TaskOptions::default()).unwrap();
        h.join().unwrap();
        p.agent = root.join("adapter").display().to_string();
        fs::write(
            &p.agent,
            r#"#!/bin/sh
input=$(cat)
case "$input" in
  *build_apk*)
    mkdir -p "bin/debug"
    printf 'manifest' > AndroidManifest.xml
    /usr/bin/zip -q "bin/debug/mobile-v2.apk" AndroidManifest.xml || exit 1
    echo '{"status":"built","message":"OK"}'
    exit 0;;
esac
echo 'fn payment() { /* tested */ }' > cart.rs
echo '{"message":"OK","status":"review","reviewed":true,"tests_passed":true}'
"#,
        )
        .unwrap();
        fs::set_permissions(&p.agent, fs::Permissions::from_mode(0o700)).unwrap();
        p.apk_dir = "bin".into();
        let mut j = Job {
            id: "abc".into(),
            list: p.id.clone(),
            desc: "payment".into(),
            ..Default::default()
        };
        j.analyze(&p).unwrap();
        assert_eq!(j.phase, Ready);
        assert_eq!(git(&["branch", "--show-current"]), "develop");
        j.start(p, now()).unwrap();
        let task = json!({"list":{"id":"123"},"description":"payment"});
        let (api, h) = super::simulations::fake(vec![
            ("GET /task/abc", task),
            ("PUT /task/abc", json!({"status":{"status":"in progress"}})),
        ]);
        run(&mut j, &api, &mut |_| Ok(())).unwrap();
        assert_eq!(j.phase, Run);
        run(&mut j, &api, &mut |_| Ok(())).unwrap();
        assert_eq!(j.phase, Review);
        h.join().unwrap();
        assert_eq!(
            fs::read_to_string(root.join("cart.rs")).unwrap(),
            "fn payment() {}"
        );
        assert!(fs::read_to_string(work(&j).join("cart.rs"))
            .unwrap()
            .contains("tested"));
        j.finish().unwrap();
        run(&mut j, &api, &mut |_| Ok(())).unwrap();
        assert_eq!(j.phase, Upload);
        assert_eq!(j.cfg.as_ref().unwrap().apk, "bin/debug/mobile-v2.apk");
        let (api, h) = super::simulations::fake(vec![
            ("GET /task/abc", json!({"attachments":[]})),
            ("POST /task/abc/attachment", json!({"id":"apk"})),
            ("GET /task/abc", json!({"attachments":[{"id":"apk"}]})),
            (
                "PUT /task/abc",
                json!({"status":{"status":"complete"},"due_date":"999","time_estimate":j.estimate}),
            ),
        ]);
        run(&mut j, &api, &mut |_| Ok(())).unwrap();
        assert_eq!(j.phase, Close);
        run(&mut j, &api, &mut |_| Ok(())).unwrap();
        assert_eq!(j.phase, Done);
        h.join().unwrap();
        fs::remove_dir_all(work(&j)).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod workspace_tests {
    use super::simulations::fake;
    use super::*;
    #[test]
    fn token_only_sync() {
        let (api, h) = fake(vec![
            (
                "GET /team ",
                json!({"teams":[{"id":"123","name":"Mobile"}]}),
            ),
            ("GET /user ", json!({"user":{"id":9}})),
            ("GET /team/123/task?", json!({"tasks":[]})),
        ]);
        let mut d = Data::default();
        assert!(api.discover(&mut d, "").unwrap());
        assert_eq!(d.workspace_name, "Mobile");
        api.sync(&mut d).unwrap();
        h.join().unwrap();
    }
    #[test]
    fn many_workspaces_need_selection() {
        let teams = json!({"teams":[{"id":1,"name":"A"},{"id":"2","name":"B"}]});
        let (api, h) = fake(vec![("GET /team ", teams.clone()), ("GET /team ", teams)]);
        let mut d = Data::default();
        assert!(!api.discover(&mut d, "").unwrap());
        assert_eq!(d.choices.len(), 2);
        assert!(d.team.is_empty());
        assert!(api.discover(&mut d, "2").unwrap());
        assert_eq!(d.workspace_name, "B");
        h.join().unwrap();
    }
    #[test]
    fn no_access_preserves_previous_workspace() {
        let (api, h) = fake(vec![
            ("GET /team ", json!({"teams":[]})),
            ("GET /team ", json!({"teams":[{"id":1}]})),
        ]);
        let mut d = Data {
            team: "99".into(),
            ..Default::default()
        };
        for _ in 0..2 {
            assert!(api.discover(&mut d, "").is_err());
            assert_eq!(d.team, "99");
        }
        h.join().unwrap();
    }
}

pub fn task_tester(task: &V, owner: &str) -> String {
    let mut ids = std::collections::BTreeSet::new();
    for field in task["custom_fields"].as_array().into_iter().flatten() {
        if !matches!(
            id(&field["name"]).trim().to_lowercase().as_str(),
            "tester" | "qa" | "người kiểm thử"
        ) || field["type"] != "users"
        {
            continue;
        }
        for person in field["value"].as_array().into_iter().flatten() {
            let uid = if person.is_object() {
                id(&person["id"])
            } else {
                id(person)
            };
            if !uid.is_empty() && uid.bytes().all(|c| c.is_ascii_digit()) {
                ids.insert(uid);
            }
        }
    }
    if ids.len() == 1 && !ids.contains(owner) {
        ids.into_iter().next().unwrap()
    } else {
        String::new()
    }
}
fn workflow(list: &V) -> Workflow {
    let mut w = Workflow::default();
    for status in list["statuses"].as_array().into_iter().flatten() {
        let name = id(&status["status"]);
        if name.is_empty() {
            continue;
        }
        match status["type"].as_str() {
            Some("custom" | "active") => w.active.push(name),
            Some("closed" | "done") => w.done.push(name),
            _ => (),
        }
    }
    w
}
impl Workflow {
    pub fn choose(&self, opts: &TaskOptions) -> Result<(String, String)> {
        fn one(xs: &[String], selected: &str, aliases: &[&str]) -> Option<String> {
            if !selected.is_empty() {
                return xs.iter().find(|x| *x == selected).cloned();
            }
            let mut matching = xs
                .iter()
                .filter(|x| aliases.contains(&x.trim().to_lowercase().as_str()));
            let candidate = matching.next()?;
            matching.next().is_none().then(|| candidate.clone())
        }
        match (one(&self.active,&opts.active,&["in progress","đang làm","đang thực hiện","doing","đang xử lý"]),one(&self.done,&opts.done,&["complete","completed","done","hoàn tất","hoàn thành","đã xong","closed"])){
        (Some(a),Some(b)) if a!=b=>Ok((a,b)),
        _=>bail!("Chọn trạng thái bắt đầu và hoàn tất trong task. Nếu danh sách trống, kiểm tra workflow trên ClickUp.")
    }
    }
}
#[test]
fn per_task_workflow_and_tester() {
    let t = json!({"creator":{"id":99},"custom_fields":[{"type":"users","name":"Tester","value":[{"id":22}]}]});
    assert_eq!(task_tester(&t, "1"), "22");
    assert_eq!(task_tester(&t, "22"), "");
    assert_eq!(task_tester(&json!({"creator":{"id":99}}), "1"), "");
    let w = workflow(
        &json!({"statuses":[{"type":"custom","status":"Đang làm"},{"type":"closed","status":"Complete"}]}),
    );
    assert_eq!(
        w.choose(&TaskOptions::default()).unwrap(),
        ("Đang làm".into(), "Complete".into())
    );
    assert!(w
        .choose(&TaskOptions {
            active: "stale".into(),
            ..Default::default()
        })
        .is_err());
}
    #[test]
    fn android_tester_feedback_waits_for_new_scope_and_uses_remote_completion() {
        let mut job = Job {
            phase: Tester,
            start: 10,
            list: "123".into(),
            desc: "Original".into(),
            uploaded: "apk-1".into(),
            remote: "in progress".into(),
            cfg: Some(Project {
                active: "in progress".into(),
                done: "complete".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut task = json!({"list":{"id":"123"},"description":"Original","status":{"type":"custom"}});
        Api::tester_update(&mut job, &task);
        assert_eq!(job.phase, Tester);
        task["description"] = json!("Video button freezes");
        Api::tester_update(&mut job, &task);
        assert_eq!(job.phase, Tech);
        assert!(job.verified_reply && job.uploaded.is_empty());
        assert!(job.answer.contains("Video button freezes"));
        assert_eq!(job.start, 10);
        job.phase = Tester;
        job.uploaded = "apk-2".into();
        task["status"]["type"] = json!("closed");
        Api::tester_update(&mut job, &task);
        assert_eq!(job.phase, Done);
    }
