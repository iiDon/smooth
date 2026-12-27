//! The settings of Windows, in the clothes of ours. What can be changed from here is changed at once;
//! the last page leads to those only Windows can show.
use super::quick::mode_name;
use super::settings::{frame, list, Entry, List};
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_platform::power::Mode;

fn page(p: Sys) -> (char, &'static str) {
    match p {
        Sys::Display => (g::SCREEN, tr("Display")),
        Sys::Sound => (g::SPEAKER, tr("Sound")),
        Sys::Network => (g::NETWORK, tr("Network")),
        Sys::Power => (g::POWER, tr("Power")),
        Sys::Windows => (g::APPS, "Windows"),
    }
}

pub fn draw(ui: &mut Ui, p: Sys) {
    let nav = Sys::ALL.map(|x| {
        let (glyph, name) = page(x);
        Entry { what: What::System(x), glyph, name, on: x == p, dot: false }
    });
    frame(ui, tr("Windows settings"), &nav, &|l| rows(l, p));
}
pub fn body(ui: &mut Ui, p: Sys) {
    list(ui, &|l| rows(l, p));
}

fn link(l: &mut List, title: &str, url: &str) {
    l.button(title, "", tr("Open"), Act::Url(url.into()));
}

fn rows(l: &mut List, p: Sys) {
    let st = l.ui.st;
    match p {
        Sys::Display => {
            l.section(tr("Brightness"));
            for (i, s) in st.screens.iter().enumerate() {
                let name = if st.screens.len() > 1 { format!("{} {}", tr("Display"), i + 1) } else { tr("Display").into() };
                l.slider(&name, "", s.level, Slide::Brightness(s.monitor));
            }
            if st.screens.is_empty() {
                l.note(tr("Not available"));
            }
            l.section("Windows");
            link(l, tr("Display"), "ms-settings:display");
            link(l, tr("Night light"), "ms-settings:nightlight");
        }
        Sys::Sound => {
            let s = &st.sound;
            l.section(tr("Volume"));
            l.slider(tr("Volume"), "", if s.muted { 0.0 } else { s.volume }, Slide::Volume);
            l.switch(tr("Mute"), "", s.muted, Act::Mute);
            l.section(tr("Play through"));
            for d in &s.devices {
                l.option(&d.name, "", d.id == s.device, Act::Output(d.id.clone()));
            }
            if s.devices.is_empty() {
                l.note(tr("No output"));
            }
            l.section(tr("Apps"));
            for x in &s.sessions {
                let name = if x.exe.is_empty() { tr("System sounds").to_string() } else { st.app_name(&x.exe) };
                l.slider(&name, if x.muted { tr("Muted") } else { "" }, if x.muted { 0.0 } else { x.volume }, Slide::App(x.exe.clone()));
            }
            if s.sessions.is_empty() {
                l.note(tr("Nothing is playing"));
            }
            l.section("Windows");
            link(l, tr("Sound"), "ms-settings:sound");
        }
        Sys::Network => {
            let n = &st.net;
            l.section(tr("Network"));
            l.row(if n.name.is_empty() { tr("Not connected") } else { &n.name }, if n.online { tr("Connected") } else { "" }, 0.0);
            if let Some(on) = n.wifi {
                l.switch("Wi-Fi", "", on, Act::Wifi(!on));
                if on {
                    // All of it happens here: nobody wants to be sent to another panel for a network.
                    if n.blocked {
                        l.button(tr("Windows hides the network list"), tr("Allow location access for desktop apps"), tr("Open settings"), Act::Url("ms-settings:privacy-location".into()));
                    } else if n.networks.is_empty() {
                        l.note(tr("Looking for networks…"));
                    }
                    for w in n.networks.iter().take(12) {
                        let sub = if w.connected {
                            tr("Connected")
                        } else if n.failed.as_deref() == Some(&w.ssid) {
                            tr("Could not connect")
                        } else {
                            ""
                        };
                        let act = if w.connected { Act::Disconnect } else { Act::Connect(w.ssid.clone(), w.secure && !w.known) };
                        l.option(&w.ssid, sub, w.connected, act);
                        if st.wifi_ask.as_deref() == Some(&w.ssid) {
                            l.password();
                        }
                    }
                }
            }
            l.section("Bluetooth");
            match n.bluetooth {
                Some(on) => {
                    l.switch("Bluetooth", "", on, Act::Bluetooth(!on));
                    for d in n.devices.iter().filter(|_| on) {
                        let battery = d.battery.map_or(String::new(), |b| format!(" · {}", smooth_core::i18n::percent(b)));
                        l.row(&d.name, &format!("{}{battery}", if d.connected { tr("Connected") } else { tr("Paired") }), 0.0);
                    }
                }
                None => l.note(tr("Not available")),
            }
            l.section("Windows");
            link(l, tr("Network and internet"), "ms-settings:network");
            link(l, tr("Bluetooth and devices"), "ms-settings:bluetooth");
        }
        Sys::Power => {
            if let Some(m) = st.mode {
                l.section(tr("Mode"));
                let modes = [Mode::Efficiency, Mode::Balanced, Mode::Performance].map(|x| (mode_name(x).to_string(), x == m, Act::Mode(x)));
                l.choose(tr("Mode"), "", &modes);
            }
            l.section(tr("Plan"));
            for x in &st.plans {
                l.option(&x.name, "", x.active, Act::Plan(x.id));
            }
            l.section("Windows");
            l.button(tr("Power"), "", tr("Choose"), Act::Open(What::Menu(Menu::Power)));
            link(l, tr("Power and sleep"), "ms-settings:powersleep");
        }
        Sys::Windows => {
            l.section(tr("Windows settings"));
            for (name, url, _) in crate::search::PAGES {
                link(l, tr(name), url);
            }
        }
    }
}
