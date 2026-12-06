use std::collections::HashMap;

enum Token {
    Ident(String),
    Number(String),
    Punct(char),
    Preprocessor { text: String, line: usize },
    Trivia(String),
}

pub fn translate_keil_to_sdcc(src: &str) -> String {
    let tokens = tokenize(src);
    let mut sfr_addrs = default_sfr_map();
    let mut out = String::with_capacity(src.len() + 256);

    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i] {
            Token::Trivia(t) => {
                out.push_str(t);
                i += 1;
            }
            Token::Preprocessor { text, line } => {
                out.push_str(&translate_preprocessor(text, *line));
                i += 1;
            }
            Token::Ident(ident) => {
                if ident == "sfr" {
                    if let Some((replacement, end_idx)) =
                        try_translate_sfr(&tokens, i, &mut sfr_addrs, false)
                    {
                        out.push_str(&replacement);
                        push_preserved_newlines(&tokens[i..=end_idx], &mut out);
                        i = end_idx + 1;
                        continue;
                    }
                } else if ident == "sfr16" {
                    if let Some((replacement, end_idx)) =
                        try_translate_sfr(&tokens, i, &mut sfr_addrs, true)
                    {
                        out.push_str(&replacement);
                        push_preserved_newlines(&tokens[i..=end_idx], &mut out);
                        i = end_idx + 1;
                        continue;
                    }
                } else if ident == "sbit" {
                    if let Some((replacement, end_idx)) = try_translate_sbit(&tokens, i, &sfr_addrs)
                    {
                        out.push_str(&replacement);
                        push_preserved_newlines(&tokens[i..=end_idx], &mut out);
                        i = end_idx + 1;
                        continue;
                    }
                } else if ident == "interrupt" || ident == "using" {
                    if let Some((num, end_idx)) = try_match_attr_number(&tokens, i) {
                        out.push_str("__");
                        out.push_str(ident);
                        out.push('(');
                        out.push_str(&num);
                        out.push(')');
                        push_preserved_newlines(&tokens[i..=end_idx], &mut out);
                        i = end_idx + 1;
                        continue;
                    }
                } else if !is_member_access(&tokens, i) {
                    match ident.as_str() {
                        "code" | "xdata" | "idata" | "pdata" | "bdata" | "data" | "bit" => {
                            if is_qualifier_or_type_position(&tokens, i) {
                                out.push_str("__");
                                out.push_str(ident);
                                i += 1;
                                continue;
                            }
                        }
                        "reentrant" => {
                            if is_reentrant_position(&tokens, i) {
                                out.push_str("__reentrant");
                                i += 1;
                                continue;
                            }
                        }
                        _ => {}
                    }
                }

                out.push_str(ident);
                i += 1;
            }
            Token::Number(n) => {
                out.push_str(n);
                i += 1;
            }
            Token::Punct(c) => {
                out.push(*c);
                i += 1;
            }
        }
    }

    out
}

fn default_sfr_map() -> HashMap<String, u32> {
    HashMap::from([
        ("P0".to_string(), 0x80),
        ("TCON".to_string(), 0x88),
        ("P1".to_string(), 0x90),
        ("SCON".to_string(), 0x98),
        ("P2".to_string(), 0xA0),
        ("IE".to_string(), 0xA8),
        ("P3".to_string(), 0xB0),
        ("IP".to_string(), 0xB8),
        ("T2CON".to_string(), 0xC8),
        ("PSW".to_string(), 0xD0),
        ("ACC".to_string(), 0xE0),
        ("A".to_string(), 0xE0),
        ("B".to_string(), 0xF0),
    ])
}

