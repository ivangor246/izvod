use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PublicationSchedule {
    pub time_zone: String,
    pub slots: Vec<WeeklySlot>,
}

#[derive(Debug, Deserialize, Serialize, Ord, PartialOrd, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WeeklySlot {
    pub weekday: u8,
    pub time: String,
}

impl PublicationSchedule {
    pub fn normalize(&mut self) -> Result<(), &'static str> {
        if self.time_zone.is_empty() || self.time_zone.contains('\0') {
            return Err("Choose a time zone");
        }
        for slot in &self.slots {
            let [h1, h2, b':', m1, m2] = *slot.time.as_bytes() else {
                return Err("Use HH:MM for slot times");
            };
            if !(1..=7).contains(&slot.weekday)
                || ![h1, h2, m1, m2].iter().all(u8::is_ascii_digit)
                || &slot.time[..2] > "23"
                || &slot.time[3..] > "59"
            {
                return Err("Use weekdays 1 to 7 and times from 00:00 to 23:59");
            }
        }
        self.slots.sort_unstable();
        if self.slots.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err("Each weekly slot must be unique");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_weekly_slots_and_rejects_invalid_or_duplicate_minutes() {
        let slot = |weekday, time: &str| WeeklySlot {
            weekday,
            time: time.into(),
        };
        let mut schedule = PublicationSchedule {
            time_zone: "UTC".into(),
            slots: vec![slot(7, "23:59"), slot(1, "00:00")],
        };
        schedule.normalize().unwrap();
        assert_eq!(schedule.slots[0], slot(1, "00:00"));
        schedule.slots.push(slot(7, "23:59"));
        assert!(schedule.normalize().is_err());
        for invalid in [
            slot(0, "12:00"),
            slot(8, "12:00"),
            slot(1, "9:30"),
            slot(1, "24:00"),
            slot(1, "10:60"),
            slot(1, "é:00"),
        ] {
            schedule.slots = vec![invalid];
            assert!(schedule.normalize().is_err());
        }
    }
}
