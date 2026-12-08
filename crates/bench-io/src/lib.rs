//! Talking to the bench: the serial ports of the computer (a board's serial monitor, a DMM that sends its readings, the self-made
//! instruments of Ladder Lab) and SCPI instruments over a serial port or the LAN (raw socket, port 5025).
//!
//! A [`Link`] is one open connection: a thread reads what comes in and hands it over as text ([`Event::Data`]); writes go out at
//! once. [`LineBuffer`] cuts that text into lines, and [`reading`] takes the number out of a line ("+1.234E+00", "v,AIN0,1.2345",
//! "1.2345 V"), so [`Link::read_value`] can ask an instrument for a value and wait for the answer.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The port SCPI instruments listen on for raw commands over the LAN.
pub const SCPI_PORT: u16 = 5025;

/// The speeds offered for a serial port (bits per second).
pub const BAUDS: [u32; 8] = [9600, 19200, 38400, 57600, 115200, 230400, 460800, 921600];

/// A serial port of the computer.
#[derive(Clone, Debug, PartialEq)]
pub struct PortInfo {
    /// What to open ("COM5", "/dev/ttyACM0").
    pub name: String,
    /// What it is, when the system says ("USB: Arduino Uno (2341:0043)", "Bluetooth"); empty otherwise.
    pub label: String,
}

/// The serial ports of the computer, sorted by name (COM3 before COM10).
pub fn ports() -> Vec<PortInfo> {
    let mut v: Vec<PortInfo> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let label = match p.port_type {
                serialport::SerialPortType::UsbPort(u) => {
                    let what = u.product.or(u.manufacturer).unwrap_or_default();
                    if what.is_empty() { format!("USB ({:04x}:{:04x})", u.vid, u.pid) } else { format!("USB: {what} ({:04x}:{:04x})", u.vid, u.pid) }
                }
                serialport::SerialPortType::BluetoothPort => "Bluetooth".into(),
                _ => String::new(),
            };
            PortInfo { name: p.port_name, label }
        })
        .collect();
    v.sort_by_key(|p| port_order(&p.name));
    v
}

/// "COM10" after "COM9": the letters, then the number.
fn port_order(name: &str) -> (String, u64) {
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (head, num) = name.split_at(name.len() - digits);
    (head.to_string(), num.parse().unwrap_or(0))
}

/// Where to connect: a serial port at a speed, or an instrument on the LAN.
#[derive(Clone, Debug, PartialEq)]
pub enum Endpoint {
    Serial { port: String, baud: u32 },
    Tcp { addr: String },
}

impl Endpoint {
    /// "COM5" / "/dev/ttyACM0" is a serial port (at `baud`); "192.168.1.20", "192.168.1.20:5025" or "tcp:dmm.local" is the LAN
    /// (port 5025 when none is given).
    pub fn parse(text: &str, baud: u32) -> Result<Endpoint, String> {
        let t = text.trim();
        if t.is_empty() {
            return Err("つなぐ先がありません。シリアルポート (例: COM5) か、LAN の計測器のアドレス (例: 192.168.1.20) を入れてください".into());
        }
        let lan = t.strip_prefix("tcp:").or_else(|| t.strip_prefix("TCP:"));
        let looks_lan = lan.is_some() || t.chars().next().is_some_and(|c| c.is_ascii_digit()) && t.contains('.');
        if looks_lan {
            let a = lan.unwrap_or(t).trim();
            let addr = if a.rsplit_once(':').is_some_and(|(_, p)| p.parse::<u16>().is_ok()) { a.to_string() } else { format!("{a}:{SCPI_PORT}") };
            return Ok(Endpoint::Tcp { addr });
        }
        if baud == 0 {
            return Err("シリアルの速さ (ボーレート) が 0 です。つなぐ機器と同じ値 (Arduino の Serial.begin の値。例: 9600・115200) にしてください".into());
        }
        Ok(Endpoint::Serial { port: t.to_string(), baud })
    }

    /// "COM5 (115200)" / "192.168.1.20:5025".
    pub fn text(&self) -> String {
        match self {
            Endpoint::Serial { port, baud } => format!("{port} ({baud})"),
            Endpoint::Tcp { addr } => addr.clone(),
        }
    }
}

