//! 三种坐标换算的核心逻辑（与 Python 版逐行对齐，包含同样的解析与取整规则）

/// 解析错误：带出错行号，用于复用原版提示文案
#[derive(Debug, PartialEq)]
pub struct ParseError {
    pub line: usize,
    pub kind: ParseErrorKind,
}

#[derive(Debug, PartialEq)]
pub enum ParseErrorKind {
    /// 整段文本里没有任何同时含 X= 与 Y= 的行
    NoPoints,
}

/// 解析结果：有效点 + 被忽略的行数（标题行、节点号、说明文字等）
#[derive(Debug, PartialEq)]
pub struct Parsed {
    pub points: Vec<(f64, f64)>,
    pub skipped: usize,
}

/// 换算结果：输出行 + 被忽略的行数
#[derive(Debug, PartialEq)]
pub struct Converted {
    pub lines: Vec<String>,
    pub skipped: usize,
}

/// 按 Python 语义取整：round() 采用「银行家舍入」（.5 向偶数靠拢）
pub fn py_round(x: f64) -> f64 {
    let truncated = x.trunc();
    let frac = (x - truncated).abs();
    if (frac - 0.5).abs() < 1e-9 {
        if truncated % 2.0 == 0.0 {
            truncated
        } else {
            truncated + x.signum()
        }
    } else {
        x.round()
    }
}

/// 数字输出：整数不带小数点，小数保留（与 Python f-string 表现一致）
pub fn fmt_num(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    format!("{}", value)
}

/// 在行内查找 `X= 12.34` 这类数值，等价于原版正则 `X=\s*([+-]?\d+\.?\d*)`，
/// 但更宽松：先剔除整行中的所有空白（半角空格、制表符、全角空格），
/// 因此 `X=1`、`X = 1`、`X   =   -18`、`X　=　1` 都能识别。
pub fn axis_value(line: &str, axis: char) -> Option<f64> {
    let chars: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    let mut i = 0usize;
    while i + 1 < chars.len() {
        if chars[i] == axis && chars[i + 1] == '=' {
            let mut j = i + 2;
            if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                j += 1;
            }
            let digits_start = j;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            if j == digits_start {
                // 没有整数部分（如 `X=abc`），继续向后找下一个 `X=`
                i += 2;
                continue;
            }
            if j < chars.len() && chars[j] == '.' {
                j += 1;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
            }
            let lit: String = chars[i + 2..j].iter().collect();
            if let Ok(v) = lit.parse::<f64>() {
                return Some(v);
            }
        }
        i += 1;
    }
    None
}
/// 逐行解析端点坐标：只保留同时含 `X=` 与 `Y=` 的行，
/// 其他任意内容（表头、节点号、分隔线、说明文字）一律忽略并计数。
pub fn parse_points(raw: &str) -> Result<Parsed, ParseError> {
    let mut points = Vec::new();
    let mut skipped = 0usize;
    for line in raw.split('\n') {
        let line = line.trim();
        if line.is_empty() {
            continue; // 空行不算「被忽略的行」
        }
        match (axis_value(line, 'X'), axis_value(line, 'Y')) {
            (Some(x), Some(y)) => points.push((x, y)),
            _ => skipped += 1,
        }
    }
    if points.is_empty() {
        return Err(ParseError {
            line: 0,
            kind: ParseErrorKind::NoPoints,
        });
    }
    Ok(Parsed { points, skipped })
}

pub fn convert_waterline(raw: &str, offset_x: f64, offset_y: f64, custom_z: &str) -> Result<Converted, ParseError> {
    let Parsed { points, skipped } = parse_points(raw)?;
    Ok(Converted {
        skipped,
        lines: points
        .into_iter()
        .map(|(x, y)| {
            let new_x = py_round(x + offset_x);
            let new_y = py_round(y + offset_y);
            format!("[{} {} {}]", fmt_num(new_x), fmt_num(new_y), custom_z)
        })
        .collect(),
    })
}

