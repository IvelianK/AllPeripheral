// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! One setting of a device changed from outside the page: by a shortcut, or by `--set`.

use super::*;
use crate::actions::How;

/// Whether a shortcut can change it: only what is a single value. The memory of a device is not made to be written many times a day.
fn turns(s: &Setting) -> bool {
    matches!(s.kind, Kind::Toggle | Kind::Range { .. } | Kind::Choice { .. }) && s.id != "profile" && !s.id.starts_with("memory_")
}

fn close(want: f64, got: f64, step: f64) -> Option<f64> {
    Some((want - got).abs()).filter(|d| *d <= step.max(want.abs() * 0.01))
}

/// What it has to have next, from what it has.
fn turned(s: &Setting, was: &Value, how: &How) -> Result<Value> {
    if !turns(s) {
        return invalid("that setting cannot be changed with a shortcut");
    }
    match how {
        How::Add(n) => {
            let Kind::Range { min, max, step, .. } = s.kind else { return invalid("only a number can go up or down") };
            let Some(was) = was.as_f64() else { return invalid("the device does not say which value it has: choose an exact one") };
            let steps = ((was - min + n) / step).round().clamp(0.0, ((max - min) / step + 1e-6).floor());
            let new = min + steps * step;
            // From a value between two steps, rounding could stay or go back.
            let new = if (new - was) * n <= 0.0 { was } else { (new * 1e6).round() / 1e6 };
            // The page writes them so too, and some drivers only take whole ones.
            Ok(if new.fract() == 0.0 { json!(new as i64) } else { json!(new) })
        }
        How::Next(all) => {
            let at = match (&s.kind, was.as_f64()) {
                // Many devices round what they are given.
                (Kind::Range { step, .. }, Some(was)) => all.iter().enumerate().filter_map(|(i, v)| Some((i, close(v.as_f64()?, was, *step)?))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i),
                _ => all.iter().position(|v| matches(v, was)),
            };
            actions::step(at, all.len(), actions::Step::Next).map_or_else(|| invalid("choose at least one value"), |i| Ok(all[i].clone()))
        }
    }
}

/// What was typed after `--set`: `+100`, `-100`, `on`, `off`, `next`, `previous`, or one or more values to go through. `=-3` is a negative value.
fn typed(s: &Setting, words: &[String]) -> Result<How> {
    let unknown = |w: &str| Error::Invalid(format!("\"{w}\" is not a value of {}", s.id));
    let all = |back: bool| {
        let mut all = match &s.kind {
            Kind::Toggle => vec![json!(false), json!(true)],
            Kind::Choice { options } => options.iter().map(|o| o.value.clone()).collect(),
            _ => vec![],
        };
        if back {
            all.reverse();
        }
        How::Next(all)
    };
    match (&s.kind, words) {
        (Kind::Range { .. }, [w]) if w.starts_with(['+', '-']) => return w.parse().ok().filter(|n: &f64| n.is_finite() && *n != 0.0).map(How::Add).ok_or_else(|| unknown(w)),
        (Kind::Toggle | Kind::Choice { .. }, [w]) if matches!(w.as_str(), "next" | "previous") => return Ok(all(w == "previous")),
        _ => {}
    }
    words.iter().map(|w| {
        let exact = w.strip_prefix('=').unwrap_or(w);
        match &s.kind {
            Kind::Range { min, max, .. } => exact.parse::<f64>().ok().filter(|n| (*min..=*max).contains(n)).map(|n| if n.fract() == 0.0 { json!(n as i64) } else { json!(n) }),
            Kind::Toggle => match exact {
                "on" | "true" => Some(json!(true)),
                "off" | "false" => Some(json!(false)),
                _ => None,
            },
            Kind::Choice { options } => options.iter().find(|o| o.value.as_str().map_or_else(|| o.value.to_string(), String::from) == exact).or_else(|| options.iter().find(|o| o.label.eq_ignore_ascii_case(exact))).map(|o| o.value.clone()),
            _ => None,
        }.ok_or_else(|| unknown(w))
    }).collect::<Result<_>>().map(How::Next)
}

