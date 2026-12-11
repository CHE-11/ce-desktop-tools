use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::model::{
    DailyBucket, ModelUsage, ProjectUsage, SessionUsage, Tokens, Tool, ToolStatus, ToolUsage,
    UsageRecord, UsageTotals,
};
use super::pricing;
use super::time::{civil_from_days, day_label, days_from_civil, local_day};

/// A session counts as running for this long after its last request.
const RUNNING_MS: i64 = 10 * 60_000;
const MAX_SESSIONS: usize = 300;
const MAX_PROJECTS: usize = 100;
const MAX_DAYS: i64 = 366;
const DAILY_MODELS: usize = 8;
pub const OTHER_MODEL: &str = "Other";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    Today,
    Week,
    Month30,
    ThisMonth,
    All,
}

impl Range {
    pub fn parse(value: &str) -> Range {
        match value.trim() {
            "today" => Range::Today,
            "7d" => Range::Week,
            "30d" => Range::Month30,
            "month" => Range::ThisMonth,
            _ => Range::All,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Range::Today => "today",
            Range::Week => "7d",
            Range::Month30 => "30d",
            Range::ThisMonth => "month",
            Range::All => "all",
        }
    }

    fn first_day(self, today: i64) -> Option<i64> {
        match self {
            Range::Today => Some(today),
            Range::Week => Some(today - 6),
            Range::Month30 => Some(today - 29),
            Range::ThisMonth => {
                let (year, month, _) = civil_from_days(today);
                Some(days_from_civil(year, month, 1))
            }
            Range::All => None,
        }
    }
}

#[derive(Default)]
struct Sum {
    tokens: Tokens,
    cost: f64,
    unpriced: u64,
    requests: u64,
    last: Option<i64>,
}

impl Sum {
    fn add(&mut self, record: &UsageRecord, cost: Option<f64>) {
        self.tokens.add(&record.tokens);
        match cost {
            Some(cost) => self.cost += cost,
            None => self.unpriced += record.tokens.total(),
        }
        self.requests += record.requests as u64;
        self.last = Some(self.last.map_or(record.at, |last| last.max(record.at)));
    }
}

#[derive(Default)]
struct SessionSum {
    sum: Sum,
    first: i64,
    project: String,
    models: HashMap<String, u64>,
}

#[derive(Default)]
struct ProjectSum {
    sum: Sum,
    tools: BTreeSet<Tool>,
    sessions: HashSet<(Tool, String)>,
}

#[derive(Default)]
struct DaySum {
    tokens: u64,
    cost: f64,
    by_tool: BTreeMap<Tool, u64>,
    by_tool_cost: BTreeMap<Tool, f64>,
    by_model: HashMap<String, (u64, f64)>,
}

pub struct Built {
    pub totals: UsageTotals,
    pub daily: Vec<DailyBucket>,
    pub daily_models: Vec<String>,
    pub tools: Vec<ToolUsage>,
    pub models: Vec<ModelUsage>,
    pub projects: Vec<ProjectUsage>,
    pub sessions: Vec<SessionUsage>,
}

/// Reported cost when the tool gives one, otherwise the list-price estimate.
fn record_cost(record: &UsageRecord) -> Option<f64> {
    record
        .cost
        .or_else(|| pricing::cost(&record.model, &record.tokens))
}