/// 横剖面：固定 X（整数），Y 取负，点序反转
/// 横剖面换算。`abs_y` 为真时输出 Y 取绝对值——船体建模通常先建左舷，
/// 而 PATRAN 里的半宽值带符号，取绝对值后统一成正向坐标更方便镜像。
pub fn convert_cross(
    raw: &str,
    input_x: i64,
    offset_y: f64,
    offset_z: f64,
    abs_y: bool,
) -> Result<Converted, ParseError> {
    let mut parsed = parse_points(raw)?;
    parsed.points.reverse();
    Ok(Converted {
        skipped: parsed.skipped,
        lines: parsed
        .points
        .into_iter()
        .map(|(x, y)| {
            let mut new_y = -py_round(x + offset_y);
            if abs_y {
                new_y = new_y.abs();
            }
            let new_z = py_round(y + offset_z);
            format!("[{} {} {}]", input_x, fmt_num(new_y), fmt_num(new_z))
        })
        .collect(),
    })
}

/// 纵剖面：固定 Y，X/Z 平移
pub fn convert_longitudinal(raw: &str, offset_x: f64, offset_z: f64, custom_y: &str) -> Result<Converted, ParseError> {
    let Parsed { points, skipped } = parse_points(raw)?;
    Ok(Converted {
        skipped,
        lines: points
        .into_iter()
        .map(|(x, y)| {
            let new_x = py_round(x + offset_x);
            let new_z = py_round(y + offset_z);
            format!("[{} {} {}]", fmt_num(new_x), custom_y, fmt_num(new_z))
        })
        .collect(),
    })
}

/// 数值输入解析（等价于 Python float() 的常规输入）
pub fn parse_f64(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok()
}

