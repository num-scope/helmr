use super::*;
pub(super) const TITLE: &str = "/automation";
pub(super) fn zone() -> String {
    iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into())
}
pub(super) fn default_rule(m: &Model) -> Rule {
    let bot = active_bot(m)
        .filter(|b| !b.paused)
        .or_else(|| m.bots.iter().find(|b| !b.paused));
    let folder = bot
        .filter(|b| !b.folder.is_empty())
        .map(|b| &b.folder)
        .unwrap_or(&m.prefs.folder);
    Rule {
        steps: vec![Step {
            bot: bot.map(|b| b.id.clone()).unwrap_or_default(),
            folder: folder.clone(),
            ..Default::default()
        }],
        zone: zone(),
        schedule: "0 9 * * 1-5".into(),
        notify: true,
        ..Default::default()
    }
}

pub(super) fn describe(rule: &mut Rule, text: &str) -> bool {
    use regex::Regex;
    use std::sync::LazyLock;
    static CLOCK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)(?:at\s+)?(上午|早上|下午|晚上)?\s*([0-9]{1,2}|十[一二]?|[一二三四五六七八九])(?:(?:[:：]([0-9]{1,2})|点(半|[0-9]{1,2}分?)?)\s*(am\b|pm\b)?|\s*(am\b|pm\b))"
    ).unwrap()
    });
    static WEEK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?:每个?)?(?:星期|周)[一二三四五六日天](?:\s*[、，,和及至到-]\s*(?:星期|周)?[一二三四五六日天])*"
    ).unwrap()
    });
    static REPEAT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^(?:每个?工作日|每[天日]|明天|每小时|每月[0-9]{1,2}[日号]?|(?:every\s+)?(?:weekdays?|monday|tuesday|wednesday|thursday|friday|saturday|sunday|hour|day)\b|daily\b|tomorrow\b|hourly\b)"
    ).unwrap()
    });
    let s = text.to_lowercase();
    let has = |terms: &[&str]| terms.iter().any(|t| s.contains(t));
    let text = text.trim();
    rule.trigger = if has(&["webhook"]) {
        Trigger::Webhook
    } else if has(&["执行失败", "对话失败", "turn fails"]) {
        Trigger::Failure
    } else if has(&["本轮", "每轮", "编码结束", "对话结束", "after each turn"]) {
        Trigger::Review
    } else if has(&["重新连接", "恢复连接", "on reconnect"]) {
        Trigger::Reconnect
    } else if has(&["每次提交", "新提交", "after each commit"]) && !s.contains("有新提交才")
    {
        Trigger::Commit
    } else if has(&["巡检", "inspect"]) {
        Trigger::Patrol
    } else {
        Trigger::Schedule
    };
    rule.changed_only = rule.timed() && has(&["有变更才", "有新提交才", "only if changed"]);
    let clock = CLOCK.captures(text);
    let mut hour = 9;
    let mut minute = 0;
    if let Some(c) = &clock {
        hour = c[2].parse().unwrap_or_else(|_| {
            [
                "", "一", "二", "三", "四", "五", "六", "七", "八", "九", "十", "十一", "十二",
            ]
            .iter()
            .position(|&v| v == &c[2])
            .unwrap_or(9)
        });
        let part = c.get(3).or(c.get(4)).map_or("", |m| m.as_str());
        minute = if part == "半" {
            30
        } else {
            part.trim_end_matches('分').parse::<usize>().unwrap_or(0)
        };
        let period = c
            .get(1)
            .or(c.get(5))
            .or(c.get(6))
            .map_or("", |m| m.as_str())
            .to_lowercase();
        if matches!(period.as_str(), "下午" | "晚上" | "pm") && hour < 12 {
            hour += 12;
        }
        if matches!(period.as_str(), "上午" | "早上" | "am") && hour == 12 {
            hour = 0;
        }
    }
    let mut flags = [false; 7];
    for span in WEEK.find_iter(text) {
        let mut start = None;
        let mut range = false;
        for c in span.as_str().replace('天', "日").chars() {
            if "至到-".contains(c) {
                range = true;
            }
            if let Some(n) = "一二三四五六日".chars().position(|v| v == c) {
                flags[n] = true;
                if range && let Some(a) = start {
                    for d in a..=if n < a { n + 7 } else { n } {
                        flags[d % 7] = true;
                    }
                }
                start = Some(n);
                range = false;
            }
        }
    }
    let day = [
        ("一", "monday"),
        ("二", "tuesday"),
        ("三", "wednesday"),
        ("四", "thursday"),
        ("五", "friday"),
        ("六", "saturday"),
        ("日", "sunday"),
    ]
    .iter()
    .enumerate()
    .filter(|(i, (_, en))| flags[*i] || s.contains(en))
    .map(|(i, _)| ((i + 1) % 7).to_string())
    .collect::<Vec<_>>()
    .join(",");
    let week = if has(&["工作日", "weekday"]) {
        "1-5"
    } else if !day.is_empty() {
        &day
    } else if has(&["每周", "weekly"]) {
        "1"
    } else {
        "*"
    };
    let mut body = text;
    if rule.timed() {
        for _ in 0..3 {
            if let Some(prefix) = WEEK
                .find(body)
                .filter(|m| m.start() == 0)
                .or_else(|| REPEAT.find(body))
                .or_else(|| CLOCK.find(body).filter(|m| m.start() == 0))
            {
                body = body[prefix.end()..].trim_start_matches([' ', '，', ',']);
            } else {
                break;
            }
        }
    } else {
        for prefix in [
            "每次提交后",
            "对话执行失败时",
            "对话失败时",
            "重新连接时",
            "每轮对话结束后",
            "after each commit",
            "when a turn fails",
            "after each turn",
            "on reconnect",
        ] {
            if s.trim_start().starts_with(prefix) {
                body = text[prefix.len()..].trim_start_matches([' ', ',', '，']);
                break;
            }
        }
    }
    if body.is_empty() {
        body = text;
    }
    let (name, prompt) = match body {
        "巡检文档与代码是否一致" => (
            "文档一致性巡检",
            "比对文档与代码，列出不一致的位置、依据和修订建议",
        ),
        "inspect docs for discrepancies with code" => (
            "Documentation consistency",
            "Compare documentation to code. List discrepancies with locations and suggested corrections.",
        ),
        "检查变更，列出可能遗漏的测试" => ("提交测试检查", body),
        "分析原因并给出重试建议" => ("执行失败分析", body),
        _ => (
            body.split(['，', ',', '。', '\n']).next().unwrap_or(body),
            body,
        ),
    };
    rule.name = name.chars().take(30).collect();
    rule.steps[0].prompt = prompt.into();
    rule.schedule = if has(&["明天", "tomorrow"]) {
        let date = format_time(super::form::now() + 86_400_000, &rule.zone);
        format!("ONCE {} {hour:02}:{minute:02}", &date[..10])
    } else if let Some((_, month)) = s.split_once("每月") {
        let date = month
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>();
        let date = date.parse::<u8>().unwrap_or(1);
        format!("{minute} {hour} {date} * *")
    } else if has(&["每小时", "hourly"]) {
        format!("{minute} * * * *")
    } else {
        format!("{minute} {hour} * * {week}")
    };
    rule.timed()
        && ((clock.is_none() && !has(&["每小时", "hourly"]))
            || (!REPEAT.is_match(text) && day.is_empty())
            || CLOCK.find_iter(text).nth(1).is_some()
            || has(&[
                "隔周",
                "每隔",
                "时区",
                "时间",
                "utc",
                "gmt",
                "点一刻",
                "点三刻",
                "except",
                "every other",
            ]))
}