fn tokenize(src: &str) -> Vec<Token> {
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut tokens = Vec::new();
    let mut i = 0;
    let mut line = 1usize;
    let mut at_line_start = true;

    while i < len {
        let c = chars[i];

        if c == '#' && at_line_start {
            let start_line = line;
            let mut text = String::new();
            while i < len {
                if chars[i] == '\\' && i + 1 < len && chars[i + 1] == '\n' {
                    text.push('\\');
                    text.push('\n');
                    i += 2;
                    line += 1;
                    continue;
                }
                if chars[i] == '\\' && i + 2 < len && chars[i + 1] == '\r' && chars[i + 2] == '\n' {
                    text.push('\\');
                    text.push('\r');
                    text.push('\n');
                    i += 3;
                    line += 1;
                    continue;
                }
                if chars[i] == '\n' || chars[i] == '\r' {
                    break;
                }
                text.push(chars[i]);
                i += 1;
            }
            tokens.push(Token::Preprocessor {
                text,
                line: start_line,
            });
            at_line_start = false;
            continue;
        }

        if c.is_whitespace() {
            let mut ws = String::new();
            while i < len && chars[i].is_whitespace() {
                if chars[i] == '\n' {
                    line += 1;
                    at_line_start = true;
                }
                ws.push(chars[i]);
                i += 1;
            }
            tokens.push(Token::Trivia(ws));
            continue;
        }

        // Line comment
        if c == '/' && i + 1 < len && chars[i + 1] == '/' {
            let mut comment = String::new();
            while i < len && chars[i] != '\n' && chars[i] != '\r' {
                comment.push(chars[i]);
                i += 1;
            }
            tokens.push(Token::Trivia(comment));
            at_line_start = false;
            continue;
        }

        // Block comment
        if c == '/' && i + 1 < len && chars[i + 1] == '*' {
            let mut comment = String::from("/*");
            i += 2;
            while i < len {
                if chars[i] == '*' && i + 1 < len && chars[i + 1] == '/' {
                    comment.push_str("*/");
                    i += 2;
                    break;
                }
                if chars[i] == '\n' {
                    line += 1;
                }
                comment.push(chars[i]);
                i += 1;
            }
            tokens.push(Token::Trivia(comment));
            at_line_start = false;
            continue;
        }

        // String or char literal
        if c == '"' || c == '\'' {
            let quote = c;
            let mut lit = String::new();
            lit.push(quote);
            i += 1;
            while i < len {
                let ch = chars[i];
                lit.push(ch);
                i += 1;
                if ch == '\n' {
                    line += 1;
                }
                if ch == '\\' && i < len {
                    let esc = chars[i];
                    lit.push(esc);
                    if esc == '\n' {
                        line += 1;
                    }
                    i += 1;
                } else if ch == quote {
                    break;
                }
            }
            tokens.push(Token::Trivia(lit));
            at_line_start = false;
            continue;
        }

        if c.is_ascii_alphabetic() || c == '_' {
            let mut ident = String::new();
            while i < len && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                ident.push(chars[i]);
                i += 1;
            }
            tokens.push(Token::Ident(ident));
            at_line_start = false;
            continue;
        }

        if c.is_ascii_digit() {
            let mut num = String::new();
            while i < len
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '.')
            {
                num.push(chars[i]);
                i += 1;
            }
            tokens.push(Token::Number(num));
            at_line_start = false;
            continue;
        }

        tokens.push(Token::Punct(c));
        i += 1;
        at_line_start = false;
    }

    tokens
}

fn translate_preprocessor(text: &str, line: usize) -> String {
    let no_comment = text.split("//").next().unwrap_or(text).trim();
    let Some(after_hash) = no_comment.strip_prefix('#') else {
        return text.to_string();
    };
    let after_hash = after_hash.trim_start();
    let Some(after_inc) = after_hash.strip_prefix("include") else {
        return text.to_string();
    };

    // Ensure "include" is not part of a longer directive
    if after_inc
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return text.to_string();
    }

    let arg = after_inc.trim();
    let header = arg
        .strip_prefix('<')
        .and_then(|s| s.split('>').next())
        .or_else(|| arg.strip_prefix('"').and_then(|s| s.split('"').next()));

    let Some(header_name) = header else {
        return text.to_string();
    };

    match header_name.trim().to_ascii_lowercase().as_str() {
        "reg51.h" | "regx51.h" | "at89x51.h" | "at89c51.h" => "#include <8051.h>".to_string(),
        "reg52.h" | "regx52.h" | "at89x52.h" | "at89c52.h" => "#include <8052.h>".to_string(),
        "intrins.h" => format!(
            "#define _nop_() __asm nop __endasm\n\
             static unsigned char _crol_(unsigned char v, unsigned char n) {{ n &= 7; return (unsigned char)((v << n) | (v >> (8 - n))); }}\n\
             static unsigned char _cror_(unsigned char v, unsigned char n) {{ n &= 7; return (unsigned char)((v >> n) | (v << (8 - n))); }}\n\
             #line {}",
            line + 1
        ),
        _ => text.to_string(),
    }
}

