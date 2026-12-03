//! Task scheduler (Laravel `Schedule`, `schedule:run`). 5-field cron.

use chrono::{Datelike, Timelike};

pub struct Scheduler {
    tasks: Vec<Task>,
}

pub struct Task {
    pub name: String,
    pub cron: Cron,
    pub callback: Box<dyn Fn() + Send + Sync>,
}

impl Default for Scheduler {
    fn default() -> Self {
        Scheduler { tasks: Vec::new() }
    }
}

impl Scheduler {
    pub fn new() -> Self {
        Scheduler::default()
    }

    /// Schedule a task. `cron` is a 5-field expression, or use helpers.
    pub fn schedule<F: Fn() + Send + Sync + 'static>(&mut self, name: &str, cron: &str, f: F) {
        self.tasks.push(Task {
            name: name.to_string(),
            cron: Cron::parse(cron),
            callback: Box::new(f),
        });
    }

    pub fn every_minute<F: Fn() + Send + Sync + 'static>(&mut self, name: &str, f: F) {
        self.schedule(name, "* * * * *", f);
    }

    pub fn every_five_minutes<F: Fn() + Send + Sync + 'static>(&mut self, name: &str, f: F) {
        self.schedule(name, "*/5 * * * *", f);
    }

    pub fn hourly<F: Fn() + Send + Sync + 'static>(&mut self, name: &str, f: F) {
        self.schedule(name, "0 * * * *", f);
    }

    pub fn daily<F: Fn() + Send + Sync + 'static>(&mut self, name: &str, f: F) {
        self.schedule(name, "0 0 * * *", f);
    }

    pub fn daily_at<F: Fn() + Send + Sync + 'static>(&mut self, name: &str, time: &str, f: F) {
        // time "HH:MM"
        let mut parts = time.split(':');
        let h = parts.next().unwrap_or("0");
        let m = parts.next().unwrap_or("0");
        self.schedule(name, &format!("{m} {h} * * *"), f);
    }

    pub fn weekly<F: Fn() + Send + Sync + 'static>(&mut self, name: &str, f: F) {
        self.schedule(name, "0 0 * * 0", f);
    }

    pub fn monthly<F: Fn() + Send + Sync + 'static>(&mut self, name: &str, f: F) {
        self.schedule(name, "0 0 1 * *", f);
    }

    /// Run tasks that are due at `now`. Returns names run.
    pub fn run_due(&self, now: chrono::DateTime<chrono::Utc>) -> Vec<String> {
        let mut ran = Vec::new();
        for t in &self.tasks {
            if t.cron.matches(now) {
                (t.callback)();
                ran.push(t.name.clone());
            }
        }
        ran
    }

    /// Run all tasks whose cron matches the current minute.
    pub fn run(&self) -> Vec<String> {
        self.run_due(chrono::Utc::now())
    }

    pub fn tasks(&self) -> &[Task] {
        &self.tasks
    }
}

/// 5-field cron expression.
#[derive(Clone, Debug)]
pub struct Cron {
    pub minute: Vec<u32>,       // 0-59
    pub hour: Vec<u32>,         // 0-23
    pub day_of_month: Vec<u32>, // 1-31
    pub month: Vec<u32>,        // 1-12
    pub day_of_week: Vec<u32>,  // 0-6 (0=Sunday)
}

impl Cron {
    pub fn parse(expr: &str) -> Cron {
        let fields: Vec<&str> = expr.split_whitespace().collect();
        let get = |i: usize| fields.get(i).copied().unwrap_or("*");
        Cron {
            minute: parse_field(get(0), 0, 59),
            hour: parse_field(get(1), 0, 23),
            day_of_month: parse_field(get(2), 1, 31),
            month: parse_field(get(3), 1, 12),
            day_of_week: parse_field(get(4), 0, 6),
        }
    }

    pub fn matches(&self, dt: chrono::DateTime<chrono::Utc>) -> bool {
        let minute = dt.minute();
        let hour = dt.hour();
        let dom = dt.day();
        let month = dt.month();
        let dow = dt.weekday().num_days_from_sunday();
        self.minute.contains(&minute)
            && self.hour.contains(&hour)
            && self.day_of_month.contains(&dom)
            && self.month.contains(&month)
            && self.day_of_week.contains(&dow)
    }
}

fn parse_field(field: &str, min: u32, max: u32) -> Vec<u32> {
    let mut out = Vec::new();
    for part in field.split(',') {
        let part = part.trim();
        if part == "*" {
            out.extend(min..=max);
            continue;
        }
        // step: */n or a-b/n
        let (range_part, step) = match part.split_once('/') {
            Some((r, s)) => (r, s.parse::<u32>().unwrap_or(1).max(1)),
            None => (part, 1),
        };
        let (start, end) = if range_part == "*" {
            (min, max)
        } else if let Some((a, b)) = range_part.split_once('-') {
            (a.parse().unwrap_or(min), b.parse().unwrap_or(max))
        } else {
            let v: u32 = range_part.parse().unwrap_or(min);
            (v, v)
        };
        let mut v = start;
        while v <= end {
            out.push(v);
            v += step;
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}