pub(super) fn request(m: &Model, r: &Rule, text: &str) -> Rule {
    let projects = m
        .prefs
        .workspace
        .root_projects()
        .take(20)
        .map(|p| crate::folder(&p.folder))
        .collect::<Vec<_>>();
    let bots = m
        .bots
        .iter()
        .filter(|b| !b.paused)
        .map(|b| b.name.as_str())
        .collect::<Vec<_>>();
    let request = format!(
        r#"Create a proposal only. Do not run tools, edit files or execute the user's task.
Return only JSON of this shape: {{"name":"...","trigger":"schedule","schedule":"0 9 * * 1-5","steps":[{{"bot":"name","folder":"project name","mode":"read","prompt":"task","after":[]}}]}}
Triggers: manual for immediate multi-project plans, schedule, patrol, review for changed turns, commit, failure, webhook. Use five-field cron or ONCE YYYY-MM-DD HH:MM, time zone {}. Modes: read or isolate. Use zero-based indexes of preceding steps in after. Independent steps may run in parallel.
Projects: {projects:?}. Bots: {bots:?}. Request: {text}"#,
        r.zone
    );
    let mut step = r.steps[0].clone();
    step.prompt = request;
    step.mode = Mode::Read;
    step.include_edits = false;
    Rule {
        trigger: Trigger::Manual,
        name: TITLE.into(),
        steps: vec![step],
        ..Default::default()
    }
}
pub(super) fn read(m: &Model, result: &str) -> Option<Rule> {
    let mut r: Rule =
        serde_json::from_str(result.get(result.find('{')?..=result.rfind('}')?)?).ok()?;
    if r.steps.is_empty() || r.steps.len() > 12 {
        return None;
    }
    for (i, s) in r.steps.iter_mut().enumerate() {
        let bot = m.bots.iter().find(|b| b.name == s.bot && !b.paused)?;
        s.bot = bot.id.clone();
        if !bot.folder.is_empty() {
            s.folder = bot.folder.clone()
        } else {
            let mut folders = m
                .prefs
                .workspace
                .root_projects()
                .filter(|p| crate::folder(&p.folder) == s.folder);
            let project = folders.next()?;
            if folders.next().is_some() {
                return None;
            }
            s.folder = project.folder.clone();
        }
        if s.after.iter().any(|v| *v >= i) {
            return None;
        }
        s.include_edits = false;
        if s.mode == Mode::Current {
            s.mode = Mode::Isolate
        }
    }
    Some(Rule {
        name: r.name,
        steps: r.steps,
        trigger: r.trigger,
        schedule: r.schedule,
        zone: zone(),
        notify: true,
        ..Default::default()
    })
}

#[test]
fn local_previews() {
    let mut r = Rule {
        steps: vec![Step::default()],
        ..Default::default()
    };
    describe(&mut r, "每周五下午四点巡检文档");
    assert_eq!(r.schedule, "0 16 * * 5");
    assert_eq!(r.trigger, Trigger::Patrol);
    describe(&mut r, "every weekday at 08:30 inspect changes");
    assert_eq!(r.schedule, "30 8 * * 1-5");
    assert_eq!(r.steps[0].prompt, "inspect changes");
    assert!(!describe(&mut r, "每周一、三、五下午四点半巡检文档"));
    assert_eq!(r.schedule, "30 16 * * 1,3,5");
    assert_eq!(r.steps[0].prompt, "巡检文档");
    assert!(!describe(
        &mut r,
        "每个工作日上午九点巡检文档与代码是否一致"
    ));
    assert_eq!(r.name, "文档一致性巡检");
    assert!(describe(&mut r, "抽空巡检文档"));
    describe(&mut r, "每天早上九点有新提交才巡检");
    assert!(r.changed_only && r.trigger == Trigger::Patrol);
}
