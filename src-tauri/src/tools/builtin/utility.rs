//! 实用类内置工具：calculate / unit_convert / timezone_convert

use chrono::{Datelike, FixedOffset, NaiveDateTime, TimeZone, Utc};
use std::str::FromStr;

use crate::i18n::t;
use crate::tools::args;

// ---------- calculate ----------

pub fn calculate(arguments: &str) -> String {
    let Some(expression) = args::string(arguments, "expression") else {
        return t("计算失败：表达式参数为空", "Calculation failed: empty expression").to_string();
    };
    let allowed = "0123456789+-*/(). ";
    if !expression.chars().all(|c| allowed.contains(c)) {
        return t(
            "计算失败：表达式含不支持的字符，仅允许数字与 + - * / ( )",
            "Calculation failed: unsupported characters (only numbers and + - * / ( ))",
        )
        .to_string();
    }
    let mut parser = Parser::new(&expression);
    match parser.parse_expression() {
        Some(v) if parser.at_end() && v.is_finite() => {
            format!("{}：{}", t("计算结果", "Result"), format_number(v))
        }
        _ => t("计算失败：表达式无法解析", "Calculation failed: could not parse expression").to_string(),
    }
}

fn format_number(value: f64) -> String {
    let rounded = (value * 1_000_000.0).round() / 1_000_000.0;
    if rounded == rounded.round() && rounded.abs() < 9.2e18 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

struct Parser {
    chars: Vec<char>,
    index: usize,
}

impl Parser {
    fn new(text: &str) -> Self {
        Self {
            chars: text.chars().filter(|c| !c.is_whitespace()).collect(),
            index: 0,
        }
    }
    fn at_end(&self) -> bool {
        self.index >= self.chars.len()
    }
    fn peek(&self) -> Option<char> {
        self.chars.get(self.index).copied()
    }
    fn advance(&mut self) -> Option<char> {
        let c = self.chars.get(self.index).copied();
        if c.is_some() {
            self.index += 1;
        }
        c
    }

    fn parse_expression(&mut self) -> Option<f64> {
        let mut result = self.parse_term()?;
        while let Some(op) = self.peek() {
            if op != '+' && op != '-' {
                break;
            }
            self.advance();
            let rhs = self.parse_term()?;
            result = if op == '+' { result + rhs } else { result - rhs };
        }
        Some(result)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut result = self.parse_factor()?;
        while let Some(op) = self.peek() {
            if op != '*' && op != '/' {
                break;
            }
            self.advance();
            let rhs = self.parse_factor()?;
            if op == '/' {
                if rhs == 0.0 {
                    return None;
                }
                result /= rhs;
            } else {
                result *= rhs;
            }
        }
        Some(result)
    }

    fn parse_factor(&mut self) -> Option<f64> {
        if let Some(op) = self.peek() {
            if op == '+' || op == '-' {
                self.advance();
                let value = self.parse_factor()?;
                return Some(if op == '-' { -value } else { value });
            }
        }
        if self.peek() == Some('(') {
            self.advance();
            let value = self.parse_expression()?;
            if self.advance() != Some(')') {
                return None;
            }
            return Some(value);
        }
        self.parse_number()
    }

    fn parse_number(&mut self) -> Option<f64> {
        let start = self.index;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '.' {
                self.advance();
            } else {
                break;
            }
        }
        if self.index == start {
            return None;
        }
        self.chars[start..self.index]
            .iter()
            .collect::<String>()
            .parse::<f64>()
            .ok()
    }
}

// ---------- unit_convert ----------

fn length_factors() -> Vec<(&'static str, f64)> {
    vec![
        ("m", 1.0), ("meter", 1.0), ("meters", 1.0),
        ("km", 1000.0), ("kilometer", 1000.0), ("kilometers", 1000.0),
        ("cm", 0.01), ("centimeter", 0.01), ("centimeters", 0.01),
        ("mm", 0.001), ("millimeter", 0.001), ("millimeters", 0.001),
        ("mi", 1609.344), ("mile", 1609.344), ("miles", 1609.344),
        ("yd", 0.9144), ("yard", 0.9144), ("yards", 0.9144),
        ("ft", 0.3048), ("foot", 0.3048), ("feet", 0.3048),
        ("in", 0.0254), ("inch", 0.0254), ("inches", 0.0254),
    ]
}

