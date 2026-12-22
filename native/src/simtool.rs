//! SIMULATION: von Werkzeug zu Werkzeug springen (Knöpfe im Abspieler). Unterteil von simtab.rs, nur Rechnung.
//!
//! Ein Werkzeug beginnt an einem Halt für den Werkzeugwechsel (M6, M0, M1 – dieselbe Regel wie in „Job fortsetzen“,
//! run::tool_stop: das Nachmessen gegen Wärmegang ist keiner). Abschnitte, in denen nichts geschnitten wird (Kopf vor
//! dem ersten M6, Parkfahrt nach dem letzten Halt), zählen nicht. Bewegt nur die Simulation, nie die Maschine.
use super::*;

/// Anfang eines Werkzeugs im Programm
#[derive(Debug, Clone, PartialEq)]
pub struct ToolAt {
    /// Zeile des Wechsels (0-basiert); None = das Werkzeug, mit dem das Programm beginnt
    pub line: Option<u32>,
    /// Zeit der ersten Bewegung mit ihm
    pub time: f64,
    /// Hinweis am Wechsel (fremder Text, nur zum Anzeigen), sonst leer
    pub note: String,
}

/// Alle Werkzeuge des Programms, der Reihe nach
pub fn tools_of<'a>(p: &Program, lines: impl Iterator<Item = &'a str>) -> Vec<ToolAt> {
    let changes = lines.enumerate().filter(|(_, l)| l.bytes().any(|b| b == b'M' || b == b'm')).filter_map(|(i, l)| Some((i as u32, crate::run::tool_stop(l)?)));
    let mut starts = vec![(None, String::new())];
    starts.extend(changes.map(|(i, n)| (Some(i), clean_line(&n))));
    let first = |l: &Option<u32>| l.map_or(0, |l| first_move_of_line(p, l));
    let mut out = vec![];
    for (k, (line, note)) in starts.iter().enumerate() {
        let (a, b) = (first(line), starts.get(k + 1).map_or(p.t0.len(), |n| first(&n.0)));
        if a < b && p.kind[a..b].contains(&gcodesim::MOVE_CUT) {
            out.push(ToolAt { line: *line, time: p.t0[a], note: note.clone() });
        }
    }
    out
}

/// so nah am Anfang eines Werkzeugs steht die Simulation „am Anfang“ (Sekunden)
const AT: f64 = 1e-3;

/// Werkzeug zur Zeit `now` (vor dem ersten: das erste)
pub fn tool_now(tools: &[ToolAt], now: f64) -> usize {
    tools.partition_point(|t| t.time <= now + AT).saturating_sub(1)
}

/// Wohin der Knopf springt: vor = Anfang des nächsten Werkzeugs; zurück = Anfang von diesem, steht sie schon dort, des
/// vorigen. None = dort gibt es keins (Knopf grau); mit nur einem Werkzeug immer
pub fn step_tool(tools: &[ToolAt], now: f64, dir: i32) -> Option<usize> {
    if tools.len() < 2 {
        return None;
    }
    let cur = tool_now(tools, now);
    if dir > 0 {
        return Some(cur + 1).filter(|&n| n < tools.len());
    }
    if now > tools[cur].time + AT { Some(cur) } else { cur.checked_sub(1) }
}

impl SimTab {
    /// Zum Anfang eines Werkzeugs; „Ab hier fortsetzen“ beginnt dann genau am Wechsel (die Maschine fragt nach dem Werkzeug)
    pub(super) fn jump_to_tool(&mut self, n: usize) {
        let Some((line, time)) = self.tools.get(n).map(|t| (t.line, t.time)) else { return };
        self.playing = false;
        self.hi_line = None;
        self.seek(time);
        self.tool_at = line.map(|l| (l, self.time));
        self.scroll_to = line.map(|l| l as usize).or(self.scroll_to);
    }

