/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Heuristic static-import scanner for speculative module prefetch.
//!
//! Scans JavaScript source text for *static* import specifiers without a full
//! parse. False positives (a string literal or regex that happens to contain
//! import-shaped text) only cost a wasted speculative fetch; false negatives
//! just lose the optimization. Neither affects correctness: the real module
//! resolution path is unchanged, and speculative fetches coalesce in the
//! module map under the same (url, moduleType) key the real fetch uses.

enum State {
    Normal,
    LineComment,
    BlockComment,
    BlockCommentStar,
    SingleStr,
    DoubleStr,
    TemplateStr,
    /// Inside a template literal interpolation `${ ... }` at the given brace depth.
    TemplateInterp(usize),
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

/// Scan a string literal body starting just after the opening quote,
/// returning (specifier, index just past the closing quote).
fn read_string(bytes: &[u8], start: usize, quote: u8) -> Option<(String, usize)> {
    let mut i = start;
    let mut out = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                out.push(bytes[i]);
                if i + 1 < bytes.len() {
                    out.push(bytes[i + 1]);
                }
                i += 2;
            },
            b if b == quote => {
                return String::from_utf8(out).ok().map(|s| (s, i + 1));
            },
            b => {
                out.push(b);
                i += 1;
            },
        }
    }
    None
}

fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && (bytes[i] as char).is_whitespace() {
        i += 1;
    }
    i
}

fn matches_keyword(bytes: &[u8], i: usize, kw: &str) -> bool {
    let kw = kw.as_bytes();
    if i + kw.len() > bytes.len() || &bytes[i..i + kw.len()] != kw {
        return false;
    }
    // keyword boundary: previous and next chars must not be identifier chars
    let prev_ok = i == 0 || !is_ident_char(bytes[i - 1] as char);
    let next_ok = i + kw.len() >= bytes.len() || !is_ident_char(bytes[i + kw.len()] as char);
    prev_ok && next_ok
}