fn next_sig(tokens: &[Token], mut idx: usize) -> Option<usize> {
    idx += 1;
    while idx < tokens.len() {
        if !matches!(tokens[idx], Token::Trivia(_)) {
            return Some(idx);
        }
        idx += 1;
    }
    None
}

fn prev_sig(tokens: &[Token], idx: usize) -> Option<usize> {
    let mut i = idx;
    while i > 0 {
        i -= 1;
        if !matches!(tokens[i], Token::Trivia(_)) {
            return Some(i);
        }
    }
    None
}

fn is_member_access(tokens: &[Token], idx: usize) -> bool {
    let Some(prev) = prev_sig(tokens, idx) else {
        return false;
    };
    match tokens[prev] {
        Token::Punct('.') => true,
        Token::Punct('>') => {
            prev_sig(tokens, prev).is_some_and(|p| matches!(tokens[p], Token::Punct('-')))
        }
        _ => false,
    }
}

fn is_qualifier_or_type_position(tokens: &[Token], idx: usize) -> bool {
    let Some(next) = next_sig(tokens, idx) else {
        return false;
    };
    matches!(tokens[next], Token::Ident(_) | Token::Punct('*'))
}

fn is_reentrant_position(tokens: &[Token], idx: usize) -> bool {
    let Some(next) = next_sig(tokens, idx) else {
        return false;
    };
    matches!(tokens[next], Token::Punct(';') | Token::Punct('{'))
}

fn try_translate_sfr(
    tokens: &[Token],
    start: usize,
    sfr_addrs: &mut HashMap<String, u32>,
    is_16bit: bool,
) -> Option<(String, usize)> {
    let name_i = next_sig(tokens, start)?;
    let Token::Ident(name) = &tokens[name_i] else {
        return None;
    };

    let eq_i = next_sig(tokens, name_i)?;
    if !matches!(tokens[eq_i], Token::Punct('=')) {
        return None;
    }

    let addr_i = next_sig(tokens, eq_i)?;
    let Token::Number(addr_str) = &tokens[addr_i] else {
        return None;
    };

    let semi_i = next_sig(tokens, addr_i)?;
    if !matches!(tokens[semi_i], Token::Punct(';')) {
        return None;
    }

    if is_16bit {
        let low = parse_c_int(addr_str)?;
        let sdcc_addr = ((low + 1) << 8) | (low & 0xFF);
        Some((format!("__sfr16 __at (0x{sdcc_addr:04X}) {name};"), semi_i))
    } else {
        if let Some(val) = parse_c_int(addr_str) {
            sfr_addrs.insert(name.clone(), val);
            Some((format!("__sfr __at (0x{val:02X}) {name};"), semi_i))
        } else {
            Some((format!("__sfr __at ({addr_str}) {name};"), semi_i))
        }
    }
}

fn try_translate_sbit(
    tokens: &[Token],
    start: usize,
    sfr_addrs: &HashMap<String, u32>,
) -> Option<(String, usize)> {
    let name_i = next_sig(tokens, start)?;
    let Token::Ident(name) = &tokens[name_i] else {
        return None;
    };

    let eq_i = next_sig(tokens, name_i)?;
    if !matches!(tokens[eq_i], Token::Punct('=')) {
        return None;
    }

    let rhs_i = next_sig(tokens, eq_i)?;
    let after_rhs_i = next_sig(tokens, rhs_i)?;

    // Form A: sbit NAME = BASE ^ BIT;
    if matches!(tokens[after_rhs_i], Token::Punct('^')) {
        let bit_i = next_sig(tokens, after_rhs_i)?;
        let Token::Number(bit_str) = &tokens[bit_i] else {
            return None;
        };
        let semi_i = next_sig(tokens, bit_i)?;
        if !matches!(tokens[semi_i], Token::Punct(';')) {
            return None;
        }

        let bit_num = parse_c_int(bit_str)?;
        let base_val = match &tokens[rhs_i] {
            Token::Ident(base_name) => sfr_addrs.get(base_name).copied(),
            Token::Number(base_num) => parse_c_int(base_num),
            _ => None,
        };

        let out = if let Some(base) = base_val {
            format!("__sbit __at (0x{:02X}) {name};", base + bit_num)
        } else {
            let base_raw = match &tokens[rhs_i] {
                Token::Ident(s) | Token::Number(s) => s.as_str(),
                _ => return None,
            };
            format!("__sbit __at ({base_raw} + {bit_str}) {name};")
        };

        return Some((out, semi_i));
    }

    // Form B: sbit NAME = 0x90;
    if matches!(tokens[after_rhs_i], Token::Punct(';')) {
        if let Token::Number(addr_str) = &tokens[rhs_i] {
            let out = if let Some(val) = parse_c_int(addr_str) {
                format!("__sbit __at (0x{val:02X}) {name};")
            } else {
                format!("__sbit __at ({addr_str}) {name};")
            };
            return Some((out, after_rhs_i));
        }
    }

    None
}