fn weight_factors() -> Vec<(&'static str, f64)> {
    vec![
        ("g", 1.0), ("gram", 1.0), ("grams", 1.0),
        ("kg", 1000.0), ("kilogram", 1000.0), ("kilograms", 1000.0),
        ("mg", 0.001), ("milligram", 0.001), ("milligrams", 0.001),
        ("t", 1_000_000.0), ("ton", 1_000_000.0), ("tons", 1_000_000.0),
        ("tonne", 1_000_000.0), ("tonnes", 1_000_000.0),
        ("lb", 453.59237), ("lbs", 453.59237), ("pound", 453.59237), ("pounds", 453.59237),
        ("oz", 28.349523125), ("ounce", 28.349523125), ("ounces", 28.349523125),
    ]
}

fn lookup(table: &[(&'static str, f64)], key: &str) -> Option<f64> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

pub async fn unit_convert(arguments: &str) -> String {
    let Some(value) = args::double(arguments, "value") else {
        return t("换算失败：数值参数无效", "Conversion failed: invalid value").to_string();
    };
    let (Some(from_raw), Some(to_raw)) = (args::string(arguments, "from"), args::string(arguments, "to")) else {
        return t("换算失败：缺少单位参数", "Conversion failed: missing unit").to_string();
    };
    let from = from_raw.to_lowercase();
    let to = to_raw.to_lowercase();

    let result = convert_linear(value, &from, &to, &length_factors())
        .or_else(|| convert_linear(value, &from, &to, &weight_factors()))
        .or_else(|| convert_temperature(value, &from, &to));

    if let Some(r) = result {
        return format!(
            "{}：{} {} = {} {}",
            t("换算结果", "Result"),
            format_number(value),
            from_raw,
            format_number(r),
            to_raw
        );
    }

    if is_currency(&from) && is_currency(&to) {
        return convert_currency(value, &from_raw, &to_raw).await;
    }
    format!(
        "{} {} → {}",
        t("换算失败：不支持的单位", "Conversion failed: unsupported units"),
        from_raw,
        to_raw
    )
}

fn convert_linear(value: f64, from: &str, to: &str, table: &[(&'static str, f64)]) -> Option<f64> {
    let f = lookup(table, from)?;
    let t = lookup(table, to)?;
    Some(value * f / t)
}

fn convert_temperature(value: f64, from: &str, to: &str) -> Option<f64> {
    let celsius = match from {
        "c" | "celsius" => value,
        "f" | "fahrenheit" => (value - 32.0) * 5.0 / 9.0,
        "k" | "kelvin" => value - 273.15,
        _ => return None,
    };
    match to {
        "c" | "celsius" => Some(celsius),
        "f" | "fahrenheit" => Some(celsius * 9.0 / 5.0 + 32.0),
        "k" | "kelvin" => Some(celsius + 273.15),
        _ => None,
    }
}

fn is_currency(code: &str) -> bool {
    code.len() == 3
        && code.chars().all(|c| c.is_ascii_alphabetic())
        && lookup(&length_factors(), code).is_none()
        && lookup(&weight_factors(), code).is_none()
}

async fn convert_currency(value: f64, from: &str, to: &str) -> String {
    let base = from.to_uppercase();
    let target = to.to_uppercase();
    let url = format!("https://open.er-api.com/v6/latest/{base}");
    let client = crate::platform::proxy::client_builder().build().unwrap_or_else(|_| reqwest::Client::new());
    let resp = match client.get(&url).timeout(std::time::Duration::from_secs(15)).send().await {
        Ok(r) => r,
        Err(e) => return format!("{}：{}", t("换算失败", "Conversion failed"), e),
    };
    let json: serde_json::Value = match resp.json().await {
        Ok(j) => j,
        Err(e) => return format!("{}：{}", t("换算失败", "Conversion failed"), e),
    };
    if json.get("result").and_then(|v| v.as_str()) != Some("success") {
        return t("汇率接口返回异常", "Exchange rate API returned an error").to_string();
    }
    let Some(rate) = json
        .get("rates")
        .and_then(|r| r.get(&target))
        .and_then(|v| v.as_f64())
    else {
        return format!("{}：{}", t("无法识别的货币代码", "Unrecognized currency code"), target);
    };
    format!(
        "{}：{} = {} （{}）",
        t("换算结果", "Result"),
        format_number(value),
        format_number(value * rate),
        t("汇率可能非实时", "rate may not be live")
    )
}

// ---------- timezone_convert ----------

use chrono_tz::Tz;

enum Zone {
    Iana(Tz),
    Fixed(FixedOffset),
}

pub fn timezone_convert(arguments: &str) -> String {
    let (Some(from_raw), Some(to_raw)) = (args::string(arguments, "fromTZ"), args::string(arguments, "toTZ")) else {
        return t("时区换算失败：缺少时区参数", "Time conversion failed: missing time zone").to_string();
    };
    let Some(from_zone) = parse_zone(&from_raw) else {
        return format!("{} {}", t("时区换算失败：无法识别源时区", "Unrecognized source zone"), from_raw);
    };
    let Some(to_zone) = parse_zone(&to_raw) else {
        return format!("{} {}", t("时区换算失败：无法识别目标时区", "Unrecognized target zone"), to_raw);
    };

    let utc = match args::string(arguments, "time") {
        Some(text) => match local_to_utc(&text, &from_zone) {
            Some(dt) => dt,
            None => {
                return t(
                    "时区换算失败：时间格式应为 yyyy-MM-dd HH:mm",
                    "Time conversion failed: use yyyy-MM-dd HH:mm",
                )
                .to_string()
            }
        },
        None => Utc::now(),
    };

    let from_text = format_in(&utc, &from_zone);
    let to_text = format_in(&utc, &to_zone);
    format!(
        "{}：{}（{}）= {}（{}）",
        t("时区换算", "Time conversion"),
        from_text,
        from_raw,
        to_text,
        to_raw
    )
}

fn parse_zone(raw: &str) -> Option<Zone> {
    let trimmed = raw.trim();
    if let Ok(tz) = Tz::from_str(trimmed) {
        return Some(Zone::Iana(tz));
    }
    let seconds = parse_offset_seconds(trimmed)?;
    FixedOffset::east_opt(seconds).map(Zone::Fixed)
}

fn parse_offset_seconds(raw: &str) -> Option<i32> {
    let upper = raw.to_uppercase();
    let rest = upper.strip_prefix("UTC").or_else(|| upper.strip_prefix("GMT"))?;
    if rest.is_empty() {
        return Some(0);
    }
    let sign = rest.chars().next()?;
    if sign != '+' && sign != '-' {
        return None;
    }
    let body = &rest[1..];
    let parts: Vec<&str> = body.split(':').collect();
    let hour: i32 = parts.first()?.parse().ok()?;
    let minutes: i32 = parts.get(1).and_then(|m| m.parse().ok()).unwrap_or(0);
    let total = hour * 3600 + minutes * 60;
    Some(if sign == '-' { -total } else { total })
}

fn local_to_utc(text: &str, zone: &Zone) -> Option<chrono::DateTime<Utc>> {
    let naive = NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").ok()?;
    match zone {
        Zone::Iana(tz) => tz.from_local_datetime(&naive).single().map(|dt| dt.with_timezone(&Utc)),
        Zone::Fixed(offset) => offset
            .from_local_datetime(&naive)
            .single()
            .map(|dt| dt.with_timezone(&Utc)),
    }
}

fn format_in(utc: &chrono::DateTime<Utc>, zone: &Zone) -> String {
    let (stamp, weekday) = match zone {
        Zone::Iana(tz) => {
            let d = utc.with_timezone(tz);
            (
                d.format("%Y-%m-%d %H:%M").to_string(),
                weekday_cn(d.weekday()),
            )
        }
        Zone::Fixed(offset) => {
            let d = utc.with_timezone(offset);
            (
                d.format("%Y-%m-%d %H:%M").to_string(),
                weekday_cn(d.weekday()),
            )
        }
    };
    format!("{stamp} {weekday}")
}

fn weekday_cn(day: chrono::Weekday) -> &'static str {
    match day {
        chrono::Weekday::Mon => "星期一",
        chrono::Weekday::Tue => "星期二",
        chrono::Weekday::Wed => "星期三",
        chrono::Weekday::Thu => "星期四",
        chrono::Weekday::Fri => "星期五",
        chrono::Weekday::Sat => "星期六",
        chrono::Weekday::Sun => "星期日",
    }
}
