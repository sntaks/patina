//! Playback progress from provider `postMessage` payloads. vidcore and vixsrc
//! share one shape (see `docs/spike-results.md`):
//! `{"type":"PLAYER_EVENT","data":{"event":"timeupdate","currentTime":12,"duration":8175.7}}`.

use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProgressEvent {
    Play,
    Pause,
    TimeUpdate,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    pub event: ProgressEvent,
    pub current: f64,
    pub duration: f64,
}

/// Parses a provider payload. `None` for anything that is not a
/// `PLAYER_EVENT` with a finite, positive duration and a finite current time.
pub fn parse_player_event(data: &Value) -> Option<Progress> {
    if data["type"].as_str()? != "PLAYER_EVENT" {
        return None;
    }
    let inner = &data["data"];
    let event = match inner["event"].as_str()? {
        "play" => ProgressEvent::Play,
        "pause" => ProgressEvent::Pause,
        "timeupdate" => ProgressEvent::TimeUpdate,
        _ => ProgressEvent::Other,
    };
    let current = inner["currentTime"].as_f64().filter(|c| c.is_finite())?;
    let duration = inner["duration"]
        .as_f64()
        .filter(|d| d.is_finite() && *d > 0.0)?;
    Some(Progress {
        event,
        current,
        duration,
    })
}

/// Percentage watched, clamped to 0..=100.
pub fn pct(p: &Progress) -> f32 {
    let v = (p.current / p.duration * 100.0) as f32;
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 100.0) }
}

/// True within the last second of anything longer than a minute (no provider
/// sends an explicit `ended`).
pub fn is_ended(p: &Progress) -> bool {
    p.duration > 60.0 && p.current >= p.duration - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_player_event_vidcore() {
        let sample = json!({"type":"PLAYER_EVENT","data":{"event":"timeupdate","currentTime":12,"duration":8175.7}});
        let p = parse_player_event(&sample).unwrap();
        assert_eq!(p.event, ProgressEvent::TimeUpdate);
        assert_eq!(p.current, 12.0);
        assert_eq!(p.duration, 8175.7);
        assert!((pct(&p) - 0.1468).abs() < 0.001);
        assert!(!is_ended(&p));
    }

    #[test]
    fn parse_player_event_vixsrc() {
        // Same top-level shape; on play/pause vixsrc nests player state under data.data.
        let sample = json!({"type":"PLAYER_EVENT","data":{"event":"pause","currentTime":600.5,"duration":3000,"data":{"paused":true}}});
        let p = parse_player_event(&sample).unwrap();
        assert_eq!(p.event, ProgressEvent::Pause);
        assert_eq!(p.current, 600.5);
        assert_eq!(p.duration, 3000.0);
        assert!((pct(&p) - 20.0167).abs() < 0.001);
        let play =
            json!({"type":"PLAYER_EVENT","data":{"event":"play","currentTime":0,"duration":3000}});
        assert_eq!(
            parse_player_event(&play).unwrap().event,
            ProgressEvent::Play
        );
        let seek = json!({"type":"PLAYER_EVENT","data":{"event":"seeked","currentTime":1,"duration":3000}});
        assert_eq!(
            parse_player_event(&seek).unwrap().event,
            ProgressEvent::Other
        );
    }

    #[test]
    fn ended_near_duration() {
        let at = |current: f64, duration: f64| Progress {
            event: ProgressEvent::TimeUpdate,
            current,
            duration,
        };
        assert!(is_ended(&at(8174.7, 8175.7)));
        assert!(is_ended(&at(8175.7, 8175.7)));
        assert!(is_ended(&at(9000.0, 8175.7)));
        assert!(!is_ended(&at(8174.0, 8175.7)));
        // Short clips (ads, intros) never count as the end of the title.
        assert!(!is_ended(&at(30.0, 30.0)));
        assert_eq!(pct(&at(9000.0, 8175.7)), 100.0);
        assert_eq!(pct(&at(-5.0, 100.0)), 0.0);
    }

    #[test]
    fn rejects_non_player_payloads() {
        for bad in [
            json!({"type":"MEDIA_DATA","data":{"event":"timeupdate","currentTime":1,"duration":10}}),
            json!({"itIsMessageForCreative":true}),
            json!({"raw":"hello"}),
            json!("PLAYER_EVENT"),
            json!(null),
            json!({"type":"PLAYER_EVENT"}),
            json!({"type":"PLAYER_EVENT","data":{"event":"timeupdate","currentTime":1}}),
            json!({"type":"PLAYER_EVENT","data":{"event":"timeupdate","currentTime":1,"duration":0}}),
            json!({"type":"PLAYER_EVENT","data":{"event":"timeupdate","currentTime":1,"duration":-3}}),
            json!({"type":"PLAYER_EVENT","data":{"event":"timeupdate","currentTime":1,"duration":"NaN"}}),
            json!({"type":"PLAYER_EVENT","data":{"event":"timeupdate","currentTime":"1","duration":10}}),
            json!({"type":"PLAYER_EVENT","data":{"currentTime":1,"duration":10}}),
        ] {
            assert_eq!(parse_player_event(&bad), None, "{bad}");
        }
        assert!(!is_ended(&Progress {
            event: ProgressEvent::Other,
            current: f64::NAN,
            duration: f64::NAN
        }));
    }
}
