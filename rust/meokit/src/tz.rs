//! Time zone table reader: IANA zone names, UTC <-> local time with daylight saving, and the city list.
//!
//! The table is built on the host by `tools/mktz.py` and covers the years 2000 to 2040; its layout is in
//! `docs/clock.md`. This module reads the same bytes as `lib/tz.c` and follows the same rules, so a change
//! here is a change there. It is pure: no allocation, no kernel calls, no `unsafe`; the caller supplies the
//! bytes. `tools/tz-test.py` checks it on the host against Python's zoneinfo.

const HEADER_SIZE: usize = 48;
const FORMAT_VERSION: u16 = 1;
/// A type record: i32 offset, u8 dst, 7 bytes of NUL-padded abbreviation.
const TYPE_SIZE: usize = 12;
const DAY: i64 = 86_400;

/// A zone's number in one table build (its position in the sorted name list). Store the name, not this.
pub type ZoneId = u16;

/// A calendar date and time of day with no zone attached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    /// 1970..
    pub year: u16,
    /// 1-12
    pub month: u8,
    /// 1-31
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// Local time in one zone, as `Table::utc_to_local` returns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Local<'a> {
    pub time: DateTime,
    /// 0 = Sunday
    pub weekday: u8,
    /// Seconds east of UTC, daylight saving included.
    pub utoff: i32,
    /// True while daylight saving time is in effect.
    pub dst: bool,
    /// "CEST", "+07"
    pub abbr: &'a str,
}

/// One row of the city list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct City<'a> {
    pub name: &'a str,
    pub country: &'a str,
    pub zone: ZoneId,
}

/// A checked table. Cheap to copy: it borrows the bytes.
#[derive(Clone, Copy)]
pub struct Table<'a> {
    data: &'a [u8],
    nzones: usize,
    ncities: usize,
    zones: usize,
    hist: usize,
    cities: usize,
    strings: &'a [u8],
}

/// One zone's record: its types, the times of its changes (ascending) and the type each change starts.
struct History<'a> {
    types: &'a [u8],
    times: &'a [u8],
    index: &'a [u8],
}

fn rd16(d: &[u8], at: usize) -> usize {
    d[at] as usize | (d[at + 1] as usize) << 8
}

fn rd32(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

/// The NUL-terminated text that starts at `at`; empty if it is not valid UTF-8.
fn text(d: &[u8], at: usize) -> &str {
    let rest = &d[at..];
    let len = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
    core::str::from_utf8(&rest[..len]).unwrap_or("")
}

/// Days since 1970-01-01 of a civil date, proleptic Gregorian (the usual era-based method).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// The civil date (year, month, day) of a day number.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (month <= 2) as i64, month, doy - (153 * mp + 2) / 5 + 1)
}

fn days_in_month(year: u16, month: u8) -> u8 {
    const N: [u8; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if month == 2 && year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
        29
    } else {
        N[month as usize - 1]
    }
}

impl<'a> History<'a> {
    fn changes(&self) -> usize {
        self.index.len()
    }

    /// When change `k` happens, in UTC seconds.
    fn time(&self, k: usize) -> i64 {
        rd32(self.times, 4 * k) as i64
    }

    /// The type in effect in segment `seg`: 0 is before the first change, k is from change k-1 on.
    fn seg_type(&self, seg: usize) -> &'a [u8] {
        let k = if seg == 0 { 0 } else { self.index[seg - 1] as usize };
        let k = if k * TYPE_SIZE < self.types.len() { k } else { 0 };
        &self.types[k * TYPE_SIZE..(k + 1) * TYPE_SIZE]
    }

    fn seg_offset(&self, seg: usize) -> i64 {
        rd32(self.seg_type(seg), 0) as i32 as i64
    }

    /// The segment that holds a UTC instant: the number of changes at or before it.
    fn seg_of(&self, utc: i64) -> usize {
        let (mut lo, mut hi) = (0, self.changes());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.time(mid) <= utc {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }
}