pub fn build<'a>(
    records: impl Iterator<Item = &'a UsageRecord>,
    statuses: &[(Tool, ToolStatus)],
    range: Range,
    offset_minutes: i32,
    now: i64,
) -> Built {
    let today = local_day(now, offset_minutes);
    let first_day = range.first_day(today);
    let mut seen = HashSet::new();

    let mut totals = Sum::default();
    let mut last_hour = 0u64;
    let mut tools: BTreeMap<Tool, (Sum, HashSet<String>)> = BTreeMap::new();
    let mut models: HashMap<String, (Sum, BTreeSet<Tool>, bool)> = HashMap::new();
    let mut projects: HashMap<String, ProjectSum> = HashMap::new();
    let mut sessions: HashMap<(Tool, String), SessionSum> = HashMap::new();
    let mut days: BTreeMap<i64, DaySum> = BTreeMap::new();

    for record in records {
        if let Some(key) = record.dedupe {
            if !seen.insert(key) {
                continue;
            }
        }
        if now - record.at <= 3_600_000 && record.at <= now + 60_000 {
            last_hour += record.tokens.total();
        }
        let day = local_day(record.at, offset_minutes);
        if first_day.is_some_and(|first| day < first) {
            continue;
        }
        let cost = record_cost(record);
        let total = record.tokens.total();
        totals.add(record, cost);

        let tool = tools.entry(record.tool).or_default();
        tool.0.add(record, cost);
        if !record.session.is_empty() {
            tool.1.insert(record.session.to_string());
        }

        let model = models
            .entry(record.model.to_string())
            .or_insert_with(|| (Sum::default(), BTreeSet::new(), true));
        model.0.add(record, cost);
        model.1.insert(record.tool);
        model.2 &= cost.is_some();

        if !record.project.is_empty() {
            let project = projects.entry(record.project.to_string()).or_default();
            project.sum.add(record, cost);
            project.tools.insert(record.tool);
            if !record.session.is_empty() {
                project
                    .sessions
                    .insert((record.tool, record.session.to_string()));
            }
        }

        if !record.session.is_empty() {
            let session = sessions
                .entry((record.tool, record.session.to_string()))
                .or_insert_with(|| SessionSum {
                    first: record.at,
                    project: record.project.to_string(),
                    ..SessionSum::default()
                });
            session.sum.add(record, cost);
            session.first = session.first.min(record.at);
            if session.project.is_empty() && !record.project.is_empty() {
                session.project = record.project.to_string();
            }
            *session.models.entry(record.model.to_string()).or_default() += total;
        }

        let bucket = days.entry(day).or_default();
        bucket.tokens += total;
        bucket.cost += cost.unwrap_or(0.0);
        *bucket.by_tool.entry(record.tool).or_default() += total;
        *bucket.by_tool_cost.entry(record.tool).or_default() += cost.unwrap_or(0.0);
        let by_model = bucket.by_model.entry(record.model.to_string()).or_default();
        by_model.0 += total;
        by_model.1 += cost.unwrap_or(0.0);
    }

    let mut model_list: Vec<ModelUsage> = models
        .into_iter()
        .map(|(model, (sum, tools, priced))| ModelUsage {
            model,
            tools: tools.into_iter().collect(),
            tokens: sum.tokens.into(),
            cost: sum.cost,
            priced,
            requests: sum.requests,
            last_active: sum.last,
        })
        .collect();
    model_list.sort_by(|a, b| {
        b.tokens
            .total
            .cmp(&a.tokens.total)
            .then_with(|| a.model.cmp(&b.model))
    });
    let daily_models: Vec<String> = model_list
        .iter()
        .take(DAILY_MODELS)
        .map(|model| model.model.clone())
        .collect();
    let named: HashSet<&str> = daily_models.iter().map(String::as_str).collect();

    let daily = daily_buckets(days, first_day, today, &named);

    let tool_list: Vec<ToolUsage> = statuses
        .iter()
        .map(|(tool, status)| {
            let (sum, session_ids) = tools.remove(tool).unwrap_or_default();
            ToolUsage {
                tool: *tool,
                label: tool.label().to_string(),
                tokens: sum.tokens.into(),
                cost: sum.cost,
                unpriced_tokens: sum.unpriced,
                sessions: session_ids.len() as u32,
                requests: sum.requests,
                last_active: sum.last,
                status: status.clone(),
            }
        })
        .collect();

    let mut project_list: Vec<ProjectUsage> = projects
        .into_iter()
        .map(|(path, project)| ProjectUsage {
            project: folder_name(&path),
            path,
            tools: project.tools.into_iter().collect(),
            tokens: project.sum.tokens.into(),
            cost: project.sum.cost,
            sessions: project.sessions.len() as u32,
            requests: project.sum.requests,
            last_active: project.sum.last,
        })
        .collect();
    project_list.sort_by(|a, b| b.tokens.total.cmp(&a.tokens.total));
    project_list.truncate(MAX_PROJECTS);

    let session_count = sessions.len() as u32;
    let mut session_list: Vec<SessionUsage> = sessions
        .into_iter()
        .map(|((tool, id), session)| {
            let last = session.sum.last.unwrap_or(session.first);
            let model = session
                .models
                .into_iter()
                .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
                .map(|(model, _)| model)
                .unwrap_or_default();
            SessionUsage {
                id,
                tool,
                project: folder_name(&session.project),
                path: session.project,
                model,
                tokens: session.sum.tokens.into(),
                cost: session.sum.cost,
                priced: session.sum.unpriced == 0,
                requests: session.sum.requests,
                started_at: session.first,
                last_active: last,
                running: now - last < RUNNING_MS,
            }
        })
        .collect();
    session_list.sort_by(|a, b| b.last_active.cmp(&a.last_active));
    session_list.truncate(MAX_SESSIONS);

    let active_tools = tool_list
        .iter()
        .filter(|tool| tool.tokens.total > 0 || tool.requests > 0)
        .count() as u32;
    Built {
        totals: UsageTotals {
            tokens: totals.tokens.into(),
            cost: totals.cost,
            unpriced_tokens: totals.unpriced,
            sessions: session_count,
            requests: totals.requests,
            active_tools,
            last_hour_tokens: last_hour,
            burn_rate: last_hour as f64 / 60.0,
        },
        daily,
        daily_models,
        tools: tool_list,
        models: model_list,
        projects: project_list,
        sessions: session_list,
    }
}

