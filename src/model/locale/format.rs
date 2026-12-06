use serde_json::Value;
use std::fmt::Write;

pub(super) fn interpolate(template: &str, values: &[Value]) -> String {
    let mut output = String::with_capacity(template.len());
    let mut values = values.iter().peekable();
    let mut chars = template.chars().peekable();
    while let Some(character) = chars.next() {
        if character != '%' {
            output.push(character);
            continue;
        }
        match chars.peek() {
            Some('%') => {
                chars.next();
                output.push('%');
            }
            Some('s' | 'v' | 'd' | 'i' | 'f' | 'j') if values.peek().is_some() => {
                let specifier = chars.next().expect("recognized format");
                let value = values.next().expect("format argument");
                if specifier == 'j' {
                    let _ = write!(output, "{value}");
                } else if matches!(specifier, 'd' | 'i' | 'f') {
                    append_number(&mut output, value, specifier);
                } else {
                    append_text(&mut output, value);
                }
            }
            _ => output.push('%'),
        }
    }
    for value in values {
        output.push(' ');
        append_text(&mut output, value);
    }
    output
}

fn append_text(output: &mut String, value: &Value) {
    if let Some(text) = value.as_str() {
        output.push_str(text);
    } else {
        let _ = write!(output, "{value}");
    }
}

fn append_number(output: &mut String, value: &Value, specifier: char) {
    if let Value::Number(integer) = value
        && (integer.is_i64() || integer.is_u64())
    {
        let _ = write!(output, "{integer}");
        return;
    }
    let number = value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse::<f64>().ok());
    if let Some(number) = number {
        let number = if specifier == 'i' {
            number.trunc()
        } else {
            number
        };
        let _ = write!(output, "{number}");
    } else {
        output.push_str("NaN");
    }
}