/// What the reading thread hands over.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Text that came in (as it came: a part of a line, or several lines).
    Data(String),
    /// The connection ended (the reason, when it was not closed from here).
    Closed(Option<String>),
}

/// One open connection.
pub struct Link {
    endpoint: Endpoint,
    writer: Box<dyn Write + Send>,
    rx: Receiver<Event>,
    stop: Arc<AtomicBool>,
    /// Text that came in while `read_value` waited (`poll` still gives it to the monitor).
    pending: String,
    closed: Option<Option<String>>,
    /// A question is waiting for its answer (`ask`): `poll` leaves the incoming text to `answer`.
    asking: bool,
}

/// The two halves of a connection: what to read from and what to write to.
type Halves = (Box<dyn Read + Send>, Box<dyn Write + Send>);

fn open_halves(e: &Endpoint) -> Result<Halves, String> {
    match e {
        Endpoint::Serial { port, baud } => {
            let p = serialport::new(port, *baud).timeout(Duration::from_millis(50)).open().map_err(|err| serial_error(port, &err.to_string()))?;
            let r = p.try_clone().map_err(|err| serial_error(port, &err.to_string()))?;
            Ok((Box::new(r), Box::new(p)))
        }
        Endpoint::Tcp { addr } => {
            use std::net::ToSocketAddrs;
            let to = addr.to_socket_addrs().map_err(|err| format!("{addr} が見つかりません ({err})。IP アドレスと、計測器の LAN の設定を確かめてください"))?.next().ok_or_else(|| format!("{addr} が見つかりません"))?;
            let s = std::net::TcpStream::connect_timeout(&to, Duration::from_secs(3))
                .map_err(|err| format!("{addr} につながりません ({err})。計測器の電源・LAN ケーブル・IP アドレスと、計測器の設定で「LAN の SCPI (ソケット、ポート 5025)」が有効かを確かめてください"))?;
            s.set_read_timeout(Some(Duration::from_millis(50))).ok();
            s.set_nodelay(true).ok();
            let r = s.try_clone().map_err(|err| err.to_string())?;
            Ok((Box::new(r), Box::new(s)))
        }
    }
}

/// The reason a serial port did not open, with what to do.
fn serial_error(port: &str, err: &str) -> String {
    let l = err.to_lowercase();
    if l.contains("access is denied") || l.contains("busy") || l.contains("permission") {
        format!("{port} はほかのソフトが使っています ({err})。Arduino IDE のシリアルモニタ・書き込み中のツール・ほかの窓のモニタを閉じてから開いてください")
    } else if l.contains("not found") || l.contains("cannot find") || l.contains("no such") || l.contains("指定されたファイル") {
        format!("{port} が見つかりません ({err})。USB ケーブルを挿し直し、「ポート」の一覧を更新してください (データの線が無い充電用のケーブルでは出ません)")
    } else {
        format!("{port} を開けません ({err})")
    }
}

impl Link {
    pub fn open(e: &Endpoint) -> Result<Link, String> {
        let (reader, writer) = open_halves(e)?;
        Ok(Link::from_halves(e.clone(), reader, writer))
    }

