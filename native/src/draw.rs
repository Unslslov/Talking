//! Shapes that Talking draws over a window to point something out.
use super::*;
use windows::Win32::Foundation::{POINT, RECT};
pub const COLORS: [&str; 4] = ["violet", "red", "green", "yellow"];
const MOST: usize = 12;
const DOTS: usize = 60;
#[derive(Debug, PartialEq)]
pub struct Shape {
    pub kind: &'static str,
    /// Pixels of the screen. A box and a circle have two opposite corners.
    pub points: Vec<(i32, i32)>,
    pub label: String,
    pub color: &'static str,
}
/// The last picture: its place on the screen and its size.
pub struct Shot {
    pub rect: RECT,
    pub w: i32,
    pub h: i32,
}
/// What the shapes refer to: the elements by id and the last picture.
pub struct View<'a> {
    pub item: &'a dyn Fn(&V) -> Result<RECT>,
    pub shot: &'a dyn Fn() -> Result<Shot>,
}
impl View<'_> {
    fn pixel(&self, x: &V, y: &V) -> Result<POINT> {
        let shot = (self.shot)()?;
        let whole = |v: &V| v.as_i64().or_else(|| v.as_f64().map(|v| v.round() as i64));
        let (x, y) = (whole(x).context("x")?, whole(y).context("y")?);
        ensure!(
            (0..=shot.w as i64).contains(&x) && (0..=shot.h as i64).contains(&y),
            "Точка вне снимка"
        );
        let r = shot.rect;
        Ok(POINT {
            x: r.left + x as i32 * (r.right - r.left) / shot.w,
            y: r.top + y as i32 * (r.bottom - r.top) / shot.h,
        })
    }
    /// An element or a point. A point has no size.
    fn place(&self, v: &V) -> Result<RECT> {
        if !v["id"].is_null() {
            return (self.item)(v);
        }
        let p = self.pixel(&v["x"], &v["y"])?;
        Ok(RECT {
            left: p.x,
            top: p.y,
            right: p.x,
            bottom: p.y,
        })
    }
}
fn center(r: &RECT) -> (i32, i32) {
    ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
}
/// Where a line from the middle of the element leaves it. The line then does
/// not cover the name of a button.
fn edge(r: &RECT, to: (i32, i32)) -> (i32, i32) {
    let (x, y) = center(r);
    let (dx, dy) = ((to.0 - x) as f64, (to.1 - y) as f64);
    if r.left == r.right && r.top == r.bottom {
        return (x, y);
    }
    let reach = |half: i32, d: f64| {
        if d == 0. {
            f64::MAX
        } else {
            (half + 5) as f64 / d.abs()
        }
    };
    let k = reach((r.right - r.left) / 2, dx)
        .min(reach((r.bottom - r.top) / 2, dy))
        .min(1.);
    (x + (dx * k) as i32, y + (dy * k) as i32)
}
fn shape(m: &V, view: &View) -> Result<Shape> {
    let label: String = s(m, "label").trim().chars().take(120).collect();
    let color = COLORS
        .into_iter()
        .find(|c| m["color"] == *c)
        .unwrap_or(COLORS[0]);
    let kind = match m.get("kind") {
        None | Some(V::Null) => "box",
        Some(k) => ["box", "circle", "arrow", "line", "text", "path"]
            .into_iter()
            .find(|v| k == v)
            .context("Неизвестная фигура")?,
    };
    let points = match kind {
        "box" | "circle" => {
            let r = if m["id"].is_null() && !(m["w"].is_null() && m["h"].is_null()) {
                let a = view.pixel(&m["x"], &m["y"])?;
                let far = |k: &str, size: &str| -> Result<V> {
                    let size = m[size].as_f64().with_context(|| size.to_owned())?;
                    ensure!(size > 0., "Точка вне снимка");
                    Ok(json!(m[k].as_f64().unwrap_or(0.) + size))
                };
                let b = view.pixel(&far("x", "w")?, &far("y", "h")?)?;
                RECT {
                    left: a.x,
                    top: a.y,
                    right: b.x,
                    bottom: b.y,
                }
            } else {
                let mut r = view.place(m)?;
                if r.left == r.right && r.top == r.bottom {
                    // Only a point is known, so its surroundings are outlined.
                    r = RECT {
                        left: r.left - 18,
                        top: r.top - 18,
                        right: r.right + 18,
                        bottom: r.bottom + 18,
                    }
                }
                r
            };
            vec![(r.left, r.top), (r.right, r.bottom)]
        }
        "arrow" | "line" => {
            let (a, b) = (view.place(&m["from"])?, view.place(&m["to"])?);
            ensure!(center(&a) != center(&b), "Начало и конец линии совпадают");
            vec![edge(&a, center(&b)), edge(&b, center(&a))]
        }
        "text" => {
            ensure!(!label.is_empty(), "Для text нужен label");
            let p = view.pixel(&m["x"], &m["y"])?;
            vec![(p.x, p.y)]
        }
        _ => {
            let list = m["points"].as_array().context("points")?;
            ensure!(
                (2..=DOTS).contains(&list.len()),
                "В path от 2 до {DOTS} точек"
            );
            list.iter()
                .map(|p| {
                    let p = if p.is_array() {
                        view.pixel(&p[0], &p[1])?
                    } else {
                        view.pixel(&p["x"], &p["y"])?
                    };
                    Ok((p.x, p.y))
                })
                .collect::<Result<_>>()?
        }
    };
    Ok(Shape {
        kind,
        points,
        label,
        color,
    })
}
/// Reads the marks of a show step. One wrong mark refuses the whole drawing, so
/// the user never sees a part that points at the wrong place.
pub fn shapes(a: &V, view: &View) -> Result<Vec<Shape>> {
    let marks = a["marks"].as_array().context("marks")?;
    ensure!(!marks.is_empty(), "Нет меток");
    ensure!(marks.len() <= MOST, "До {MOST} фигур за один show");
    marks.iter().map(|m| shape(m, view)).collect()
}
/// Whether the user asks to wipe the drawing. It needs no model.
pub fn wipe(text: &str) -> bool {
    let text = text.to_lowercase().replace('ё', "е");
    let words: Vec<_> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !matches!(*w, "" | "пожалуйста" | "please" | "the" | "this" | "that"))
        .collect();
    let [verb, rest @ ..] = words.as_slice() else {
        return false;
    };
    matches!(
        *verb,
        "убери" | "сотри" | "очисти" | "скрой" | "erase" | "clear" | "remove" | "hide"
    ) && rest.iter().all(|w| {
        matches!(
            *w,
            "это"
                | "все"
                | "его"
                | "их"
                | "рисунок"
                | "рисунки"
                | "рисование"
                | "стрелку"
                | "стрелки"
                | "подсказку"
                | "подсказки"
                | "метку"
                | "метки"
                | "с"
                | "экрана"
                | "it"
                | "all"
                | "drawing"
                | "drawings"
                | "arrow"
                | "arrows"
                | "hint"
                | "hints"
                | "marks"
                | "from"
                | "screen"
        )
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    /// The window stands at 100, 200 and is shown to the model at half size.
    fn read(marks: V) -> Result<Vec<Shape>> {
        let item = |v: &V| -> Result<RECT> {
            ensure!(v["id"] == 7 || v["id"] == 8, "Устаревший ID");
            let x = if v["id"] == 7 { 200 } else { 600 };
            Ok(RECT {
                left: x,
                top: 300,
                right: x + 100,
                bottom: 340,
            })
        };
        let shot = || {
            Ok(Shot {
                rect: RECT {
                    left: 100,
                    top: 200,
                    right: 1100,
                    bottom: 1000,
                },
                w: 500,
                h: 400,
            })
        };
        shapes(
            &json!({"action":"show","marks":marks}),
            &View {
                item: &item,
                shot: &shot,
            },
        )
    }
    fn one(mark: V) -> Result<Shape> {
        Ok(read(json!([mark]))?.remove(0))
    }
    #[test]
    fn old_format() {
        // Without kind a mark is a box, by an element or around a point.
        let a = one(json!({"id":7,"label":"Меню"})).unwrap();
        assert_eq!(
            (a.kind, a.label.as_str(), a.color),
            ("box", "Меню", "violet")
        );
        assert_eq!(a.points, [(200, 300), (300, 340)]);
        let a = one(json!({"x":50,"y":10,"label":"a"})).unwrap();
        assert_eq!(a.points, [(182, 202), (218, 238)]);
    }
    #[test]
    fn kinds() {
        for kind in ["box", "circle"] {
            let a = one(json!({"kind":kind,"x":50,"y":10,"w":100,"h":20,"color":"red"})).unwrap();
            assert_eq!((a.kind, a.color, a.label.as_str()), (kind, "red", ""));
            assert_eq!(a.points, [(200, 220), (400, 260)]);
            assert_eq!(
                one(json!({"kind":kind,"id":7})).unwrap().points[0],
                (200, 300)
            );
        }
        for kind in ["arrow", "line"] {
            let a = one(json!({"kind":kind,"from":{"x":0,"y":0},"to":{"x":500,"y":400}})).unwrap();
            assert_eq!((a.kind, a.points), (kind, vec![(100, 200), (1100, 1000)]));
            // Between two buttons the line touches their edges.
            let a = one(json!({"kind":kind,"from":{"id":7},"to":{"id":8}})).unwrap();
            assert_eq!(a.points, [(305, 320), (595, 320)]);
            let a = one(json!({"kind":kind,"from":{"x":75,"y":300},"to":{"id":7}})).unwrap();
            assert_eq!(a.points, [(250, 800), (250, 345)]);
        }
        let a = one(json!({"kind":"text","x":1,"y":2,"label":"Привет"})).unwrap();
        assert_eq!((a.kind, a.points), ("text", vec![(102, 204)]));
        let a = one(json!({"kind":"path","points":[[0,0],{"x":10,"y":20},[500,400]]})).unwrap();
        assert_eq!(a.points, [(100, 200), (120, 240), (1100, 1000)]);
        let line = |n: usize| json!({"kind":"path","points":vec![[1, 1]; n]});
        assert!(one(line(60)).is_ok() && one(line(61)).is_err() && one(line(1)).is_err());
        assert_eq!(read(json!(vec![json!({"id":7}); 12])).unwrap().len(), 12);
    }
    #[test]
    fn wrong() {
        for bad in [
            json!({"x":501,"y":0}),
            json!({"x":-1,"y":0}),
            json!({"x":10}),
            json!({"id":9}),
            json!({"kind":"box","x":450,"y":0,"w":100,"h":10}),
            json!({"kind":"box","x":0,"y":0,"w":0,"h":10}),
            json!({"kind":"box","x":0,"y":0,"w":10}),
            json!({"kind":"star","x":0,"y":0}),
            json!({"kind":"arrow","from":{"id":7}}),
            json!({"kind":"arrow","from":{"id":7},"to":{"id":7}}),
            json!({"kind":"line","from":{"x":0,"y":0},"to":{"x":0,"y":900}}),
            json!({"kind":"text","x":1,"y":1}),
            json!({"kind":"path","points":[[0, 0], [0, 401]]}),
            json!({"kind":"path"}),
        ] {
            assert!(one(bad.clone()).is_err(), "{bad}");
            // A good neighbour does not save the drawing.
            assert!(read(json!([{"id":7}, bad])).is_err());
        }
        assert!(read(json!([])).is_err());
        assert!(read(json!(vec![json!({"id":7}); 13])).is_err());
    }
    #[test]
    fn wiping() {
        for yes in [
            "Убери",
            "убери.",
            "Убери рисунок с экрана",
            "сотри это",
            "Clear the drawing",
        ] {
            assert!(wipe(yes), "{yes}")
        }
        for no in [
            "убери файл с рабочего стола",
            "",
            "покажи рисунок",
            "clear history",
        ] {
            assert!(!wipe(no), "{no}")
        }
    }
}
