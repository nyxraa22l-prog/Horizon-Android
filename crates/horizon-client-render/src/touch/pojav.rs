//! Reads a Zalith / Pojav launcher control layout (`mControlDataList`) and turns its buttons into
//! GoyControl custom buttons. Positions are written as small formulas (`${right} - ${width}`);
//! they are worked out against a 800 x 360 dp screen and stored as fractions of the surface.
use super::{CustomButton, Placement};
use serde_json::Value;

const REF_W: f32 = 800.0;
const REF_H: f32 = 360.0;

/// Whether the JSON is a Zalith / Pojav layout.
pub fn is_pojav(value: &Value) -> bool {
    value.get("mControlDataList").is_some_and(Value::is_array)
}

fn number(item: &Value, key: &str, fallback: f32) -> f32 {
    item.get(key)
        .and_then(Value::as_f64)
        .map_or(fallback, |v| v as f32)
}

fn flag(item: &Value, key: &str, fallback: bool) -> bool {
    item.get(key).and_then(Value::as_bool).unwrap_or(fallback)
}

fn substitute(expression: &str, vars: &[(&str, f32)]) -> String {
    let mut out = expression
        .replace("${right}", "(${screen_width} - ${width})")
        .replace("${bottom}", "(${screen_height} - ${height})")
        .replace("${left}", "0")
        .replace("${top}", "0");
    for (name, value) in vars {
        out = out.replace(&format!("${{{name}}}"), &format!("({value})"));
    }
    out
}

fn evaluate(text: &str) -> Option<f32> {
    let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut pos = 0;
    let value = sum(&chars, &mut pos)?;
    if pos == chars.len() && value.is_finite() {
        Some(value)
    } else {
        None
    }
}

fn sum(chars: &[char], pos: &mut usize) -> Option<f32> {
    let mut value = product(chars, pos)?;
    while *pos < chars.len() {
        match chars[*pos] {
            '+' => {
                *pos += 1;
                value += product(chars, pos)?;
            }
            '-' => {
                *pos += 1;
                value -= product(chars, pos)?;
            }
            _ => break,
        }
    }
    Some(value)
}

fn product(chars: &[char], pos: &mut usize) -> Option<f32> {
    let mut value = atom(chars, pos)?;
    while *pos < chars.len() {
        match chars[*pos] {
            '*' => {
                *pos += 1;
                value *= atom(chars, pos)?;
            }
            '/' => {
                *pos += 1;
                let divisor = atom(chars, pos)?;
                value /= if divisor == 0.0 { 1.0 } else { divisor };
            }
            _ => break,
        }
    }
    Some(value)
}

fn atom(chars: &[char], pos: &mut usize) -> Option<f32> {
    let first = *chars.get(*pos)?;
    match first {
        '(' => {
            *pos += 1;
            let value = sum(chars, pos)?;
            if chars.get(*pos) == Some(&')') {
                *pos += 1;
                Some(value)
            } else {
                None
            }
        }
        '-' => {
            *pos += 1;
            Some(-atom(chars, pos)?)
        }
        '+' => {
            *pos += 1;
            atom(chars, pos)
        }
        _ => {
            let start = *pos;
            while *pos < chars.len() && (chars[*pos].is_ascii_digit() || chars[*pos] == '.') {
                *pos += 1;
            }
            chars[start..*pos].iter().collect::<String>().parse().ok()
        }
    }
}

