//! The words in a picture, read by what Windows has for that. Nothing leaves the computer.
use crate::image::Pixels;
use windows::core::*;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

fn bitmap(p: &Pixels) -> Result<SoftwareBitmap> {
    let w = DataWriter::new()?;
    w.WriteBytes(&p.bgra)?;
    SoftwareBitmap::CreateCopyFromBuffer(&w.DetachBuffer()?, BitmapPixelFormat::Bgra8, p.w as i32, p.h as i32)
}
/// A line of text and where it is: left, top, right, bottom.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    text: String,
    place: (f32, f32, f32, f32),
}
fn arabic(c: char) -> bool {
    matches!(c, '\u{600}'..='\u{6FF}' | '\u{750}'..='\u{77F}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}
fn letters(s: &str, f: impl Fn(char) -> bool) -> usize {
    s.chars().filter(|c| c.is_alphabetic() && f(*c)).count()
}
/// Whether a line is written from right to left. One letter may be a scratch on the picture.
fn from_the_right(s: &str) -> bool {
    let n = letters(s, arabic);
    n >= 3 && n * 2 >= letters(s, |_| true)
}
/// The words of a line in the order in which they are read. They come in the order in which they stand.
fn order(words: &[String]) -> String {
    let all = words.join(" ");
    if !from_the_right(&all) {
        return all;
    }
    let mut out: Vec<&str> = vec![];
    // English within Arabic keeps its own direction.
    for run in words.chunk_by(|a, b| letters(a, |c| !arabic(c)) > 0 && letters(b, |c| !arabic(c)) > 0).rev() {
        out.extend(run.iter().map(String::as_str));
    }
    out.join(" ")
}
/// Whoever knows Arabic also reads the rest, but not as well. So every line is taken from the one who knows it.
fn merge(others: Vec<Line>, arabic: Vec<Line>) -> Vec<Line> {
    let arabic: Vec<Line> = arabic.into_iter().filter(|l| from_the_right(&l.text)).collect();
    let same = |a: &Line, b: &Line| {
        let (p, q) = (a.place, b.place);
        let mid = (p.1 + p.3) / 2.0;
        (q.1..q.3).contains(&mid) && p.0 < q.2 && q.0 < p.2
    };
    let mut all: Vec<Line> = others.into_iter().filter(|l| !arabic.iter().any(|a| same(l, a))).collect();
    for a in arabic {
        let at = all.iter().position(|l| l.place.1 > (a.place.1 + a.place.3) / 2.0).unwrap_or(all.len());
        all.insert(at, a);
    }
    all
}
fn lines(e: &OcrEngine, b: &SoftwareBitmap) -> Result<Vec<Line>> {
    let mut out = vec![];
    for l in e.RecognizeAsync(b)?.join()?.Lines()? {
        let mut words = vec![];
        let mut place = (f32::MAX, f32::MAX, 0f32, 0f32);
        for w in l.Words()? {
            let r = w.BoundingRect()?;
            place = (place.0.min(r.X), place.1.min(r.Y), place.2.max(r.X + r.Width), place.3.max(r.Y + r.Height));
            words.push((r.X, w.Text()?.to_string()));
        }
        words.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.push(Line { text: order(&words.into_iter().map(|w| w.1).collect::<Vec<_>>()), place });
    }
    Ok(out)
}
/// Every pixel as a square of `k`×`k`, smoothed.
fn grown(p: &Pixels, k: u32) -> Pixels {
    let (w, h) = (p.w * k, p.h * k);
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    let at = |v: u32, n: u32| {
        let f = ((v as f32 + 0.5) / k as f32 - 0.5).clamp(0.0, (n - 1) as f32);
        (f as u32, (f as u32 + 1).min(n - 1), f.fract())
    };
    let get = |x: u32, y: u32, c: usize| p.bgra[((y * p.w + x) * 4) as usize + c] as f32;
    for y in 0..h {
        let (y0, y1, fy) = at(y, p.h);
        for x in 0..w {
            let (x0, x1, fx) = at(x, p.w);
            for c in 0..4 {
                let row = |y| get(x0, y, c) + (get(x1, y, c) - get(x0, y, c)) * fx;
                bgra.push((row(y0) + (row(y1) - row(y0)) * fy).round() as u8);
            }
        }
    }
    Pixels { w, h, bgra }
}
/// Slow; call it on a thread of its own.
pub fn read(p: &Pixels) -> Option<String> {
    // Small writing is read much better when it is larger.
    let size = p.w * p.h;
    let k = if size < 500_000 {
        3
    } else if size < 3_000_000 {
        2
    } else {
        1
    };
    let b = if k > 1 { bitmap(&grown(p, k)) } else { bitmap(p) }.ok()?;
    // The first of each kind that Windows has.
    let (mut others, mut right) = (None, None);
    for l in OcrEngine::AvailableRecognizerLanguages().ok()? {
        let arabic = l.LanguageTag().is_ok_and(|t| t.to_string().starts_with("ar"));
        let to = if arabic { &mut right } else { &mut others };
        if to.is_none() {
            *to = OcrEngine::TryCreateFromLanguage(&l).ok().map(|e| lines(&e, &b).unwrap_or_default());
        }
    }
    let all = match (others, right) {
        (Some(o), Some(r)) => merge(o, r),
        (o, r) => o.or(r).unwrap_or_default(),
    };
    let text = all.into_iter().map(|l| l.text).collect::<Vec<_>>().join("\r\n");
    (!text.trim().is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(text: &str, y: f32) -> Line {
        Line { text: text.into(), place: (0.0, y, 100.0, y + 10.0) }
    }
    #[test]
    fn words_come_in_the_order_they_are_read() {
        let read = |s: &str| order(&s.split(' ').map(String::from).collect::<Vec<_>>());
        assert_eq!(read("Access is denied"), "Access is denied");
        assert_eq!(read("2026 البرنامج في بك مرحبا"), "مرحبا بك في البرنامج 2026");
        assert_eq!(read("اليوم Windows Update تحديث ثبت"), "ثبت تحديث Windows Update اليوم");
    }
    #[test]
    fn every_line_is_from_who_knows_it() {
        let others = vec![line("Liu", 0.0), line("Error 5: no", 20.0), line("Copied", 60.0)];
        let right = vec![line("مرحبا بك", 1.0), line("Error :5 no", 20.0), line("ه", 61.0), line("شكرا لكم", 40.0)];
        let all: Vec<String> = merge(others, right).into_iter().map(|l| l.text).collect();
        assert_eq!(all, ["مرحبا بك", "Error 5: no", "شكرا لكم", "Copied"]);
    }
    #[test]
    #[ignore = "looks at pictures: SMOOTH_WORDS=path;path"]
    fn reads() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        for path in std::env::var("SMOOTH_WORDS").unwrap().split(';') {
            let p = crate::image::load(path, 0).unwrap();
            println!("## {path}\n{}", read(&p).unwrap_or_default());
        }
    }
}
