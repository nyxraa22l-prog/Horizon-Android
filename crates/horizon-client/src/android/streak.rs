//! The daily flame: open the launcher once a day to keep it lit.
//!
//! A day that is skipped puts the flame out. It can be brought back on the day the player
//! returns, at a cost of one restore per skipped day, with three restores each month.
//! Everything stays on the device, in `streak.txt` next to the launcher's other files.
use chrono::Datelike;
use std::path::{Path, PathBuf};

/// How many skipped days can be restored in one calendar month.
pub(super) const RESTORES_PER_MONTH: u32 = 3;
/// How many lit days are remembered for the week view.
const KEEP_DAYS: usize = 28;

#[derive(Clone, Debug, Default)]
pub(super) struct Streak {
    path: PathBuf,
    /// Days in a row that the flame has been lit, today included.
    pub count: u32,
    pub best: u32,
    last_day: i64,
    month: i64,
    restores_used: u32,
    /// The flame that went out today: its count, the days skipped and the day it happened.
    lost: Option<(u32, u32, i64)>,
    days: Vec<i64>,
    /// The streak card on Home is open.
    pub open: bool,
}

/// Local day number, month number (year * 12 + month) and weekday (Monday is 0) of now.
fn now() -> (i64, i64, i64) {
    let date = chrono::Local::now().date_naive();
    (
        date.num_days_from_ce() as i64,
        date.year() as i64 * 12 + date.month0() as i64,
        date.weekday().num_days_from_monday() as i64,
    )
}

impl Streak {
    pub fn load(home: &Path) -> Self {
        let path = home.join("streak.txt");
        let mut value = Self {
            path,
            ..Self::default()
        };
        if let Ok(text) = std::fs::read_to_string(&value.path) {
            for line in text.lines() {
                let Some((key, data)) = line.split_once('=') else {
                    continue;
                };
                let data = data.trim();
                match key.trim() {
                    "count" => value.count = data.parse().unwrap_or(0),
                    "best" => value.best = data.parse().unwrap_or(0),
                    "last_day" => value.last_day = data.parse().unwrap_or(0),
                    "month" => value.month = data.parse().unwrap_or(0),
                    "restores_used" => value.restores_used = data.parse().unwrap_or(0),
                    "lost" => {
                        let parts: Vec<i64> =
                            data.split(',').filter_map(|p| p.trim().parse().ok()).collect();
                        if parts.len() == 3 && parts[0] >= 0 && parts[1] > 0 {
                            value.lost = Some((parts[0] as u32, parts[1] as u32, parts[2]));
                        }
                    }
                    "days" => {
                        value.days = data.split(',').filter_map(|p| p.trim().parse().ok()).collect();
                    }
                    _ => {}
                }
            }
        }
        if value.refresh() {
            value.save();
        }
        value
    }

    pub fn save(&self) {
        let days: Vec<String> = self.days.iter().map(|d| d.to_string()).collect();
        let mut text = format!(
            "count={}\nbest={}\nlast_day={}\nmonth={}\nrestores_used={}\ndays={}\n",
            self.count,
            self.best,
            self.last_day,
            self.month,
            self.restores_used,
            days.join(",")
        );
        if let Some((count, missed, day)) = self.lost {
            text.push_str(&format!("lost={count},{missed},{day}\n"));
        }
        let _ = std::fs::write(&self.path, text);
    }

    fn mark(&mut self, day: i64) {
        if !self.days.contains(&day) {
            self.days.push(day);
            self.days.sort_unstable();
            if self.days.len() > KEEP_DAYS {
                let extra = self.days.len() - KEEP_DAYS;
                self.days.drain(0..extra);
            }
        }
    }

    /// Lights today's flame if it is not lit yet. Returns true when something changed
    /// (so the caller saves).
    pub fn refresh(&mut self) -> bool {
        let (day, month, _) = now();
        self.refresh_at(day, month)
    }

    fn refresh_at(&mut self, day: i64, month: i64) -> bool {
        let mut changed = false;
        if self.month != month {
            self.month = month;
            self.restores_used = 0;
            changed = true;
        }
        if let Some((_, _, lost_day)) = self.lost
            && lost_day != day
        {
            self.lost = None;
            changed = true;
        }
        if self.last_day == day {
            return changed;
        }
        let missed = day - self.last_day - 1;
        if self.last_day == 0 || missed < 0 {
            // First start, or the clock went backwards: start a fresh flame.
            self.count = 1;
        } else if missed == 0 {
            self.count += 1;
        } else {
            if self.count > 0 {
                self.lost = Some((self.count, missed.min(10_000) as u32, day));
            }
            self.count = 1;
        }
        self.last_day = day;
        self.mark(day);
        self.best = self.best.max(self.count);
        true
    }

    pub fn restores_left(&self) -> u32 {
        RESTORES_PER_MONTH.saturating_sub(self.restores_used)
    }

    /// The flame that went out today, as (days it had, days skipped), while it can still be restored.
    pub fn lost(&self) -> Option<(u32, u32)> {
        self.lost.map(|(count, missed, _)| (count, missed))
    }

    pub fn can_restore(&self) -> bool {
        self.lost()
            .is_some_and(|(_, missed)| missed <= self.restores_left())
    }

    /// Brings the flame back: the skipped days count as lit, and each costs one restore.
    pub fn restore(&mut self) -> bool {
        let Some((count, missed, lost_day)) = self.lost else {
            return false;
        };
        if missed > self.restores_left() {
            return false;
        }
        let (day, _, _) = now();
        if lost_day != day {
            return false;
        }
        for back in 1..=missed as i64 {
            self.mark(day - back);
        }
        self.restores_used += missed;
        self.count = count + missed + 1;
        self.best = self.best.max(self.count);
        self.lost = None;
        self.save();
        true
    }

    /// Which days of this week (Monday first) have a lit flame, and which one is today.
    pub fn week(&self) -> ([bool; 7], usize) {
        let (day, _, weekday) = now();
        let start = day - weekday;
        let mut lit = [false; 7];
        for (i, slot) in lit.iter_mut().enumerate() {
            *slot = self.days.contains(&(start + i as i64));
        }
        (lit, weekday as usize)
    }
}
