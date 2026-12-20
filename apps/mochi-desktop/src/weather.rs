//! The weather from open-meteo.com, a free service that needs no account.
//!
//! Nothing is asked until the person types a city. Then only the name of that
//! city is sent, and the place on the map that the service gave for it.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::Value;
use windows::core::Result;

use crate::facts::{days_since_1970, uses_fahrenheit};
use crate::media::{Bell, escape};
use crate::web;

const AGAIN: Duration = Duration::from_secs(30 * 60);
const AFTER_ERROR: Duration = Duration::from_secs(3 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}

impl Sky {
    /// From the numbers of the World Meteorological Organization.
    fn from_code(code: u64) -> Self {
        match code {
            0 => Self::Clear,
            1 | 2 => Self::Partly,
            45 | 48 => Self::Fog,
            51..=67 | 80..=82 => Self::Rain,
            71..=77 | 85 | 86 => Self::Snow,
            95..=99 => Self::Storm,
            _ => Self::Cloudy,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Partly => "Some clouds",
            Self::Cloudy => "Cloudy",
            Self::Fog => "Fog",
            Self::Rain => "Rain",
            Self::Snow => "Snow",
            Self::Storm => "Thunderstorm",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    /// 0 is Monday.
    pub weekday: usize,
    pub sky: Sky,
    pub high: f64,
    pub low: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Forecast {
    pub city: String,
    pub now: f64,
    pub sky: Sky,
    pub night: bool,
    pub days: Vec<Day>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Report {
    /// No city yet.
    #[default]
    Off,
    Asking,
    Found(Arc<Forecast>),
    NoSuchCity,
    Offline,
}

pub struct Weather {
    shared: Arc<Mutex<Report>>,
    city: Sender<String>,
    asked: String,
}

impl Weather {
    pub fn start(bell: Bell) -> Self {
        let shared = Arc::<Mutex<Report>>::default();
        let (send, cities) = channel::<String>();
        let ours = shared.clone();
        std::thread::spawn(move || {
            let set = |report| {
                *ours.lock().unwrap_or_else(PoisonError::into_inner) = report;
                bell.ring();
            };
            let mut city = String::new();
            let mut place = None;
            let mut wait = AGAIN;
            loop {
                let news = if city.is_empty() {
                    cities.recv().map_err(|_| RecvTimeoutError::Disconnected)
                } else {
                    cities.recv_timeout(wait)
                };
                match news {
                    Ok(new) => {
                        (city, place) = (new, None);
                        if city.is_empty() {
                            set(Report::Off);
                            continue;
                        }
                        set(Report::Asking);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                wait = AGAIN;
                match ask(&city, &mut place) {
                    Ok(Some(forecast)) => set(Report::Found(Arc::new(forecast))),
                    Ok(None) => set(Report::NoSuchCity),
                    Err(error) => {
                        eprintln!("mochi-desktop: no weather: {error}");
                        wait = AFTER_ERROR;
                        // An older forecast is better than none.
                        let old =
                            matches!(*ours.lock().unwrap_or_else(PoisonError::into_inner), Report::Found(_));
                        if !old {
                            set(Report::Offline);
                        }
                    }
                }
            }
        });
        Self { shared, city: send, asked: String::new() }
    }

    /// Follows the weather of this city. An empty name stops it.
    pub fn follow(&mut self, city: &str) {
        if self.asked != city {
            city.clone_into(&mut self.asked);
            let _ = self.city.send(city.to_owned());
        }
    }

    pub fn now(&self) -> Report {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

#[derive(Clone)]
struct Place {
    name: String,
    latitude: f64,
    longitude: f64,
}

fn get(host: &str, path: &str) -> Result<Value> {
    // A generic name: the service does not need to know more.
    let text = web::get("weather-client/1.0", host, path)?;
    Ok(serde_json::from_str(&text).unwrap_or_default())
}

fn ask(city: &str, place: &mut Option<Place>) -> Result<Option<Forecast>> {
    if place.is_none() {
        let name = escape(city);
        let found = get(
            "geocoding-api.open-meteo.com",
            &format!("/v1/search?count=1&language=en&format=json&name={name}"),
        )?;
        *place = read_place(&found);
    }
    let Some(place) = place else { return Ok(None) };
    let unit = if uses_fahrenheit() { "fahrenheit" } else { "celsius" };
    let answer = get(
        "api.open-meteo.com",
        &format!(
            "/v1/forecast?latitude={:.3}&longitude={:.3}&timezone=auto&forecast_days=5\
         &temperature_unit={unit}&current=temperature_2m,weather_code,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min",
            place.latitude, place.longitude
        ),
    )?;
    read_forecast(&answer, &place.name)
        .map_or_else(|| Err(windows::core::Error::empty()), |found| Ok(Some(found)))
}

fn read_place(answer: &Value) -> Option<Place> {
    let first = answer.get("results")?.get(0)?;
    Some(Place {
        name: first.get("name")?.as_str()?.to_owned(),
        latitude: first.get("latitude")?.as_f64().filter(|v| v.abs() <= 90.0)?,
        longitude: first.get("longitude")?.as_f64().filter(|v| v.abs() <= 180.0)?,
    })
}

fn read_forecast(answer: &Value, city: &str) -> Option<Forecast> {
    let now = answer.get("current")?;
    let daily = answer.get("daily")?;
    let dates = daily.get("time")?.as_array()?;
    let number = |name: &str, index: usize| daily.get(name)?.get(index)?.as_f64();
    let days = dates
        .iter()
        .enumerate()
        .take(5)
        .filter_map(|(index, date)| {
            let mut parts = date.as_str()?.split('-').map(|part| part.parse::<u16>().ok());
            let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
            Some(Day {
                // The first of January 1970 was a Thursday.
                weekday: (days_since_1970(year, month, day) + 3).rem_euclid(7) as usize,
                sky: Sky::from_code(number("weather_code", index)? as u64),
                high: number("temperature_2m_max", index)?,
                low: number("temperature_2m_min", index)?,
            })
        })
        .collect();
    Some(Forecast {
        city: city.to_owned(),
        now: now.get("temperature_2m")?.as_f64()?,
        sky: Sky::from_code(now.get("weather_code")?.as_f64()? as u64),
        night: now.get("is_day")?.as_f64()? == 0.0,
        days,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forecast_is_read_and_nonsense_is_refused() {
        let answer = serde_json::json!({
            "current": { "temperature_2m": 4.6, "weather_code": 61, "is_day": 0 },
            "daily": {
                "time": ["2026-12-20", "2026-12-21", "broken"],
                "weather_code": [0, 95, 3],
                "temperature_2m_max": [7.0, 5.5, 1.0],
                "temperature_2m_min": [-1.0, 2.0, 1.0],
            }
        });
        let found = read_forecast(&answer, "Testville").expect("is complete");
        assert_eq!((found.sky, found.night, found.days.len()), (Sky::Rain, true, 2));
        assert_eq!((found.days[0].weekday, found.days[1].weekday), (6, 0), "Sunday, Monday");
        assert_eq!(found.days[1].sky, Sky::Storm);
        assert!(read_forecast(&Value::Null, "x").is_none());
        let far = serde_json::json!({ "results": [{ "name": "x", "latitude": 900.0, "longitude": 1.0 }] });
        assert!(read_place(&far).is_none());
    }

    #[test]
    #[ignore = "asks open-meteo.com"]
    fn the_weather_service_answers() {
        let mut place = None;
        let found = ask("London", &mut place).expect("is online").expect("is a city");
        assert!(found.city == "London" && found.days.len() == 5 && found.now.abs() < 130.0, "{found:?}");
        assert!(ask("Qzxwvqqq", &mut None).expect("is online").is_none());
    }
}
