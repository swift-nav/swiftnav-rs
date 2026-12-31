// Copyright (c) 2025 Swift Navigation Inc.
// Contact: Swift Navigation <dev@swiftnav.com>
//
// This source is subject to the license found in the file 'LICENSE' which must
// be be distributed together with this source. All other rights reserved.
//
// THIS CODE AND INFORMATION IS PROVIDED "AS IS" WITHOUT WARRANTY OF ANY KIND,
// EITHER EXPRESSED OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND/OR FITNESS FOR A PARTICULAR PURPOSE.

#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "We need to review the math for overflows"
)]

use std::time::Duration;

use crate::time::{GpsTime, UtcTime, consts};

/// Representation of modified julian dates (MJD)
#[derive(Copy, Clone, Debug, PartialEq, PartialOrd)]
pub struct MJD {
    days: u32,
    frac_days: f64,
}

impl MJD {
    /// Creates a modified julian date from a floating point representation
    ///
    /// # Panics
    ///
    /// Will panic if the given value is not finite, or is negative
    #[must_use]
    pub fn from_f64(value: f64) -> Self {
        assert!(value.is_finite());
        assert!(value >= 0.0, "Negative MJD values are not supported ({value})");
        let days = value.floor();
        Self {
            days: days as u32,
            frac_days: value - days,
        }
    }

    /// Creates a modified julian date from a calendar date and time
    ///
    /// Taken with permission from <http://www.leapsecond.com/tools/gpsdate.c>
    ///
    /// - Valid for Gregorian dates from 17-Nov-1858.
    /// - Adapted from sci.astro FAQ.
    ///
    /// # Note
    ///
    /// This function will be inaccurate by up to a second on the day of a leap second
    ///
    /// # Panics
    ///
    /// This function will panic if given a date before 17-Nov-1858.
    #[must_use]
    pub fn from_parts(year: u16, month: u8, day: u8, hour: u8, minute: u8, seconds: f64) -> MJD {
        // Enforce our assumption that the date is just the MJD period
        assert!(
            year > 1858
                || (year == 1858 && month > 11)
                || (year == 1858 && month == 11 && day >= 17),
            "Attempting to convert a date prior to the start of the Modified Julian Date system \
             ({year}-{month}-{day}T{hour}:{minute}:{seconds}Z"
        );

        let year = u32::from(year);
        let month_u32 = u32::from(month);
        // Equivalent to `year + (month - 9) / 7` with signed, truncating division:
        // that term is -1 for January and February, and 0 for all other months.
        let march_based_year = if month_u32 <= 2 { year - 1 } else { year };

        // The assert above makes sure that the final result is not negative, so
        // modular arithmetic gives the exact value.
        let days = (367 * year)
            .wrapping_sub(7 * (year + (month_u32 + 9) / 12) / 4)
            .wrapping_sub(3 * (march_based_year / 100 + 1) / 4)
            .wrapping_add(275 * month_u32 / 9)
            .wrapping_add(u32::from(day))
            .wrapping_add(1_721_028)
            .wrapping_sub(2_400_000);
        let frac_days = f64::from(hour) / f64::from(consts::DAY_HOURS)
            + f64::from(minute) / f64::from(consts::DAY_HOURS * consts::HOUR_MINUTES)
            + seconds / f64::from(consts::DAY_SECS);
        MJD {
            days,
            frac_days,
        }
    }

    /// Gets the floating point value of the modified julian date
    #[must_use]
    pub fn as_f64(&self) -> f64 {
        f64::from(self.days) + self.frac_days
    }

    /// Converts the [`MJD`] into a [`GpsTime`]
    ///
    /// # Panics
    ///
    /// This function will panic if the [`MJD`] does not represent a valid GPS Time
    #[must_use]
    pub fn to_gps(self) -> GpsTime {
        let utc_time = self.to_gps_no_leap();

        let leap_secs = utc_time.utc_gps_offset();

        let gps_time = if leap_secs >= 0.0 {
            utc_time - Duration::from_secs_f64(leap_secs)
        } else {
            utc_time + Duration::from_secs_f64(-leap_secs)
        };

        assert!(gps_time.is_valid());
        gps_time
    }

    /// Converts the [`MJD`] into a [`GpsTime`]
    ///
    /// # Panics
    ///
    /// This function will panic if the [`MJD`] does not represent a valid GPS Time
    #[deprecated(since = "0.14.0", note = "Use [`MJD::to_gps`] instead")]
    #[must_use]
    pub fn to_gps_hardcoded(self) -> GpsTime {
        self.to_gps()
    }

    /// Converts the date into a [`GpsTime`] without any leap second offset,
    /// i.e. a UTC time expressed as GPS week number and time of week.
    ///
    /// The days are kept as integers until the very end, so the sub-second
    /// precision is limited only by `frac_days`, not by the size of the date.
    fn to_gps_no_leap(self) -> GpsTime {
        // Signed, because dates before the GPS epoch give a negative day count
        let utc_days = i64::from(self.days) - i64::from(consts::MJD_JAN_6_1980);
        let week_days = i64::from(consts::WEEK_DAYS);

        // Euclidean division keeps the time of week in [0, WEEK_SECS) for negative weeks
        let wn = utc_days.div_euclid(week_days);
        let day_of_week = utc_days.rem_euclid(week_days);
        let tow = (day_of_week * i64::from(consts::DAY_SECS)) as f64
            + self.frac_days * f64::from(consts::DAY_SECS);

        GpsTime::new_unchecked(wn as i16, tow)
    }

    /// Converts the modified julian date into a UTC time
    #[must_use]
    pub fn to_utc(self) -> UtcTime {
        let utc_time = self.to_gps_no_leap();
        UtcTime::from_gps_no_leap(utc_time)
    }

    /// Convert Modified Julian Day to calendar date.
    /// - Assumes Gregorian calendar.
    /// - Adapted from Fliegel/van Flandern ACM 11/#10 p 657 Oct 1968.
    ///
    /// Taken with permission from <http://www.leapsecond.com/tools/gpsdate.c>
    ///
    /// # Note
    ///
    /// This function will be inaccurate by up to a second on the day of a leap
    /// second.
    #[must_use]
    pub fn to_date(self) -> (u16, u8, u8, u8, u8, f64) {
        let j = self.days.cast_signed() + 2_400_001 + 68569;
        let c = 4 * j / 146_097;
        let j = j - (146_097 * c + 3) / 4;
        let y = 4000 * (j + 1) / 1_461_001;
        let j = j - 1461 * y / 4 + 31;
        let m = 80 * j / 2447;
        let day: u8 = (j - 2447 * m / 80) as u8;
        let j = m / 11;
        let month: u8 = (m + 2 - (12 * j)) as u8;
        let year: u16 = (100 * (c - 49) + y + j) as u16;
        let frac_part = self.frac_days;
        let hour: u8 = (frac_part * f64::from(consts::DAY_HOURS)) as u8;
        let min: u8 = ((frac_part - f64::from(hour) / f64::from(consts::DAY_HOURS))
            * f64::from(consts::DAY_HOURS)
            * f64::from(consts::HOUR_MINUTES)) as u8;
        let sec: f64 = (frac_part
            - f64::from(hour) / f64::from(consts::DAY_HOURS)
            - f64::from(min) / f64::from(consts::DAY_HOURS) / f64::from(consts::HOUR_MINUTES))
            * f64::from(consts::DAY_SECS);
        (year, month, day, hour, min, sec)
    }
}

impl From<UtcTime> for MJD {
    fn from(utc: UtcTime) -> MJD {
        utc.to_mjd()
    }
}