    /// A link over any reader and writer (the tests use pipes).
    pub fn from_halves(endpoint: Endpoint, mut reader: Box<dyn Read + Send>, writer: Box<dyn Write + Send>) -> Link {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut text = Utf8Text::default();
            loop {
                if stopping.load(Ordering::Relaxed) {
                    let _ = tx.send(Event::Closed(None));
                    return;
                }
                match reader.read(&mut buf) {
                    Ok(0) => {
                        let _ = tx.send(Event::Closed(Some("相手が接続を切りました".into())));
                        return;
                    }
                    Ok(n) => {
                        let s = text.push(&buf[..n]);
                        if !s.is_empty() && tx.send(Event::Data(s)).is_err() {
                            return;
                        }
                    }
                    Err(err) if matches!(err.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted) => {}
                    Err(err) => {
                        let _ = tx.send(Event::Closed(Some(format!("読めなくなりました ({err})。USB ケーブルが抜けたか、機器がリセットされました"))));
                        return;
                    }
                }
            }
        });
        Link { endpoint, writer, rx, stop, pending: String::new(), closed: None, asking: false }
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Sends `text` as it is.
    pub fn send(&mut self, text: &str) -> Result<(), String> {
        self.writer.write_all(text.as_bytes()).and_then(|_| self.writer.flush()).map_err(|e| format!("送れませんでした ({e})"))
    }

    /// What came in since the last call (text as it came), and whether the connection ended (with the reason).
    pub fn poll(&mut self) -> (String, Option<Option<String>>) {
        let mut s = std::mem::take(&mut self.pending);
        while !self.asking && let Ok(ev) = self.rx.try_recv() {
            match ev {
                Event::Data(d) => s.push_str(&d),
                Event::Closed(why) => self.closed = Some(why),
            }
        }
        (s, self.closed.clone())
    }

    /// Asks with `query` (a line; empty: only listens, for a meter that sends by itself) and waits up to `timeout` for a line with
    /// a number in it; `field` picks which number (`reading`). Lines starting with `#` are notes, not readings.
    pub fn read_value(&mut self, query: &str, field: &Field, timeout: Duration) -> Result<f64, String> {
        self.read(&MeterSetup { query: query.into(), field: field.clone(), sd: None }, timeout).map(|(v, _)| v)
    }

    /// `read_value` with the meter's setup: the value, and its spread when the setup names one. Waits for the answer; `ask` and
    /// `answer` do the same without waiting (a window drawn every frame).
    pub fn read(&mut self, m: &MeterSetup, timeout: Duration) -> Result<(f64, Option<f64>), String> {
        let mut a = self.ask(m, timeout)?;
        loop {
            if let Some(r) = self.answer(&mut a, timeout) {
                return r;
            }
        }
    }

    /// Sends the setup's question (nothing for a meter that sends by itself); the answer is looked for by `answer`. Until it is
    /// settled, `poll` gives only what `answer` has seen (so the monitor still shows the exchange, and does not take the answer).
    pub fn ask(&mut self, m: &MeterSetup, timeout: Duration) -> Result<Asking, String> {
        // what came before the question is not its answer
        let (old, _) = self.poll();
        self.pending.push_str(&old);
        if !m.query.trim().is_empty() {
            self.send(&format!("{}\n", m.query.trim()))?;
        }
        self.asking = true;
        Ok(Asking { setup: m.clone(), lines: LineBuffer::default(), end: Instant::now() + timeout, timeout, seen: vec![] })
    }

    /// Looks at what has come for the question `a`, waiting up to `wait` (zero: only what is there): the reading or why not, once
    /// it is settled; `None` while the answer may still come.
    pub fn answer(&mut self, a: &mut Asking, wait: Duration) -> Option<Result<(f64, Option<f64>), String>> {
        let r = self.answer_inner(a, wait);
        if r.is_some() {
            self.asking = false;
        }
        r
    }

    fn answer_inner(&mut self, a: &mut Asking, wait: Duration) -> Option<Result<(f64, Option<f64>), String>> {
        let until = (Instant::now() + wait).min(a.end);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let ev = if left.is_zero() {
                match self.rx.try_recv() {
                    Ok(e) => Some(e),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => return Some(Err("接続が閉じました".into())),
                }
            } else {
                match self.rx.recv_timeout(left) {
                    Ok(e) => Some(e),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return Some(Err("接続が閉じました".into())),
                }
            };
            match ev {
                Some(Event::Data(d)) => {
                    self.pending.push_str(&d);
                    for line in a.lines.push(&d) {
                        match read_field(&line, &a.setup.field) {
                            Got::Value(v) => return Some(Ok((v, a.setup.sd.as_ref().and_then(|f| reading(&line, f)).map(f64::abs)))),
                            Got::Over => return Some(Err(format!("レンジを超えています ({line})。レンジを上げるか、測る点を確かめてください"))),
                            Got::Nothing => {}
                        }
                        if line.trim_start().starts_with("error") || line.contains("-113") || line.contains("Undefined header") {
                            return Some(Err(format!("機器が命令を受け付けませんでした: {line}")));
                        }
                        a.seen.push(line);
                    }
                }
                Some(Event::Closed(why)) => {
                    self.closed = Some(why.clone());
                    return Some(Err(why.unwrap_or_else(|| "接続が閉じました".into())));
                }
                None if Instant::now() >= a.end => {
                    let last = a.seen.last().map(|l| format!(" (最後の行: {l})")).unwrap_or_default();
                    return Some(Err(format!(
                        "{} から {:.1} 秒、数の入った答えが来ませんでした{last}。命令 (例: MEAS:VOLT:DC?)・速さ・改行の設定を確かめてください",
                        self.endpoint.text(),
                        a.timeout.as_secs_f64()
                    )));
                }
                None => return None,
            }
        }
    }
}

