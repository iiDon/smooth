//! Where this computer is, and the calendar of the moon.
use smooth_core::date::Date;
use windows::core::*;
use windows::Devices::Geolocation::{Geolocator, PositionAccuracy};
use windows::Foundation::DateTime;
use windows::Globalization::{Calendar, CalendarIdentifiers};

/// Latitude and longitude, as Windows knows them. Takes a few seconds, so not for the thread of the interface.
/// Fails when the location is switched off for this computer or for desktop programs.
pub fn here() -> Result<(f64, f64)> {
    let g = Geolocator::new()?;
    // A town is near enough.
    g.SetDesiredAccuracy(PositionAccuracy::Default)?;
    let p = g.GetGeopositionAsync()?.join()?.Coordinate()?.Point()?.Position()?;
    Ok((p.Latitude, p.Longitude))
}

/// Year, month and day in the calendar of Umm al-Qura.
pub fn moon(d: Date) -> Result<(i32, i32, i32)> {
    let c = Calendar::new()?;
    c.ChangeCalendarSystem(&CalendarIdentifiers::UmAlQura()?)?;
    c.ChangeTimeZone(h!("UTC"))?;
    // Noon, in hundreds of nanoseconds since 1601.
    c.SetDateTime(DateTime { UniversalTime: (d.at(12 * 60) + 11_644_473_600) * 10_000_000 })?;
    Ok((c.Year()?, c.Month()?, c.Day()?))
}

#[cfg(test)]
mod tests {
    #[test]
    fn knows_the_moon() {
        use smooth_core::date::Date;
        assert_eq!(super::moon(Date::new(2026, 12, 27)).unwrap(), (1448, 7, 18));
        assert_eq!(super::moon(Date::new(2026, 2, 20)).unwrap(), (1447, 9, 3));
    }
}
