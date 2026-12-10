//! NULLFAHRT – die Entscheidung ohne Oberfläche: darf nach der Referenzfahrt der X/Y-Nullpunkt gesetzt werden?
//!
//! Gefragt wird erst, nachdem das Board die Referenzfahrt ($H) bestätigt hat. Im Zweifel nie: ein falscher Nullpunkt
//! fährt beim nächsten Job an die falsche Stelle.

/// So lange darf die Referenzfahrt dauern (große Maschinen fahren langsam)
pub const ZERO_HOME_TIMEOUT: f64 = 300_000.0;
/// Erst nach dieser Zeit ist der Zustand sicher neu (der Statusbericht kommt mehrmals je Sekunde)
const SETTLE: f64 = 600.0;
/// Steht die Maschine dann immer noch nicht, wird nichts gesetzt
const GIVE_UP: f64 = 10_000.0;

#[derive(Debug, PartialEq)]
pub enum ZeroHome {
    Wait,
    Zero,
    Stop,
}

/// `same`: noch dieselbe verbundene Maschine, kein Job, kein Antasten · `waited`: Millisekunden seit der Bestätigung
pub fn zero_home_step(same: bool, state: &str, waited: f64) -> ZeroHome {
    let head = state.split(':').next().unwrap_or("");
    if !same || waited > GIVE_UP {
        return ZeroHome::Stop;
    }
    match head {
        "Idle" if waited >= SETTLE => ZeroHome::Zero,
        "Idle" | "Home" | "" => ZeroHome::Wait,
        // die Fahrt hob den Alarm auf: klassisches GRBL schweigt so lange, die alte Meldung steht noch da
        "Alarm" if waited < SETTLE => ZeroHome::Wait,
        _ => ZeroHome::Stop, // Alarm, Jog, Run, Hold, Tür … – dann steht sie nicht mehr am Referenzpunkt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_only_when_standing_at_home() {
        assert_eq!(zero_home_step(true, "Idle", 600.0), ZeroHome::Zero);
        assert_eq!(zero_home_step(true, "Idle", 0.0), ZeroHome::Wait); // könnte noch der alte Zustand sein
        assert_eq!(zero_home_step(true, "Alarm:1", 0.0), ZeroHome::Wait); // auch
        assert_eq!(zero_home_step(true, "Home", 5000.0), ZeroHome::Wait);
        assert_eq!(zero_home_step(true, "", 5000.0), ZeroHome::Wait);
        assert_eq!(zero_home_step(true, "Home", 10_100.0), ZeroHome::Stop);
    }

    #[test]
    fn anything_else_keeps_the_old_zero() {
        for s in ["Alarm", "Alarm:1", "Jog", "Run", "Hold:0", "Door:1", "Check", "Sleep", "Tool"] {
            assert_eq!(zero_home_step(true, s, 700.0), ZeroHome::Stop, "{s}");
        }
        for s in ["Jog", "Run", "Hold:0"] {
            assert_eq!(zero_home_step(true, s, 0.0), ZeroHome::Stop, "{s}");
        }
        assert_eq!(zero_home_step(false, "Idle", 700.0), ZeroHome::Stop); // getrennt, andere Maschine, Job, Antasten
    }
}