impl<'a> Table<'a> {
    /// Check a table. `None` if the bytes are not a table this reader understands (wrong magic or
    /// version, or any offset outside the slice). After `Some` no other method can fail on the bytes.
    pub fn new(data: &'a [u8]) -> Option<Table<'a>> {
        if data.len() < HEADER_SIZE || &data[..4] != b"C3TZ" || rd16(data, 4) != FORMAT_VERSION as usize {
            return None;
        }
        let section = |at: usize, count: usize, size: usize| {
            let off = rd32(data, at) as usize;
            let end = off.checked_add(count.checked_mul(size)?)?;
            if end <= data.len() { Some(off) } else { None }
        };
        let (nzones, nhist, ncities) = (rd16(data, 6), rd16(data, 8), rd16(data, 10));
        let str_len = rd32(data, 28) as usize;
        let str_off = section(24, str_len, 1)?;
        let strings = &data[str_off..str_off + str_len];
        let t = Table {
            data,
            nzones,
            ncities,
            zones: section(12, nzones, 4)?,
            hist: section(16, nhist, 4)?,
            cities: section(20, ncities, 6)?,
            strings,
        };
        if data[HEADER_SIZE - 1] != 0 || strings.last() != Some(&0) {
            return None; // the version text and the last string must end
        }
        for i in 0..nzones {
            let z = t.zones + 4 * i;
            if rd16(data, z) >= str_len || rd16(data, z + 2) >= nhist {
                return None;
            }
        }
        for i in 0..nhist {
            let off = rd32(data, t.hist + 4 * i) as usize;
            if off.checked_add(4)? > data.len() {
                return None;
            }
            let (ntrans, ntypes) = (rd16(data, off), data[off + 2] as usize);
            if ntypes == 0 || off + 4 + ntypes * TYPE_SIZE + ntrans * 5 > data.len() {
                return None;
            }
        }
        for i in 0..ncities {
            let c = t.cities + 6 * i;
            if rd16(data, c) >= str_len || rd16(data, c + 2) >= str_len || rd16(data, c + 4) >= nzones {
                return None;
            }
        }
        Some(t)
    }

    /// The tzdata release the table was built from ("2026f").
    pub fn version(&self) -> &'a str {
        text(&self.data[..HEADER_SIZE], 40)
    }

    /// Zones are numbered `0..zone_count()` in the byte order of their names.
    pub fn zone_count(&self) -> usize {
        self.nzones
    }