/// A question sent to a meter, waiting for its answer (`Link::ask`, `Link::answer`).
pub struct Asking {
    setup: MeterSetup,
    lines: LineBuffer,
    end: Instant,
    timeout: Duration,
    /// The lines that came and were not the answer (the last is told when none comes).
    seen: Vec<String>,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Bytes into text, keeping a character cut between two reads for the next.
#[derive(Default)]
struct Utf8Text {
    rest: Vec<u8>,
}

impl Utf8Text {
    fn push(&mut self, bytes: &[u8]) -> String {
        self.rest.extend_from_slice(bytes);
        let good = match std::str::from_utf8(&self.rest) {
            Ok(_) => self.rest.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => {
                // not UTF-8 at all (a wrong speed gives noise): show it as it is
                let s = String::from_utf8_lossy(&self.rest).into_owned();
                self.rest.clear();
                return s;
            }
        };
        let s = String::from_utf8_lossy(&self.rest[..good]).into_owned();
        self.rest.drain(..good);
        s
    }
}

/// Text cut into lines (`\n`, `\r\n` or `\r`); the unfinished end waits for the rest.
#[derive(Default)]
pub struct LineBuffer {
    part: String,
}

impl LineBuffer {
    /// The lines that `text` finished.
    pub fn push(&mut self, text: &str) -> Vec<String> {
        let mut out = vec![];
        for c in text.chars() {
            match c {
                '\n' | '\r' => {
                    if !self.part.is_empty() {
                        out.push(std::mem::take(&mut self.part));
                    }
                }
                c => self.part.push(c),
            }
        }
        out
    }

    /// The unfinished line.
    pub fn partial(&self) -> &str {
        &self.part
    }
}

/// Which number of a line is the reading.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Field {
    /// The last field that is a number.
    #[default]
    Last,
    /// The field at this place (0 = the first).
    Index(usize),
    /// The field "key=value" with this key ("value" in "meas,mode=DCV,value=1.2345,sd=0.0001").
    Key(String),
}

impl Field {
    /// "" → the last number, "2" → the third field, "value" → the field `value=…`.
    pub fn parse(text: &str) -> Field {
        let t = text.trim();
        if t.is_empty() {
            Field::Last
        } else if let Ok(k) = t.parse::<usize>() {
            Field::Index(k)
        } else {
            Field::Key(t.to_string())
        }
    }

    pub fn text(&self) -> String {
        match self {
            Field::Last => String::new(),
            Field::Index(k) => k.to_string(),
            Field::Key(k) => k.clone(),
        }
    }
}

/// What a line says for `field`: a number, over the range ("OL", "OVER", SCPI's 9.9E37), or nothing.
#[derive(Clone, Debug, PartialEq)]
pub enum Got {
    Value(f64),
    Over,
    Nothing,
}

/// The number in a line from an instrument. The fields are cut at commas, semicolons, tabs and spaces; `field` picks one. A unit
/// or SI prefix after the number is read ("1.2345 V", "12.5mV", "4.7k"). Lines starting with `#` are notes and give nothing.
pub fn reading(line: &str, field: &Field) -> Option<f64> {
    match read_field(line, field) {
        Got::Value(v) => Some(v),
        _ => None,
    }
}