    /// Zeile des Werkzeugwechsels, solange die Simulation noch genau dort steht
    pub(super) fn at_tool(&self) -> Option<u32> {
        self.tool_at.filter(|a| a.1 == self.time).map(|a| a.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools(text: &str) -> (Program, Vec<ToolAt>) {
        let p = gcodesim::parse(text, &options());
        let t = tools_of(&p, text.split('\n'));
        (p, t)
    }

    const TWO: &str = "(Tool: End mill)\nG21 G90\nG0 Z5\nM3 S10000\nG0 X0 Y0\nG1 Z-1 F300\nG1 X50 F600\nG0 Z5\nM5\nM0 (TOOL CHANGE 2: insert V-bit)\nM3 S9000\nG0 X5\nG1 Z-1 F300\nG1 X20\nM0 (Re-measure tool - thermal drift)\nG1 X30\nG0 Z5\nM5\nM30";

    #[test]
    fn every_tool_with_its_start() {
        let (p, t) = tools(TWO);
        assert_eq!(t.iter().map(|t| t.line).collect::<Vec<_>>(), vec![None, Some(9)]);
        assert_eq!((t[0].time, t[1].note.as_str()), (0.0, "TOOL CHANGE 2: insert V-bit"));
        // Anfang = erste Bewegung nach dem Wechsel
        let i = move_at_time(&p, t[1].time).unwrap();
        assert_eq!(p.line[i], 11);
        // Steuerung mit Werkzeugtabelle: das erste Werkzeug beginnt an seinem M6, der Kopf davor zählt nicht; ein Halt am
        // Ende ohne Schnitt auch nicht
        let (_, t) = tools("G21 G90\nG0 Z5\nM6 T1 (load tool 1)\nG1 X10 F500\nG0 Z5\nM6 T2\nG1 X20\nG0 Z9\nM0\nG0 X0\nM30");
        assert_eq!(t.iter().map(|t| (t.line, t.note.as_str())).collect::<Vec<_>>(), vec![(Some(2), "load tool 1"), (Some(5), "M6 T2")]);
        assert!(tools("").1.is_empty() && tools("G0 X5\nM30").1.is_empty());
    }

    #[test]
    fn the_buttons_go_from_tool_to_tool() {
        let at = |time: f64| ToolAt { line: None, time, note: String::new() };
        let t = [at(0.0), at(10.0), at(20.0)];
        // vor: immer das nächste, beim letzten keins
        assert_eq!([0.0, 9.0, 10.0, 15.0, 20.0, 99.0].map(|n| step_tool(&t, n, 1)), [Some(1), Some(1), Some(2), Some(2), None, None]);
        // zurück: erst der Anfang von diesem, dann das vorige
        assert_eq!([0.0, 9.0, 10.0, 15.0, 20.0, 99.0].map(|n| step_tool(&t, n, -1)), [None, Some(0), Some(0), Some(1), Some(1), Some(2)]);
        // ein Werkzeug oder keins: nichts zu springen
        assert_eq!((step_tool(&t[..1], 5.0, 1), step_tool(&t[..1], 5.0, -1), step_tool(&[], 5.0, -1)), (None, None, None));
        // Kopf vor dem ersten Werkzeug
        let late = [at(3.0), at(8.0)];
        assert_eq!((tool_now(&late, 0.0), step_tool(&late, 0.0, -1), step_tool(&late, 0.0, 1)), (0, None, Some(1)));
    }

    #[test]
    fn resuming_starts_at_the_change_only_while_standing_there() {
        let (p, t) = tools(TWO);
        let mut s = SimTab::load(None);
        s.data = Some(Data { name: String::new(), source: Source::Job, text: Arc::new(TWO.into()), starts: line_starts(TWO), prog: Arc::new(p), rot: None, cmd: vec![], cp: None });
        s.tools = t;
        s.hi_line = Some(6);
        s.jump_to_tool(1);
        assert_eq!((s.at_tool(), s.hi_line, s.cur_line(), s.scroll_to, s.playing), (Some(9), None, Some(11), Some(9), false));
        // weitergespielt: die Stelle der Simulation gilt
        s.seek(s.time + 0.5);
        assert_eq!(s.at_tool(), None);
        // das erste Werkzeug hat keinen Wechsel
        s.jump_to_tool(0);
        assert_eq!((s.at_tool(), s.time), (None, 0.0));
        s.jump_to_tool(7);
        assert_eq!(s.time, 0.0);
    }
}