fn try_match_attr_number(tokens: &[Token], start: usize) -> Option<(String, usize)> {
    let first = next_sig(tokens, start)?;
    match &tokens[first] {
        Token::Number(n) => Some((n.clone(), first)),
        Token::Punct('(') => {
            let num_i = next_sig(tokens, first)?;
            let Token::Number(n) = &tokens[num_i] else {
                return None;
            };
            let close_i = next_sig(tokens, num_i)?;
            if matches!(tokens[close_i], Token::Punct(')')) {
                Some((n.clone(), close_i))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn parse_c_int(s: &str) -> Option<u32> {
    let s = s.trim().trim_end_matches(['u', 'U', 'l', 'L']);
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).ok()
    } else if let Some(bin) = s.strip_prefix("0b").or_else(|| s.strip_prefix("0B")) {
        u32::from_str_radix(bin, 2).ok()
    } else {
        s.parse::<u32>().ok()
    }
}

fn push_preserved_newlines(slice: &[Token], out: &mut String) {
    for tok in slice {
        if let Token::Trivia(t) = tok {
            for ch in t.chars() {
                if ch == '\n' {
                    out.push('\n');
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_headers_sbit_sfr_and_interrupts() {
        let input = "\
#include <reg51.h> // 8051 header
sbit LED = P1^0;
sbit SW = P3^2;
sfr MY_PORT = 0x90;
sbit CUSTOM_PIN = MY_PORT^3;
unsigned char code seg[] = {0x3F, 0x06};
bit flag = 0;

void timer0(void) interrupt 1 using 2 {
    unsigned char data = 0x55;
    P1 = P1 ^ 0x01; // XOR stays intact, word code in comment stays intact
    LED = !LED;
    P2 = data;
}
";
        let out = translate_keil_to_sdcc(input);

        assert!(out.contains("#include <8051.h>"));
        assert!(out.contains("__sbit __at (0x90) LED;"));
        assert!(out.contains("__sbit __at (0xB2) SW;"));
        assert!(out.contains("__sfr __at (0x90) MY_PORT;"));
        assert!(out.contains("__sbit __at (0x93) CUSTOM_PIN;"));
        assert!(out.contains("unsigned char __code seg[] = {0x3F, 0x06};"));
        assert!(out.contains("__bit flag = 0;"));
        assert!(out.contains("void timer0(void) __interrupt(1) __using(2) {"));
        assert!(out.contains("unsigned char data = 0x55;"));
        assert!(
            out.contains("P1 = P1 ^ 0x01; // XOR stays intact, word code in comment stays intact")
        );
    }

    #[test]
    fn translates_intrins_and_keeps_strings_untouched() {
        let input = "\
#include <reg52.h>
#include <intrins.h>
void main(void) {
    char *s = \"sbit LED = P1^0; code xdata interrupt 1\";
    _nop_();
}
";
        let out = translate_keil_to_sdcc(input);

        assert!(out.contains("#include <8052.h>"));
        assert!(out.contains("#define _nop_() __asm nop __endasm"));
        assert!(out.contains("#line 3"));
        assert!(out.contains("\"sbit LED = P1^0; code xdata interrupt 1\""));
    }
}