/// The token a GLFW key code (or one of Pojav's special negative codes) stands for.
fn token(code: i64) -> Option<String> {
    let name: String = match code {
        32 => "space".into(),
        39 => "apostrophe".into(),
        44 => "comma".into(),
        45 => "minus".into(),
        46 => "period".into(),
        47 => "slash".into(),
        48..=57 => ((b'0' + (code - 48) as u8) as char).to_string(),
        59 => "semicolon".into(),
        61 => "equal".into(),
        65..=90 => ((b'a' + (code - 65) as u8) as char).to_string(),
        91 => "left.bracket".into(),
        92 => "backslash".into(),
        93 => "right.bracket".into(),
        96 => "grave.accent".into(),
        256 => "escape".into(),
        257 => "enter".into(),
        258 => "tab".into(),
        259 => "backspace".into(),
        260 => "insert".into(),
        261 => "delete".into(),
        262 => "right".into(),
        263 => "left".into(),
        264 => "down".into(),
        265 => "up".into(),
        266 => "page.up".into(),
        267 => "page.down".into(),
        268 => "home".into(),
        269 => "end".into(),
        280 => "caps.lock".into(),
        290..=301 => format!("f{}", code - 289),
        340 => "left.shift".into(),
        341 => "left.control".into(),
        342 => "left.alt".into(),
        344 => "right.shift".into(),
        345 => "right.control".into(),
        346 => "right.alt".into(),
        -3 => return Some("key.mouse.left".into()),
        -4 => return Some("key.mouse.right".into()),
        -5 => return Some("key.mouse.middle".into()),
        -6 => return Some("mouse.scroll.up".into()),
        -7 => return Some("mouse.scroll.down".into()),
        -8 => "escape".into(),
        _ => return None,
    };
    let full = format!("key.keyboard.{name}");
    CustomButton::valid_token(&full).then_some(full)
}

fn position(item: &Value, formula: &str, plain: &str, vars: &[(&str, f32)]) -> f32 {
    item.get(formula)
        .and_then(Value::as_str)
        .and_then(|text| evaluate(&substitute(text, vars)))
        .unwrap_or_else(|| number(item, plain, 0.0))
}

/// Every button of the layout that has at least one key this launcher knows.
pub fn buttons(value: &Value) -> Vec<CustomButton> {
    let Some(list) = value.get("mControlDataList").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in list.iter().take(64) {
        let width = number(item, "width", 50.0).clamp(10.0, 400.0);
        let height = number(item, "height", 50.0).clamp(10.0, 400.0);
        let vars = [
            ("screen_width", REF_W),
            ("screen_height", REF_H),
            ("width", width),
            ("height", height),
            ("margin", 2.0),
            ("preferred_scale", 1.0),
        ];
        let x = position(item, "dynamicX", "x", &vars);
        let y = position(item, "dynamicY", "y", &vars);
        let tokens: Vec<String> = item
            .get("keycodes")
            .and_then(Value::as_array)
            .map(|codes| {
                codes
                    .iter()
                    .filter_map(Value::as_i64)
                    .filter_map(token)
                    .take(4)
                    .collect()
            })
            .unwrap_or_default();
        if tokens.is_empty() {
            continue;
        }
        let name = item.get("name").and_then(Value::as_str).unwrap_or("");
        let mut place = Placement::new(
            ((x + width * 0.5) / REF_W).clamp(0.02, 0.98),
            ((y + height * 0.5) / REF_H).clamp(0.02, 0.98),
            (height / REF_H).clamp(0.05, 0.5),
        );
        place.width_ratio = (width / height).clamp(0.4, 4.0);
        place.opacity = number(item, "opacity", 0.8).clamp(0.1, 1.0);
        place.toggleable = flag(item, "isToggle", false);
        place.swipeable = flag(item, "isSwipeable", false);
        place.passthrough = flag(item, "passThruEnabled", false);
        place.use_goy_style = true;
        place.shape = if number(item, "cornerRadius", 0.0) >= 40.0 { 2 } else { 0 };
        place.visible_in_game = flag(item, "displayInGame", true);
        place.visible_in_menu = flag(item, "displayInMenu", true);
        let mut slots = tokens.into_iter();
        out.push(CustomButton {
            key: slots.next().unwrap_or_default(),
            second_key: slots.next().unwrap_or_default(),
            third_key: slots.next().unwrap_or_default(),
            fourth_key: slots.next().unwrap_or_default(),
            custom_label: name.chars().take(12).collect(),
            always_visible: place.visible_in_menu,
            layouts: [place; 3],
        });
    }
    out
}