/// 整数输入解析（等价于 Python int()：不接受 "5.5"）
pub fn parse_int(text: &str) -> Option<i64> {
    text.trim().parse::<i64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waterline_matches_python() {
        let raw = "X= 1200.5 Y= -32.4\nX= 1240.0 Y= -30.1";
        let out = convert_waterline(raw, 0.0, 0.0, "1800").unwrap().lines;
        assert_eq!(out, vec!["[1200 -32 1800]", "[1240 -30 1800]"]);
    }

    #[test]
    fn waterline_with_offsets() {
        let raw = "X= 100.4 Y= 20.6";
        let out = convert_waterline(raw, -0.5, 3.0, "ZTOP").unwrap().lines;
        assert_eq!(out, vec!["[100 24 ZTOP]"]);
    }

    #[test]
    fn cross_reverses_and_negates() {
        let raw = "X= 12.5 Y= 3400.0\nX= 18.0 Y= 3720.5";
        let out = convert_cross(raw, 5, 0.0, 0.0, false).unwrap().lines;
        assert_eq!(out, vec!["[5 -18 3720]", "[5 -12 3400]"]);
    }

    #[test]
    fn cross_takes_absolute_y_when_requested() {
        // 半宽参数带符号时，取绝对值后可统一成左舷正向坐标
        let raw = "X= 10 Y= 100\nX= -12.5 Y= 200";
        let plain = convert_cross(raw, 3000, 0.0, 0.0, false).unwrap();
        // 12.5 走银行家舍入得到 12，-12.5 → -12
        assert_eq!(plain.lines, vec!["[3000 12 200]", "[3000 -10 100]"]);
        let abs = convert_cross(raw, 3000, 0.0, 0.0, true).unwrap();
        assert_eq!(abs.lines, vec!["[3000 12 200]", "[3000 10 100]"]);
    }

    #[test]
    fn longitudinal_keeps_custom_y() {
        let raw = "X= 3200.0 Y= 5.5\nX= 3460.0 Y= 6.2";
        let out = convert_longitudinal(raw, 0.0, 0.0, "3").unwrap().lines;
        assert_eq!(out, vec!["[3200 3 6]", "[3460 3 6]"]);
    }

    #[test]
    fn bank_rounding_matches_python() {
        assert_eq!(py_round(0.5), 0.0);
        assert_eq!(py_round(1.5), 2.0);
        assert_eq!(py_round(2.5), 2.0);
        assert_eq!(py_round(-0.5), 0.0);
        assert_eq!(py_round(-1.5), -2.0);
        assert_eq!(py_round(-2.5), -2.0);
        assert_eq!(py_round(-32.4), -32.0);
    }

    #[test]
    fn axis_value_ignores_all_whitespace() {
        // 用户实际遇到：`X = 0000` 这类写法必须能识别
        assert_eq!(axis_value("X = 0000", 'X'), Some(0.0));
        assert_eq!(axis_value("X = 0000  Y = -32", 'Y'), Some(-32.0));
        assert_eq!(axis_value("X  =   1200.5", 'X'), Some(1200.5));
        assert_eq!(axis_value("X\t=\t-18", 'X'), Some(-18.0));
        assert_eq!(axis_value("X　=　88", 'X'), Some(88.0)); // 全角空格
        assert_eq!(axis_value("X = 1 2 3 4", 'X'), Some(1234.0)); // 数字中间空格也忽略
        assert_eq!(axis_value("X= 0", 'X'), Some(0.0));
        assert_eq!(axis_value("Z = 5 Y = 6", 'X'), None);
    }

    #[test]
    fn axis_value_allows_space_before_equals() {
        assert_eq!(axis_value("X = 0000", 'X'), Some(0.0));
        assert_eq!(axis_value("X  =  1200.5 Y= -32.4", 'X'), Some(1200.5));
        assert_eq!(axis_value("X\t= -18", 'X'), Some(-18.0));
        assert_eq!(axis_value("Y = -23.4", 'Y'), Some(-23.4));
        let pts = parse_points("X = 1200 Y = -32.4\nX= 1240.0 Y= -30.1").unwrap().points;
        assert_eq!(pts, vec![(1200.0, -32.4), (1240.0, -30.1)]);
    }

    #[test]
    fn axis_scan_skips_invalid_then_finds_next() {
        assert_eq!(axis_value("MAX= 5 Y= 7", 'X'), Some(5.0));
        assert_eq!(axis_value("X=abc X= 9", 'X'), Some(9.0));
        assert_eq!(axis_value("X= 5. Y= .5", 'X'), Some(5.0));
        // 原版正则要求整数部分，".5" 这种写法同样匹配不到
        assert_eq!(axis_value("Y= .5", 'Y'), None);
        assert_eq!(axis_value("no value here", 'X'), None);
    }

    #[test]
    fn non_coordinate_lines_are_ignored() {
        // 表头、节点号、分隔线、说明文字都应被跳过，只保留同时含 X、Y 的行
        let raw = "PATRAN Neutral File - Node Section\n                   Node 1  X = 1000  Y = -32\n                   ------\n                   # 下面是水线点\n                   X = 1040   Y = -31\n                   Z = 5\n                   X=1080  Y=-30";
        let parsed = parse_points(raw).unwrap();
        assert_eq!(parsed.points, vec![(1000.0, -32.0), (1040.0, -31.0), (1080.0, -30.0)]);
        assert_eq!(parsed.skipped, 4);
    }

    #[test]
    fn no_valid_lines_reports_error() {
        let err = parse_points("Node   X   Y\n------\n共 0 个点").unwrap_err();
        assert_eq!(err.kind, ParseErrorKind::NoPoints);
    }

    #[test]
    fn decimals_are_rounded_like_python() {
        // Python 的 round(x) 不带 ndigits 时直接取整，因此输出必然是整数
        let raw = "X= 10.25 Y= 3.75";
        let out = convert_waterline(raw, 0.0, 0.0, "0").unwrap().lines;
        assert_eq!(out, vec!["[10 4 0]"]);
    }

    #[test]
    fn number_format_hides_trailing_zero() {
        assert_eq!(fmt_num(1200.0), "1200");
        assert_eq!(fmt_num(-0.0), "0");
        assert_eq!(fmt_num(32.0), "32");
    }

    #[test]
    fn parse_int_rejects_decimal() {
        assert_eq!(parse_int("5"), Some(5));
        assert_eq!(parse_int(" 5 "), Some(5));
        assert_eq!(parse_int("5.5"), None);
        assert_eq!(parse_int("abc"), None);
    }
}
