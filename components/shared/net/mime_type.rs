/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Implementation of the MIME type parsing and serialization algorithms
//! from the MIME Sniffing specification.
//! <https://mimesniff.spec.whatwg.org/#parsing-a-mime-type>

use indexmap::IndexMap;

/// <https://mimesniff.spec.whatwg.org/#mime-type>
#[derive(Clone, Debug, PartialEq)]
pub struct MimeType {
    essence_type: String,
    essence_subtype: String,
    parameters: IndexMap<String, String>,
}

impl MimeType {
    pub fn essence(&self) -> String {
        format!("{}/{}", self.essence_type, self.essence_subtype)
    }

    pub fn essence_type(&self) -> &str {
        &self.essence_type
    }

    pub fn essence_subtype(&self) -> &str {
        &self.essence_subtype
    }

    pub fn parameters(&self) -> &IndexMap<String, String> {
        &self.parameters
    }
}

/// <https://mimesniff.spec.whatwg.org/#http-whitespace>
fn is_http_whitespace(c: char) -> bool {
    matches!(c, '\u{0009}' | '\u{000A}' | '\u{000D}' | '\u{0020}')
}

/// <https://mimesniff.spec.whatwg.org/#http-token-code-point>
fn is_http_token_code_point(c: char) -> bool {
    matches!(c,
        '0'..='9' | 'a'..='z' | 'A'..='Z' |
        '!' | '#' | '$' | '%' | '&' | '\'' | '*' | '+' | '-' | '.' |
        '^' | '_' | '`' | '|' | '~')
}

/// <https://mimesniff.spec.whatwg.org/#http-quoted-string-token-code-point>
fn is_http_quoted_string_token_code_point(c: char) -> bool {
    matches!(c, '\u{0009}' | '\u{0020}'..='\u{007E}' | '\u{0080}'..='\u{00FF}')
}

struct Position<'a> {
    rest: std::str::Chars<'a>,
}

impl<'a> Position<'a> {
    fn new(input: &'a str) -> Self {
        Position {
            rest: input.chars(),
        }
    }

    fn is_past_end(&self) -> bool {
        self.rest.as_str().is_empty()
    }

    fn peek(&self) -> Option<char> {
        self.rest.clone().next()
    }

    fn advance(&mut self) {
        let _ = self.rest.next();
    }

    /// <https://mimesniff.spec.whatwg.org/#collect-a-sequence-of-code-points>
    /// (specialized for the predicates used by the MIME type parser)
    fn collect_until(&mut self, stop: impl Fn(char) -> bool) -> String {
        let mut result = String::new();
        while let Some(c) = self.peek() {
            if stop(c) {
                break;
            }
            result.push(c);
            self.advance();
        }
        result
    }

    fn collect_while(&mut self, pred: impl Fn(char) -> bool) -> String {
        let mut result = String::new();
        while let Some(c) = self.peek() {
            if !pred(c) {
                break;
            }
            result.push(c);
            self.advance();
        }
        result
    }
}

fn trim_http_whitespace(s: &str) -> &str {
    s.trim_matches(is_http_whitespace)
}

/// <https://fetch.spec.whatwg.org/#collect-an-http-quoted-string>
/// with the extract-value flag set to true.
fn collect_http_quoted_string_extracted(position: &mut Position) -> String {
    // Step 1: position is at the opening quote; skip it.
    position.advance();
    let mut value = String::new();
    loop {
        if position.is_past_end() {
            break;
        }
        let c = position.peek().unwrap();
        if c == '"' {
            position.advance();
            break;
        }
        if c == '\\' {
            position.advance();
            if position.is_past_end() {
                // Trailing backslash: per spec a backslash at the end is
                // appended literally.
                value.push('\\');
                break;
            }
            value.push(position.peek().unwrap());
            position.advance();
        } else {
            value.push(c);
            position.advance();
        }
    }
    value
}