/// One bucket for every day in the range, including days with no use, newest last.
fn daily_buckets(
    mut days: BTreeMap<i64, DaySum>,
    first_day: Option<i64>,
    today: i64,
    named: &HashSet<&str>,
) -> Vec<DailyBucket> {
    let earliest = days.keys().next().copied().unwrap_or(today);
    let start = first_day
        .unwrap_or(earliest)
        .max(today - MAX_DAYS + 1)
        .min(today);
    (start..=today)
        .map(|day| {
            let sum = days.remove(&day).unwrap_or_default();
            let mut by_model = BTreeMap::new();
            let mut by_model_cost = BTreeMap::new();
            for (model, (tokens, cost)) in sum.by_model {
                let key = if named.contains(model.as_str()) {
                    model
                } else {
                    OTHER_MODEL.to_string()
                };
                *by_model.entry(key.clone()).or_insert(0) += tokens;
                *by_model_cost.entry(key).or_insert(0.0) += cost;
            }
            DailyBucket {
                day: day_label(day),
                tokens: sum.tokens,
                cost: sum.cost,
                by_tool: sum.by_tool,
                by_tool_cost: sum.by_tool_cost,
                by_model,
                by_model_cost,
            }
        })
        .collect()
}

/// The last part of a Windows or POSIX path.
pub fn folder_name(path: &str) -> String {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_usage::model::SourceState;
    use crate::ai_usage::time::parse_iso;
    use std::sync::Arc;

    fn record(
        tool: Tool,
        at: &str,
        model: &str,
        session: &str,
        project: &str,
        input: u64,
        dedupe: Option<u64>,
    ) -> UsageRecord {
        UsageRecord {
            tool,
            at: parse_iso(at).unwrap(),
            model: Arc::from(model),
            session: Arc::from(session),
            project: Arc::from(project),
            tokens: Tokens {
                input,
                output: 10,
                ..Tokens::default()
            },
            cost: None,
            requests: 1,
            dedupe,
        }
    }

    fn statuses() -> Vec<(Tool, ToolStatus)> {
        vec![
            (Tool::Claude, ToolStatus::new(SourceState::Ok, None, None)),
            (Tool::Codex, ToolStatus::new(SourceState::Ok, None, None)),
        ]
    }

    #[test]
    fn ranges_filter_by_local_day_and_duplicates_count_once() {
        let now = parse_iso("2026-12-10T17:35:00Z").unwrap();
        let records = vec![
            record(
                Tool::Claude,
                "2026-12-10T17:30:00Z",
                "claude-sonnet-4-5",
                "s1",
                "C:\\Repos\\app",
                1000,
                Some(1),
            ),
            record(
                Tool::Claude,
                "2026-12-10T17:31:00Z",
                "claude-sonnet-4-5",
                "s1",
                "C:\\Repos\\app",
                1000,
                Some(1),
            ),
            record(
                Tool::Codex,
                "2026-12-09T12:00:00Z",
                "gpt-5-codex",
                "c1",
                "C:\\Repos\\api",
                500,
                None,
            ),
            record(
                Tool::Codex,
                "2026-11-01T12:00:00Z",
                "mystery",
                "c2",
                "",
                100,
                None,
            ),
        ];

        let today = build(records.iter(), &statuses(), Range::Today, -420, now);
        assert_eq!(today.totals.tokens.total, 1010);
        assert_eq!(today.totals.sessions, 1);
        assert_eq!(today.daily.len(), 1);
        assert_eq!(today.totals.last_hour_tokens, 1010);
        assert!(today.sessions[0].running);
        assert_eq!(today.projects[0].project, "app");

        let week = build(records.iter(), &statuses(), Range::Week, -420, now);
        assert_eq!(week.totals.tokens.total, 1520);
        assert_eq!(week.daily.len(), 7);
        assert_eq!(week.tools.len(), 2);
        assert_eq!(week.tools[1].sessions, 1);

        let all = build(records.iter(), &statuses(), Range::All, -420, now);
        assert_eq!(all.totals.tokens.total, 1630);
        assert_eq!(all.totals.unpriced_tokens, 110);
        assert_eq!(all.daily.first().unwrap().day, "2026-11-01");
        assert_eq!(all.daily.last().unwrap().day, "2026-12-10");
        let mystery = all
            .models
            .iter()
            .find(|model| model.model == "mystery")
            .unwrap();
        assert!(!mystery.priced);
    }

    #[test]
    fn this_month_starts_on_the_first() {
        let now = parse_iso("2026-12-10T18:00:00Z").unwrap();
        let records = vec![record(
            Tool::Claude,
            "2026-11-30T12:00:00Z",
            "claude-sonnet-4-5",
            "s",
            "",
            1,
            None,
        )];
        let month = build(records.iter(), &statuses(), Range::ThisMonth, 0, now);
        assert_eq!(month.totals.tokens.total, 0);
        assert_eq!(month.daily.first().unwrap().day, "2026-12-01");
    }

    #[test]
    fn folder_names_handle_both_separators() {
        assert_eq!(folder_name("C:\\Repos\\app\\"), "app");
        assert_eq!(folder_name("/home/me/api"), "api");
        assert_eq!(folder_name("abc123"), "abc123");
    }
}