impl Service {
    /// In the thread of the device, which may have changed it by itself since it was last read.
    pub(super) fn turn(&self, d: &mut dyn Driver, l: &Link, id: &str, how: &How) -> Result<()> {
        let now = d.read()?;
        let Some(s) = now.iter().find(|s| s.id == id) else { return invalid("the device does not have that setting now") };
        let was = last(&now, &self.saved(d).settings, id);
        let mut new = turned(s, &was, how)?;
        // Where the real step of the device is wider, it goes on until it changes.
        if let (How::Add(n), Kind::Range { step, .. }) = (how, &s.kind)
            && !matches(&new, &was)
        {
            while matches(&d.fit(id, &new), &was) {
                let next = turned(s, &new, &How::Add(step.copysign(*n)))?;
                if next == new {
                    break;
                }
                new = next;
            }
        }
        if !s.value.is_null() && matches(&new, &was) {
            self.publish(d, l, Ok(now));
            return Ok(());
        }
        self.set(d, l, id, &new)
    }

    /// Changes it and says how it ends up.
    pub(super) fn change_setting(&self, device: &str, id: &str, how: &How) -> Result<String> {
        self.light_chosen(device, id, &json!(true));
        self.send(device, |reply| Job::Turn { device: device.into(), id: id.into(), how: how.clone(), reply })?;
        let v = self.views().remove(device).ok_or(Error::Offline)?;
        Ok(v.settings.iter().find(|s| s.id == id).map_or_else(String::new, |s| self.shown(s)))
    }

    /// Its name and its value, as a person reads them.
    fn shown(&self, s: &Setting) -> String {
        let value = match (&s.kind, &s.value) {
            (_, Value::Null) => return self.option(&s.label),
            (Kind::Toggle, v) => self.t(if v == &json!(true) { "On" } else { "Off" }),
            (Kind::Range { unit, .. }, v) => format!("{v} {}", self.t(unit)).trim_end().into(),
            (Kind::Choice { options }, v) => options.iter().find(|o| matches(&o.value, v)).map_or_else(|| v.to_string(), |o| self.option(&o.label)),
            (_, v) => v.to_string(),
        };
        format!("{}: {value}", self.option(&s.label))
    }

    /// `--set`: the device goes by its identifier or its name. The first failure is of whoever typed it.
    pub fn run_set(&self, device: &str, id: &str, words: &[String]) -> std::result::Result<Result<String>, String> {
        let views = self.views();
        let named: Vec<_> = views.iter().filter(|(key, v)| *key == device || v.name.eq_ignore_ascii_case(device)).collect();
        let list = |all: Vec<&str>| if all.is_empty() { "-".into() } else { all.join(", ") };
        let (key, v) = match named[..] {
            [one] => one,
            [] => return Err(format!("There is no device \"{device}\". Connected: {}", list(views.values().map(|v| &*v.name).collect()))),
            _ => return Err(format!("There are several devices called \"{device}\". Use an identifier: {}", list(named.iter().map(|(key, _)| key.as_str()).collect()))),
        };
        if v.settings.is_empty() && v.error.is_some() {
            return Ok(Err(Error::Offline));
        }
        let Some(s) = v.settings.iter().find(|s| s.id == id && turns(s)) else {
            return Err(format!("{} has no setting \"{id}\". It has: {}", v.name, list(v.settings.iter().filter(|s| turns(s)).map(|s| s.id).collect())));
        };
        if words.is_empty() {
            return Err(format!("Say what to change {id} to."));
        }
        // The same mark as `trusted` in the page.
        let model: String = format!("untested {} {}", key.chars().take(9).collect::<String>(), v.name).chars().filter(|c| !c.is_control()).take(200).collect();
        if !v.verified && !self.ui().seen.contains(&model) {
            return Ok(Err(Error::Busy(format!("nobody has tested {} with this app yet. Change something in its page first", v.name))));
        }
        let how = typed(s, words).map_err(|e| e.to_string())?;
        Ok(self.change_setting(key, id, &how))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(kind: Kind) -> Setting {
        Setting { id: "x", group: "", label: "X".into(), kind, value: Value::Null, help: "" }
    }

    fn range(min: f64, max: f64, step: f64) -> Setting {
        setting(Kind::Range { min, max, step, unit: "" })
    }

    #[test]
    fn up_and_down_stay_on_the_scale() {
        let to = |s: &Setting, was: Value, n| turned(s, &was, &How::Add(n));
        let dpi = range(100.0, 32000.0, 50.0);
        assert_eq!([to(&dpi, json!(800), 100.0), to(&dpi, json!(150), -100.0), to(&dpi, json!(31990), 500.0)], [Ok(json!(900)), Ok(json!(100)), Ok(json!(32000))]);
        // At the end it stays, and one step too small for it does nothing.
        assert_eq!([to(&dpi, json!(32000), 50.0), to(&dpi, json!(100), -50.0), to(&dpi, json!(800), 1.0)], [Ok(json!(32000)), Ok(json!(100)), Ok(json!(800))]);
        // From between two steps it never goes the other way.
        assert_eq!(to(&dpi, json!(820), 10.0), Ok(json!(850)));
        assert_eq!(to(&dpi, json!(830), 10.0), Ok(json!(850)));
        assert_eq!(to(&range(0.1, 4.0, 0.1), json!(0.3), 0.1), Ok(json!(0.4)));
        assert_eq!(to(&range(0.0, 100.0, 30.0), json!(90), 30.0), Ok(json!(90)));
        assert_eq!(to(&range(-6.0, 6.0, 1.0), json!(0), -9.0), Ok(json!(-6)));
        assert!(to(&dpi, Value::Null, 50.0).is_err() && to(&setting(Kind::Toggle), json!(true), 1.0).is_err());
    }

    /// Above 1000 it only goes by hundreds.
    struct Coarse(u64);
    impl Driver for Coarse {
        fn id(&self) -> String {
            "coarse".into()
        }
        fn name(&self) -> String {
            "Coarse".into()
        }
        fn category(&self) -> &'static str {
            "mouse"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            Ok(vec![Setting { id: "dpi", value: json!(self.0), ..range(100.0, 2000.0, 10.0) }])
        }
        fn fit(&self, _: &str, v: &Value) -> Value {
            let n = v.as_f64().unwrap();
            if n > 1000.0 { json!((n / 100.0).round() as u64 * 100) } else { v.clone() }
        }
        fn write(&mut self, _: &str, v: &Value) -> Result<()> {
            self.0 = v.as_u64().unwrap();
            Ok(())
        }
    }