/// Extract static import specifiers from JavaScript source text.
pub(crate) fn scan_static_import_specifiers(source: &str) -> Vec<String> {
    let bytes = source.as_bytes();
    let mut specifiers = Vec::new();
    let mut state = State::Normal;
    let mut i = 0;
    // Template interpolation states are nestable; keep a small stack.
    let mut interp_stack: Vec<usize> = Vec::new();

    while i < bytes.len() {
        let c = bytes[i] as char;
        match state {
            State::Normal => {
                if c == '/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                    state = State::LineComment;
                    i += 2;
                    continue;
                }
                if c == '/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                    state = State::BlockComment;
                    i += 2;
                    continue;
                }
                match bytes[i] {
                    b'\'' => state = State::SingleStr,
                    b'"' => state = State::DoubleStr,
                    b'`' => state = State::TemplateStr,
                    _ => {},
                }
                if matches!(state, State::Normal) {
                    if matches_keyword(bytes, i, "import") {
                        let mut j = skip_ws(bytes, i + 6);
                        // dynamic import( or import.meta — not static
                        if j < bytes.len() && (bytes[j] == b'(' || bytes[j] == b'.') {
                            i += 6;
                            continue;
                        }
                        // side-effect import: import "spec"
                        if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                            if let Some((spec, end)) = read_string(bytes, j + 1, bytes[j]) {
                                specifiers.push(spec);
                                i = end;
                                continue;
                            }
                        }
                        // import <clause> from "spec" — scan ahead for `from`
                        // bounded scan: clauses are short; bail out after 512 bytes or newline-ish boundary
                        let scan_end = (j + 512).min(bytes.len());
                        while j < scan_end {
                            if bytes[j] == b'\n' {
                                break;
                            }
                            if matches_keyword(bytes, j, "from") {
                                let k = skip_ws(bytes, j + 4);
                                if k < bytes.len() && (bytes[k] == b'"' || bytes[k] == b'\'') {
                                    if let Some((spec, end)) = read_string(bytes, k + 1, bytes[k])
                                    {
                                        specifiers.push(spec);
                                        i = end;
                                        break;
                                    }
                                }
                                break;
                            }
                            j += 1;
                        }
                        if i < j {
                            i = j;
                        }
                        i += 1;
                        continue;
                    }
                    if matches_keyword(bytes, i, "export") {
                        // export ... from "spec" — scan ahead for `from` (bounded)
                        let scan_end = (i + 512).min(bytes.len());
                        let mut j = i + 6;
                        let mut found = false;
                        while j < scan_end {
                            if bytes[j] == b'\n' {
                                break;
                            }
                            if matches_keyword(bytes, j, "from") {
                                let k = skip_ws(bytes, j + 4);
                                if k < bytes.len() && (bytes[k] == b'"' || bytes[k] == b'\'') {
                                    if let Some((spec, end)) = read_string(bytes, k + 1, bytes[k])
                                    {
                                        specifiers.push(spec);
                                        i = end;
                                        found = true;
                                    }
                                }
                                break;
                            }
                            j += 1;
                        }
                        if !found {
                            i += 6;
                        }
                        i += 1;
                        continue;
                    }
                }
                i += 1;
            },
            State::LineComment => {
                if c == '\n' {
                    state = State::Normal;
                }
                i += 1;
            },
            State::BlockComment => {
                if bytes[i] == b'*' {
                    state = State::BlockCommentStar;
                }
                i += 1;
            },
            State::BlockCommentStar => {
                state = match bytes[i] {
                    b'/' => State::Normal,
                    b'*' => State::BlockCommentStar,
                    _ => State::BlockComment,
                };
                i += 1;
            },
            State::SingleStr => {
                match bytes[i] {
                    b'\\' => i += 2,
                    b'\'' => {
                        state = State::Normal;
                        i += 1;
                    },
                    _ => i += 1,
                }
            },
            State::DoubleStr => {
                match bytes[i] {
                    b'\\' => i += 2,
                    b'"' => {
                        state = State::Normal;
                        i += 1;
                    },
                    _ => i += 1,
                }
            },
            State::TemplateStr => {
                match bytes[i] {
                    b'\\' => i += 2,
                    b'`' => {
                        state = State::Normal;
                        i += 1;
                    },
                    b'$' if i + 1 < bytes.len() && bytes[i + 1] == b'{' => {
                        interp_stack.push(1);
                        state = State::TemplateInterp(1);
                        i += 2;
                    },
                    _ => i += 1,
                }
            },
            State::TemplateInterp(depth) => {
                match bytes[i] {
                    b'{' => {
                        let d = depth + 1;
                        *interp_stack.last_mut().unwrap() = d;
                        state = State::TemplateInterp(d);
                        i += 1;
                    },
                    b'}' => {
                        let d = depth - 1;
                        if d == 0 {
                            interp_stack.pop();
                            state = State::TemplateStr;
                        } else {
                            *interp_stack.last_mut().unwrap() = d;
                            state = State::TemplateInterp(d);
                        }
                        i += 1;
                    },
                    b'\\' => i += 2,
                    b'\'' => {
                        // strings inside interpolation: skip naively — nesting imperfections
                        // are acceptable for a heuristic scanner
                        i += 1;
                    },
                    _ => i += 1,
                }
            },
        }
    }

    specifiers
}

#[cfg(test)]
mod test {
    use super::scan_static_import_specifiers;

    #[test]
    fn scans_basic_forms() {
        let src = r#"
            import a from "mod-a.js";
            import {b} from 'mod-b.js';
            import * as ns from "mod-c.js";
            import "side-effect.js";
            import def, {x} from "mod-d.js";
            export {q} from "reexp.js";
            export * from "reexp-all.js";
            export * as named from "reexp-named.js";
            const z = import("dynamic.js");
            import.meta.url;
        "#;
        let specs = scan_static_import_specifiers(src);
        assert!(specs.contains(&"mod-a.js".to_string()));
        assert!(specs.contains(&"mod-b.js".to_string()));
        assert!(specs.contains(&"mod-c.js".to_string()));
        assert!(specs.contains(&"side-effect.js".to_string()));
        assert!(specs.contains(&"mod-d.js".to_string()));
        assert!(specs.contains(&"reexp.js".to_string()));
        assert!(specs.contains(&"reexp-all.js".to_string()));
        assert!(specs.contains(&"reexp-named.js".to_string()));
        assert!(!specs.contains(&"dynamic.js".to_string()));
    }

    #[test]
    fn ignores_comments_and_strings() {
        let src = r#"
            // import fake from "comment-line.js";
            /* import fake from "comment-block.js"; */
            const s = "import fake from 'in-string.js'";
            const t = `template with import fake from "in-template.js"`;
            import real from "real.js";
        "#;
        let specs = scan_static_import_specifiers(src);
        assert_eq!(specs, vec!["real.js".to_string()]);
    }
}
