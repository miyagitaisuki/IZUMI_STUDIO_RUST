//! YouTube Data API daily quota ledger and publish slot scheduling.
//!
//! Ports `apps/opencut/scripts/youtube_quota.py` to Rust: tracks daily 10,000-unit quota
//! keyed by US Pacific date (with exact US DST transition rules), writes `quota.json`
//! atomically, supports spend/refund, and computes long-form & Shorts schedule slots.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{
    DateTime, Datelike, Duration, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, Offset,
    TimeZone, Timelike, Utc, Weekday,
};
use serde::{Deserialize, Serialize};

use crate::SyncError;

/// Default YouTube Data API daily quota limit (10,000 units/day).
pub const DEFAULT_DAILY_LIMIT: u64 = 10_000;

/// Quota cost of `videos.insert`.
pub const COST_VIDEOS_INSERT: u64 = 1600;
/// Quota cost of `captions.insert`.
pub const COST_CAPTIONS_INSERT: u64 = 400;
/// Quota cost of `thumbnails.set`.
pub const COST_THUMBNAILS_SET: u64 = 50;
/// Quota cost of `playlists.insert`.
pub const COST_PLAYLISTS_INSERT: u64 = 50;
/// Quota cost of `playlistItems.insert`.
pub const COST_PLAYLIST_ITEMS_INSERT: u64 = 50;

/// Long-form publish weekdays: Tuesday, Thursday, Saturday.
pub const LONG_WEEKDAYS: &[Weekday] = &[Weekday::Tue, Weekday::Thu, Weekday::Sat];

/// Shorts publish weekdays: Monday, Wednesday, Friday.
pub const SHORTS_WEEKDAYS: &[Weekday] = &[Weekday::Mon, Weekday::Wed, Weekday::Fri];

/// Shorts publish hours (local time).
pub const SHORTS_HOURS: &[u32] = &[8, 12, 16, 20, 23];

/// Computes total quota units required for a single lesson upload.
#[must_use]
pub const fn upload_units(captions: u64, thumbnail: bool, playlist: bool) -> u64 {
    let mut units = COST_VIDEOS_INSERT + captions * COST_CAPTIONS_INSERT;
    if thumbnail {
        units += COST_THUMBNAILS_SET;
    }
    if playlist {
        units += COST_PLAYLISTS_INSERT + COST_PLAYLIST_ITEMS_INSERT;
    }
    units
}

/// Returns the `America/Los_Angeles` UTC offset (`-08:00` PST or `-07:00` PDT) at `utc`.
#[must_use]
pub fn pacific_offset_at(utc: DateTime<Utc>) -> FixedOffset {
    let year = utc.year();
    let dst_start_utc = nth_sunday_utc(year, 3, 2, 10); // 2nd Sun Mar 02:00 PST = 10:00 UTC
    let dst_end_utc = nth_sunday_utc(year, 11, 1, 9); // 1st Sun Nov 02:00 PDT = 09:00 UTC
    let secs = if utc >= dst_start_utc && utc < dst_end_utc {
        -7 * 3600
    } else {
        -8 * 3600
    };
    FixedOffset::east_opt(secs).unwrap_or_else(|| Utc.fix())
}

fn nth_sunday_utc(year: i32, month: u32, nth: u32, hour_utc: u32) -> DateTime<Utc> {
    let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return DateTime::<Utc>::UNIX_EPOCH;
    };
    let days_until_sun = (7 - first.weekday().num_days_from_sunday()) % 7;
    let day = 1 + days_until_sun + (nth.saturating_sub(1)) * 7;
    let date = NaiveDate::from_ymd_opt(year, month, day).unwrap_or(first);
    let time = NaiveTime::from_hms_opt(hour_utc, 0, 0).unwrap_or(NaiveTime::MIN);
    Utc.from_utc_datetime(&NaiveDateTime::new(date, time))
}

/// Returns the `YYYY-MM-DD` date string in `America/Los_Angeles` for `now`.
#[must_use]
pub fn pacific_day(now: DateTime<Utc>) -> String {
    let local = now.with_timezone(&pacific_offset_at(now));
    local.date_naive().format("%Y-%m-%d").to_string()
}