    #[test]
    fn it_does_not_stay_where_the_real_step_is_wider() {
        let (s, dir) = crate::service::tests::service("coarse");
        let mut d = Coarse(1000);
        let l = Link { key: "k".into(), open: |_, _, _| Ok(vec![]) };
        let mut seen = vec![];
        for n in [20.0, 20.0, -20.0, -20.0, -20.0, 5000.0, 20.0] {
            s.turn(&mut d, &l, "dpi", &How::Add(n)).unwrap();
            seen.push(d.0);
        }
        assert_eq!(seen, [1100, 1200, 1100, 1000, 980, 2000, 2000]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn values_take_turns() {
        let next = |s: &Setting, was: Value, all: Value| turned(s, &was, &How::Next(serde_json::from_value(all).unwrap())).unwrap();
        let dpi = range(100.0, 32000.0, 50.0);
        assert_eq!([json!(400), json!(1600), json!(1000), Value::Null].map(|was| next(&dpi, was, json!([400, 1600]))), [json!(1600), json!(400), json!(400), json!(400)]);
        // The device rounded it.
        assert_eq!([next(&dpi, json!(799), json!([400, 800, 1600])), next(&range(1.0, 9000.0, 1.0), json!(805), json!([800, 805, 810]))], [json!(1600), json!(810)]);
        let on = setting(Kind::Toggle);
        assert_eq!([next(&on, json!(true), json!([false, true])), next(&on, json!(false), json!([false, true])), next(&on, json!(true), json!([true]))], [json!(false), json!(true), json!(true)]);
        assert!(turned(&on, &json!(true), &How::Next(vec![])).is_err());
        for id in ["profile", "memory_1_dpi_1"] {
            assert!(turned(&Setting { id, ..dpi.clone() }, &json!(800), &How::Add(50.0)).is_err(), "{id}");
        }
        assert!(turned(&setting(Kind::Info), &json!("1.0"), &How::Next(vec![json!("2.0")])).is_err());
    }

    /// A mouse whose own button changes the DPI without telling, and that rounds it to fifties.
    struct Mouse(u64, bool);
    static BUTTON: Mutex<Option<u64>> = Mutex::new(None);
    impl Driver for Mouse {
        fn id(&self) -> String {
            "1532-0001".into()
        }
        fn name(&self) -> String {
            "Ratón \"X\"".into()
        }
        fn category(&self) -> &'static str {
            "mouse"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            self.0 = lock(&BUTTON).take().unwrap_or(self.0);
            Ok(vec![Setting { id: "dpi", label: "DPI".into(), value: json!(self.0), ..range(100.0, 3200.0, 50.0) }, Setting { id: "ripple", label: "Ripple control".into(), value: json!(self.1), ..setting(Kind::Toggle) }, setting(Kind::Info)])
        }
        fn write(&mut self, id: &str, v: &Value) -> Result<()> {
            if id == "dpi" { self.0 = v.as_u64().ok_or(Error::Offline)? } else { self.1 = v.as_bool().ok_or(Error::Offline)? }
            Ok(())
        }
    }

    #[test]
    fn from_a_shortcut_and_from_outside() {
        use crate::web::{self, Applied};
        let (s, dir) = crate::service::tests::served("turn", || Box::new(Mouse(800, false)));
        s.alter(|c| { c.ui.lang = Some("en".into()); Ok(()) }).unwrap();
        let named = |id: &str| actions::Named { id: id.into(), name: id.into() };
        let press = |setting: &str, how| s.perform(&actions::Action::Set { device: named("1532-0001"), setting: named(setting), how });
        assert_eq!(press("dpi", How::Add(100.0)), ("Ratón \"X\"".into(), "DPI: 900".into(), false));
        // Its button had changed it meanwhile.
        *lock(&BUTTON) = Some(1600);
        assert_eq!(press("dpi", How::Add(-100.0)).1, "DPI: 1500");
        assert_eq!([press("dpi", How::Next(vec![json!(400), json!(1600)])).1, press("dpi", How::Next(vec![json!(400), json!(1600)])).1], ["DPI: 400", "DPI: 1600"]);
        assert_eq!(press("ripple", How::Next(vec![json!(false), json!(true)])).1, "Ripple control: On");
        assert!(press("x", How::Add(1.0)).2 && press("gone", How::Add(1.0)).2);
        // It is saved and can be undone like any other change.
        assert_eq!(s.look(|c| c.devices["1532-0001"].settings.clone()), *json!({ "dpi": 1600, "ripple": true }).as_object().unwrap());
        assert!(s.changed("1532-0001"));

        let page = web::Web::bind().unwrap();
        let (url, me) = (page.url(), s.clone());
        thread::spawn(move || page.run(me));
        let ask = |device: &str, setting: &str, to: &[&str]| web::set(&url, device, setting, &to.iter().map(|t| t.to_string()).collect::<Vec<_>>()).unwrap();
        // Nobody has tested it, and its owner has not accepted it.
        assert!(matches!(ask("1532-0001", "dpi", &["800"]), Ok((Applied::Failed(e), _)) if e.contains("tested")));
        s.alter(|c| { c.ui.seen.insert("untested 1532-0001 Ratón \"X\"".into()); Ok(()) }).unwrap();
        assert_eq!(ask("1532-0001", "dpi", &["800"]), Ok((Applied::Done, "DPI: 800".into())));
        assert_eq!(ask("ratón \"x\"", "dpi", &["-50"]), Ok((Applied::Done, "DPI: 750".into())));
        for (device, setting, to, why) in [("x", "dpi", "1", "Ratón"), ("1532-0001", "x", "1", "dpi, ripple"), ("1532-0001", "dpi", "99999", "not a value"), ("1532-0001", "ripple", "+1", "not a value")] {
            assert!(ask(device, setting, &[to]).is_err_and(|e| e.contains(why)), "{device} {setting}");
        }
        assert!(ask("1532-0001", "dpi", &[]).is_err());
        assert_eq!(s.views()["1532-0001"].settings[0].value, json!(750));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_is_typed() {
        let read = |s: &Setting, words: &[&str]| typed(s, &words.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        let gain = range(-6.0, 6.0, 0.5);
        assert_eq!([read(&gain, &["+1"]), read(&gain, &["-0.5"]), read(&gain, &["=-3"]), read(&gain, &["0", "1.5"])], [Ok(How::Add(1.0)), Ok(How::Add(-0.5)), Ok(How::Next(vec![json!(-3)])), Ok(How::Next(vec![json!(0), json!(1.5)]))]);
        let on = setting(Kind::Toggle);
        assert_eq!([read(&on, &["on"]), read(&on, &["next"])], [Ok(How::Next(vec![json!(true)])), Ok(How::Next(vec![json!(false), json!(true)]))]);
        let rate = setting(Kind::Choice { options: vec![opt(3, "1000 Hz"), opt(6, "8000 Hz"), opt("auto", "Automatic")] });
        assert_eq!([read(&rate, &["6", "1000 hz"]), read(&rate, &["auto"]), read(&rate, &["previous"])], [Ok(How::Next(vec![json!(6), json!(3)])), Ok(How::Next(vec![json!("auto")])), Ok(How::Next(vec![json!("auto"), json!(6), json!(3)]))]);
        for (s, words) in [(&gain, "7"), (&gain, "+"), (&gain, "+0"), (&gain, "-inf"), (&gain, "NaN"), (&gain, "next"), (&on, "1"), (&rate, "9"), (&rate, "+1")] {
            assert!(read(s, &[words]).is_err(), "{words}");
        }
    }
}