    /// The IANA name of a zone; `None` for a bad number.
    pub fn zone_name(&self, zone: ZoneId) -> Option<&'a str> {
        if (zone as usize) < self.nzones {
            Some(text(self.strings, rd16(self.data, self.zones + 4 * zone as usize)))
        } else {
            None
        }
    }

    /// Exact IANA name ("Asia/Ho_Chi_Minh") to zone number.
    pub fn find_zone(&self, name: &str) -> Option<ZoneId> {
        let (mut lo, mut hi) = (0, self.nzones);
        while lo < hi {
            let mid = (lo + hi) / 2;
            match self.zone_name(mid as ZoneId)?.as_bytes().cmp(name.as_bytes()) {
                core::cmp::Ordering::Equal => return Some(mid as ZoneId),
                core::cmp::Ordering::Less => lo = mid + 1,
                core::cmp::Ordering::Greater => hi = mid,
            }
        }
        None
    }

    fn history(&self, zone: ZoneId) -> Option<History<'a>> {
        if zone as usize >= self.nzones {
            return None;
        }
        let d = self.data;
        let off = rd32(d, self.hist + 4 * rd16(d, self.zones + 4 * zone as usize + 2)) as usize;
        let (ntrans, ntypes) = (rd16(d, off), d[off + 2] as usize);
        let times = off + 4 + ntypes * TYPE_SIZE;
        Some(History {
            types: &d[off + 4..times],
            times: &d[times..times + 4 * ntrans],
            index: &d[times + 4 * ntrans..times + 5 * ntrans],
        })
    }

    /// UTC seconds since 1970 to local time in the zone. `None` for a bad zone number. Before 2000 the
    /// zone's state at 2000-01-01 is used, after 2040 its state at the end of 2040.
    pub fn utc_to_local(&self, zone: ZoneId, utc: u32) -> Option<Local<'a>> {
        let h = self.history(zone)?;
        let ty = h.seg_type(h.seg_of(utc as i64));
        let utoff = rd32(ty, 0) as i32;
        let local = utc as i64 + utoff as i64;
        let (days, rem) = (local.div_euclid(DAY), local.rem_euclid(DAY));
        let (year, month, day) = civil_from_days(days);
        Some(Local {
            time: DateTime {
                year: year as u16,
                month: month as u8,
                day: day as u8,
                hour: (rem / 3600) as u8,
                minute: (rem / 60 % 60) as u8,
                second: (rem % 60) as u8,
            },
            weekday: (days + 4).rem_euclid(7) as u8, // 1970-01-01 was a Thursday
            utoff,
            dst: ty[4] != 0,
            abbr: text(ty, 5),
        })
    }

    /// Local time in the zone to UTC seconds. A local time that the clocks skip (daylight saving starts)
    /// gives the first instant after the gap; a local time that happens twice (daylight saving ends) gives
    /// its first occurrence. `None` for a bad zone number, a field out of range or a result outside
    /// 1970..2106.
    pub fn local_to_utc(&self, zone: ZoneId, t: &DateTime) -> Option<u32> {
        let h = self.history(zone)?;
        if t.year < 1970 || t.month < 1 || t.month > 12 || t.day < 1 || t.day > days_in_month(t.year, t.month) {
            return None;
        }
        if t.hour > 23 || t.minute > 59 || t.second > 59 {
            return None;
        }
        let want = days_from_civil(t.year as i64, t.month as i64, t.day as i64) * DAY
            + t.hour as i64 * 3600
            + t.minute as i64 * 60
            + t.second as i64;
        // Walk the segments in time order, starting a day early (no zone is a day away from UTC), and take
        // the first one that shows the wanted local time. If a segment starts after that time on its own
        // clock, the time fell into the gap in front of it: the answer is the segment's first instant.
        for seg in h.seg_of(want - DAY)..=h.changes() {
            let u = want - h.seg_offset(seg);
            if seg < h.changes() && u >= h.time(seg) {
                continue; // a later segment
            }
            let found = if seg > 0 { u.max(h.time(seg - 1)) } else { u };
            return u32::try_from(found).ok();
        }
        None
    }

    /// Number of rows in the city list.
    pub fn city_count(&self) -> usize {
        self.ncities
    }

    /// A row of the city list, which is sorted by name without regard to case.
    pub fn city(&self, index: usize) -> Option<City<'a>> {
        if index >= self.ncities {
            return None;
        }
        let c = self.cities + 6 * index;
        Some(City {
            name: text(self.strings, rd16(self.data, c)),
            country: text(self.strings, rd16(self.data, c + 2)),
            zone: rd16(self.data, c + 4) as ZoneId,
        })
    }

    /// The cities whose name or country contains `query`, ASCII case ignored, in list order. An empty
    /// query gives every city.
    pub fn search_cities<'q>(&self, query: &'q str) -> impl Iterator<Item = City<'a>> + 'q
    where
        'a: 'q,
    {
        let table = *self;
        (0..self.ncities)
            .filter_map(move |i| table.city(i))
            .filter(move |c| contains_ignore_case(c.name, query) || contains_ignore_case(c.country, query))
    }
}

impl<'a> Table<'a> {
    /// The cities whose name, country or zone name contains `query`, ASCII case ignored, in list order (by
    /// city name). An empty query gives every city. For a picker: "europe/" and "viet" both find something.
    pub fn find_cities<'q>(&self, query: &'q str) -> impl Iterator<Item = City<'a>> + 'q
    where
        'a: 'q,
    {
        let table = *self;
        (0..self.ncities).filter_map(move |i| table.city(i)).filter(move |c| {
            contains_ignore_case(c.name, query)
                || contains_ignore_case(c.country, query)
                || table.zone_name(c.zone).is_some_and(|z| contains_ignore_case(z, query))
        })
    }
}

/// True if `needle` occurs in `hay`, comparing ASCII letters without regard to case.
fn contains_ignore_case(hay: &str, needle: &str) -> bool {
    let (h, n) = (hay.as_bytes(), needle.as_bytes());
    n.is_empty() || h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}