/// `reading`, telling "over the range" apart from "no number".
pub fn read_field(line: &str, field: &Field) -> Got {
    let l = line.trim();
    if l.is_empty() || l.starts_with('#') {
        return Got::Nothing;
    }
    let fields: Vec<&str> = l.split([',', ';', '\t', ' ']).map(str::trim).filter(|f| !f.is_empty()).collect();
    let over = |f: &str| {
        let u = f.trim().to_ascii_uppercase();
        u == "OL" || u == "OVER" || u.parse::<f64>().is_ok_and(|v| v.abs() >= 9e37)
    };
    let one = |f: &str| if over(f) { Got::Over } else { number(f).map_or(Got::Nothing, Got::Value) };
    match field {
        Field::Index(k) => fields.get(*k).map_or(Got::Nothing, |f| one(f)),
        Field::Key(key) => fields
            .iter()
            .find_map(|f| f.split_once('=').filter(|(k, _)| k.trim().eq_ignore_ascii_case(key)).map(|(_, v)| one(v)))
            .unwrap_or(Got::Nothing),
        Field::Last => {
            if fields.iter().any(|f| over(f) || f.split_once('=').is_some_and(|(_, v)| over(v))) {
                return Got::Over;
            }
            fields.iter().rev().find_map(|f| number(f.rsplit('=').next().unwrap_or(f))).map_or(Got::Nothing, Got::Value)
        }
    }
}

/// How to get a reading from an instrument: what to ask, which number is the value and which (if any) is its spread.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct MeterSetup {
    /// The question (a line; empty: the meter sends by itself and the next line is read).
    pub query: String,
    pub field: Field,
    /// The standard deviation of the reading, when the meter gives it (the Ladder Lab DMM's `sd=`).
    pub sd: Option<Field>,
}