/// <https://mimesniff.spec.whatwg.org/#parse-a-mime-type>
pub fn parse_mime_type(input: &str) -> Option<MimeType> {
    // Step 1. Remove any leading and trailing HTTP whitespace from input.
    let input = trim_http_whitespace(input);

    // Step 2. Let position be a position variable for input.
    let mut position = Position::new(input);

    // Step 3. Let type be the result of collecting a sequence of code points
    // that are not U+002F (/) from input, given position.
    let type_ = position.collect_until(|c| c == '/');

    // Step 4. If type is the empty string or does not solely contain HTTP
    // token code points, then return failure.
    if type_.is_empty() || !type_.chars().all(is_http_token_code_point) {
        return None;
    }

    // Step 5. If position is past the end of input, then return failure.
    if position.is_past_end() {
        return None;
    }

    // Step 6. Advance position by 1. (This skips past U+002F (/).)
    position.advance();

    // Step 7. Let subtype be the result of collecting a sequence of code
    // points that are not U+003B (;) from input, given position.
    let mut subtype = position.collect_until(|c| c == ';');

    // Step 8. Remove any trailing HTTP whitespace from subtype.
    let trimmed_len = subtype.trim_end_matches(is_http_whitespace).len();
    subtype.truncate(trimmed_len);

    // Step 9. If subtype is the empty string or does not solely contain HTTP
    // token code points, then return failure.
    if subtype.is_empty() || !subtype.chars().all(is_http_token_code_point) {
        return None;
    }

    // Step 10. Let mimeType be a new MIME type record.
    let mut mime_type = MimeType {
        essence_type: type_.to_ascii_lowercase(),
        essence_subtype: subtype.to_ascii_lowercase(),
        parameters: IndexMap::new(),
    };

    // Step 11. While position is not past the end of input:
    while !position.is_past_end() {
        // Step 11.1. Advance position by 1. (This skips past U+003B (;).)
        position.advance();

        // Step 11.2. Collect a sequence of code points that are HTTP
        // whitespace from input given position.
        position.collect_while(is_http_whitespace);

        // Step 11.3. Let parameterName be the result of collecting a sequence
        // of code points that are not U+003B (;) or U+003D (=) from input.
        let parameter_name = position
            .collect_until(|c| c == ';' || c == '=')
            .to_ascii_lowercase();

        // Step 11.4. If position is not past the end of input, then:
        if !position.is_past_end() {
            // Step 11.4.1. If the code point at position is U+003B (;), continue.
            if position.peek() == Some(';') {
                continue;
            }
            // Step 11.4.2. Advance position by 1. (Skips past U+003D (=).)
            position.advance();
        }

        // Step 11.5. If position is past the end of input, then break.
        if position.is_past_end() {
            break;
        }

        // Step 11.6. Let parameterValue be null.
        // Step 11.7/11.8: quoted or unquoted collection.
        let parameter_value = if position.peek() == Some('"') {
            // Step 11.7: collect an HTTP quoted string (extract-value true),
            // then collect a sequence of code points that are not U+003B (;)
            // (discarding trailing junk after the closing quote).
            let value = collect_http_quoted_string_extracted(&mut position);
            let _discarded = position.collect_until(|c| c == ';');
            value
        } else {
            // Step 11.8: unquoted collection, strip trailing whitespace, and
            // skip entirely if the result is empty.
            let mut value = position.collect_until(|c| c == ';');
            let trimmed_len = value.trim_end_matches(is_http_whitespace).len();
            value.truncate(trimmed_len);
            if value.is_empty() {
                continue;
            }
            value
        };

        // Step 11.9. If all of the following are true, then set
        // mimeType's parameters[parameterName] to parameterValue:
        if !parameter_name.is_empty() &&
            parameter_name.chars().all(is_http_token_code_point) &&
            parameter_value.chars().all(is_http_quoted_string_token_code_point) &&
            !mime_type.parameters.contains_key(&parameter_name)
        {
            mime_type.parameters.insert(parameter_name, parameter_value);
        }
    }

    // Step 12. Return mimeType.
    Some(mime_type)
}

/// <https://mimesniff.spec.whatwg.org/#serialize-a-mime-type>
pub fn serialize_mime_type(mime_type: &MimeType) -> String {
    let mut serialization = format!("{}/{}", mime_type.essence_type, mime_type.essence_subtype);
    for (name, value) in &mime_type.parameters {
        serialization.push(';');
        serialization.push_str(name);
        serialization.push('=');
        let mut value = value.clone();
        if value.is_empty() || !value.chars().all(is_http_token_code_point) {
            value = value.replace('\\', "\\\\").replace('"', "\\\"");
            value.insert(0, '"');
            value.push('"');
        }
        serialization.push_str(&value);
    }
    serialization
}

/// Parse a MIME type string and return its serialization, or None if the
/// input does not parse. This is the normalization that Blob/File `type`
/// getters and Content-Type extraction require.
pub fn parse_and_serialize_mime_type(input: &str) -> Option<String> {
    parse_mime_type(input).map(|mime_type| serialize_mime_type(&mime_type))
}