/// Returns the next midnight in `America/Los_Angeles` converted to UTC.
#[must_use]
pub fn next_reset(now: DateTime<Utc>) -> DateTime<Utc> {
    let local = now.with_timezone(&pacific_offset_at(now));
    let next_date = local
        .date_naive()
        .succ_opt()
        .unwrap_or_else(|| local.date_naive());
    let approx_utc = Utc.from_utc_datetime(&NaiveDateTime::new(
        next_date,
        NaiveTime::from_hms_opt(8, 0, 0).unwrap_or(NaiveTime::MIN),
    ));
    let offset = pacific_offset_at(approx_utc);
    let naive_midnight = NaiveDateTime::new(next_date, NaiveTime::MIN);
    let local_midnight = offset
        .from_local_datetime(&naive_midnight)
        .single()
        .map(|dt| dt.with_timezone(&Utc));
    local_midnight.unwrap_or(approx_utc)
}

/// Finds the first `(day, hour:00)` strictly after `after` in `tz` not present in `taken`.
#[must_use]
pub fn next_slot(
    taken: &[DateTime<Utc>],
    after: DateTime<Utc>,
    hour: u32,
    tz: FixedOffset,
) -> DateTime<Utc> {
    let taken_keys: BTreeSet<(NaiveDate, u32, u32)> = taken
        .iter()
        .map(|t| {
            let loc = t.with_timezone(&tz);
            (loc.date_naive(), loc.hour(), loc.minute())
        })
        .collect();
    let mut day = after.with_timezone(&tz).date_naive();
    let target_time = NaiveTime::from_hms_opt(hour.min(23), 0, 0).unwrap_or(NaiveTime::MIN);
    loop {
        let naive = NaiveDateTime::new(day, target_time);
        if let Some(cand_local) = tz.from_local_datetime(&naive).single() {
            let cand_utc = cand_local.with_timezone(&Utc);
            let key = (day, target_time.hour(), 0);
            if cand_utc > after && !taken_keys.contains(&key) {
                return cand_utc;
            }
        }
        day = match day.succ_opt() {
            Some(d) => d,
            None => return after + Duration::days(1),
        };
    }
}

/// Finds the first `(day, hour:00)` strictly after `after` matching `weekdays` and `hours`,
/// skipping any slot already in `taken`.
///
/// # Errors
///
/// Returns [`SyncError::InvalidIdentifier`] if `weekdays` or `hours` is empty.
pub fn next_schedule_slot(
    taken: &[DateTime<Utc>],
    after: DateTime<Utc>,
    weekdays: &[Weekday],
    hours: &[u32],
    tz: FixedOffset,
) -> Result<DateTime<Utc>, SyncError> {
    if weekdays.is_empty() || hours.is_empty() {
        return Err(SyncError::InvalidIdentifier(
            "weekdays and hours must be non-empty".to_string(),
        ));
    }
    let allowed_days: BTreeSet<u32> = weekdays.iter().map(|w| w.num_days_from_monday()).collect();
    let ordered_hours: BTreeSet<u32> = hours.iter().copied().collect();
    let taken_keys: BTreeSet<(NaiveDate, u32, u32)> = taken
        .iter()
        .map(|t| {
            let loc = t.with_timezone(&tz);
            (loc.date_naive(), loc.hour(), loc.minute())
        })
        .collect();

    let mut day = after.with_timezone(&tz).date_naive();
    loop {
        if allowed_days.contains(&day.weekday().num_days_from_monday()) {
            for &hour in &ordered_hours {
                let Some(t) = NaiveTime::from_hms_opt(hour, 0, 0) else {
                    continue;
                };
                let naive = NaiveDateTime::new(day, t);
                if let Some(cand_local) = tz.from_local_datetime(&naive).single() {
                    let cand_utc = cand_local.with_timezone(&Utc);
                    let key = (day, hour, 0);
                    if cand_utc > after && !taken_keys.contains(&key) {
                        return Ok(cand_utc);
                    }
                }
            }
        }
        day = match day.succ_opt() {
            Some(d) => d,
            None => return Ok(after + Duration::days(1)),
        };
    }
}

/// Single quota booking record inside a day's ledger entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuotaUse {
    pub job: String,
    pub action: String,
    pub units: u64,
}

/// Per-day quota entry persisted in `quota.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuotaDayEntry {
    pub units: u64,
    #[serde(default)]
    pub uses: Vec<QuotaUse>,
}