/// The usual instruments: (name, question, value field, spread field, what it is).
pub const PRESETS: [(&str, &str, &str, &str, &str); 4] = [
    ("SCPI の DMM (DC 電圧)", "MEAS:VOLT:DC?", "", "", "SCPI の命令が通る卓上の DMM (Keysight・Rigol・Siglent・OWON など)。USB の仮想シリアルか LAN (ポート 5025) で。答えは 1 行の数 (+1.234567E+00)"),
    ("SCPI の DMM (直流電流)", "MEAS:CURR:DC?", "", "", "SCPI の DMM の直流電流のレンジ。テスト棒を電流の端子に挿し替えてから"),
    ("Ladder Lab の DMM", "meas 10", "value", "sd", "自作の DMM (Ladder Lab)。115200 bps。「meas 10」で 10 回の平均を読み、行の value= が値、sd= が揺れ (標準偏差)。モードは先に「mode dcv」などで"),
    ("自分で送ってくる機器", "", "", "", "命令なしで、数の入った行を送り続ける機器 (Arduino の Serial.println(値) など)。次に来た行の最後の数を読みます"),
];
/// "+1.234E+00", "1.2345", "12.5mV", "4.7k", "-3.3V" → the value; words give `None`. "9.9E37" (SCPI's "over range") gives `None`.
pub fn number(s: &str) -> Option<f64> {
    let s = s.trim();
    if let Ok(v) = s.parse::<f64>() {
        return (v.is_finite() && v.abs() < 9e37).then_some(v);
    }
    // a number, then an SI prefix and a unit
    let end = s.char_indices().find(|(i, c)| !(c.is_ascii_digit() || matches!(c, '.' | '+' | '-') || (matches!(c, 'e' | 'E') && s[i + 1..].starts_with(|d: char| d.is_ascii_digit() || d == '-' || d == '+')))).map_or(s.len(), |(i, _)| i);
    let v: f64 = s[..end].parse().ok()?;
    let rest = &s[end..];
    let mult = match rest.chars().next() {
        None => 1.0,
        Some('p') => 1e-12,
        Some('n') => 1e-9,
        Some('u') | Some('µ') | Some('μ') => 1e-6,
        Some('m') if !rest.starts_with("mho") => 1e-3,
        Some('k') | Some('K') => 1e3,
        Some('M') => 1e6,
        Some('G') => 1e9,
        Some(c) if c.is_alphabetic() || c == 'Ω' || c == '°' || c == '%' => 1.0,
        _ => return None,
    };
    // "1.2V" is a value; "12abc" with a prefix-looking letter followed by more is still read (the rest is the unit)
    Some(v * mult)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_from_lines() {
        let last = Field::Last;
        assert_eq!(reading("+1.234567E+00", &last), Some(1.234567));
        assert_eq!(reading("v,AIN0,1.2345", &last), Some(1.2345));
        assert_eq!(reading("v,AIN0,1.2345,0.0001", &Field::parse("2")), Some(1.2345));
        assert_eq!(reading("12.5 mV", &last), Some(12.5));
        assert_eq!(reading("12.5mV", &last), Some(0.0125));
        assert_eq!(reading("R = 4.7k", &last), Some(4700.0));
        assert_eq!(reading("# t_s,value", &last), None);
        assert_eq!(reading("error,timeout (DRDY)", &last), None);
        assert_eq!(read_field("+9.90000000E+37", &last), Got::Over, "SCPI over range");
        assert_eq!(reading("12.3,4.5", &Field::Index(0)), Some(12.3));
        // the Ladder Lab DMM
        let line = "meas,mode=DCV,n=10,value=1.2345678,unit=V,sd=0.0000123,adc_V=0.6172839";
        assert_eq!(reading(line, &Field::parse("value")), Some(1.2345678));
        assert_eq!(reading(line, &Field::parse("sd")), Some(0.0000123));
        assert_eq!(read_field("meas,mode=DCV,n=10,value=OL", &Field::parse("value")), Got::Over);
    }

    #[test]
    fn lines_and_endpoints() {
        let mut lb = LineBuffer::default();
        assert_eq!(lb.push("ab"), Vec::<String>::new());
        assert_eq!(lb.push("c\r\nde\nf"), vec!["abc", "de"]);
        assert_eq!(lb.partial(), "f");
        let mut u = Utf8Text::default();
        let b = "温度".as_bytes();
        assert_eq!(u.push(&b[..2]), "");
        assert_eq!(u.push(&b[2..]), "温度");
        assert_eq!(Endpoint::parse("COM5", 115200).unwrap(), Endpoint::Serial { port: "COM5".into(), baud: 115200 });
        assert_eq!(Endpoint::parse("192.168.1.20", 9600).unwrap(), Endpoint::Tcp { addr: "192.168.1.20:5025".into() });
        assert_eq!(Endpoint::parse("tcp:dmm.local:5555", 9600).unwrap(), Endpoint::Tcp { addr: "dmm.local:5555".into() });
        assert!(Endpoint::parse(" ", 9600).is_err());
        assert_eq!(port_order("COM10") > port_order("COM9"), true);
    }

    /// A SCPI meter on the LAN (a socket in the test): the question goes out, the answer's number comes back; a meter that sends by
    /// itself is read without a question.
    #[test]
    fn a_scpi_meter_over_tcp() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = server.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let mut buf = [0u8; 256];
            let mut got = String::new();
            while !got.contains('\n') {
                let n = s.read(&mut buf).unwrap();
                got.push_str(&String::from_utf8_lossy(&buf[..n]));
            }
            assert_eq!(got, "MEAS:VOLT:DC?\n");
            s.write_all(b"# note\r\n+3.30012E+00\r\n").unwrap();
            std::thread::sleep(Duration::from_millis(300));
            s.write_all(b"stream,1.5\n").unwrap();
            std::thread::sleep(Duration::from_millis(500));
        });
        let mut link = Link::open(&Endpoint::Tcp { addr }).unwrap();
        let v = link.read_value("MEAS:VOLT:DC?", &Field::Last, Duration::from_secs(3)).unwrap();
        assert!((v - 3.30012).abs() < 1e-9);
        assert_eq!(link.read_value("", &Field::Last, Duration::from_secs(3)).unwrap(), 1.5);
        // the monitor still sees everything that came in
        let (text, _) = link.poll();
        assert!(text.contains("# note") && text.contains("stream,1.5"), "{text:?}");
    }
}