/// Thread-safe, atomically persisted YouTube quota ledger (`quota.json`).
pub struct QuotaLedger {
    path: PathBuf,
    limit: u64,
    lock: Mutex<()>,
}

impl QuotaLedger {
    /// Creates a new [`QuotaLedger`] backed by `path` with the given daily `limit`.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>, limit: u64) -> Self {
        Self {
            path: path.into(),
            limit,
            lock: Mutex::new(()),
        }
    }

    /// Returns the ledger file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the configured daily unit limit.
    #[must_use]
    pub const fn limit(&self) -> u64 {
        self.limit
    }

    /// Returns total units booked for `day` (`YYYY-MM-DD`, defaults to today Pacific).
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Io`] or [`SyncError::Json`] if reading `quota.json` fails.
    pub fn used(&self, day: Option<&str>) -> Result<u64, SyncError> {
        let day_key = day
            .map(ToString::to_string)
            .unwrap_or_else(|| pacific_day(Utc::now()));
        let _guard = self.acquire_lock();
        let data = self.load_unlocked()?;
        Ok(data.get(&day_key).map_or(0, |e| e.units))
    }

    /// Returns remaining units available for `day` (`limit - used`).
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Io`] or [`SyncError::Json`] if reading `quota.json` fails.
    pub fn remaining(&self, day: Option<&str>) -> Result<u64, SyncError> {
        Ok(self.limit.saturating_sub(self.used(day)?))
    }

    /// Books `units` against the Pacific day of `now` if they fit within `limit`.
    /// Returns `Ok(false)` without modifying the ledger when the daily cap would be exceeded.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Io`] or [`SyncError::Json`] on persistence errors.
    pub fn spend(
        &self,
        units: u64,
        job_id: &str,
        action: &str,
        now: Option<DateTime<Utc>>,
    ) -> Result<bool, SyncError> {
        let day_key = pacific_day(now.unwrap_or_else(Utc::now));
        let _guard = self.acquire_lock();
        let mut data = self.load_unlocked()?;
        let entry = data.entry(day_key).or_default();
        if entry.units.saturating_add(units) > self.limit {
            return Ok(false);
        }
        entry.units += units;
        entry.uses.push(QuotaUse {
            job: job_id.to_string(),
            action: action.to_string(),
            units,
        });
        self.write_unlocked(&data)?;
        Ok(true)
    }

    /// Refunds a previous booking matching `(job_id, action, units)` on the Pacific day of `now`.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Io`] or [`SyncError::Json`] on persistence errors.
    pub fn refund(
        &self,
        units: u64,
        job_id: &str,
        action: &str,
        now: Option<DateTime<Utc>>,
    ) -> Result<bool, SyncError> {
        let day_key = pacific_day(now.unwrap_or_else(Utc::now));
        let _guard = self.acquire_lock();
        let mut data = self.load_unlocked()?;
        let Some(entry) = data.get_mut(&day_key) else {
            return Ok(false);
        };
        let Some(pos) = entry
            .uses
            .iter()
            .position(|u| u.job == job_id && u.action == action && u.units == units)
        else {
            return Ok(false);
        };
        entry.uses.remove(pos);
        entry.units = entry.units.saturating_sub(units);
        self.write_unlocked(&data)?;
        Ok(true)
    }

    fn acquire_lock(&self) -> std::sync::MutexGuard<'_, ()> {
        match self.lock.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn load_unlocked(&self) -> Result<BTreeMap<String, QuotaDayEntry>, SyncError> {
        if !self.path.is_file() {
            return Ok(BTreeMap::new());
        }
        let raw = fs::read_to_string(&self.path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    fn write_unlocked(&self, data: &BTreeMap<String, QuotaDayEntry>) -> Result<(), SyncError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let mut body = serde_json::to_string_pretty(data)?;
        body.push('\n');
        fs::write(&tmp, body)?;
        match fs::rename(&tmp, &self.path) {
            Ok(()) => Ok(()),
            Err(_) if self.path.exists() => {
                fs::remove_file(&self.path)?;
                fs::rename(&tmp, &self.path)?;
                Ok(())
            }
            Err(err) => Err(SyncError::Io(err)),
        }
    }
}
