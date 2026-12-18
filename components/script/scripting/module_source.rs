/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use encoding_rs::UTF_8;

/// Turn an accumulated module response into off-thread compiler input. Reuse a
/// tight UTF-8 allocation without retaining network-buffer growth slack.
pub(super) fn into_module_source(body: Vec<u8>) -> String {
    match String::from_utf8(body) {
        Ok(source) => {
            // A response with no length hint can leave an oversized fetch buffer.
            // Discard that slack before ownership moves to the compile worker.
            // Tight buffers convert in place; remove a leading BOM afterwards.
            let mut source = source.into_boxed_str().into_string();
            if source.starts_with('\u{feff}') {
                source.remove(0);
            }
            source
        },
        Err(error) => UTF_8
            .decode_with_bom_removal(error.as_bytes())
            .0
            .into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfers_the_fetch_buffer_for_valid_utf8() {
        for prefix in ["", "\u{feff}"] {
            let source = "export default 'café';\n".repeat(8192);
            let mut body = Vec::with_capacity(prefix.len() + source.len());
            body.extend_from_slice(prefix.as_bytes());
            body.extend_from_slice(source.as_bytes());
            let original_storage = body.as_ptr();

            let decoded = into_module_source(body);

            assert_eq!(decoded, source);
            assert_eq!(
                decoded.as_ptr(),
                original_storage,
                "copied the fetch buffer"
            );
        }
    }

    #[test]
    fn releases_network_chunk_slack_before_compilation() {
        // A chunked response just beyond the previous growth boundary can
        // leave almost twice the payload allocated when Content-Length is absent.
        // Model that shape directly rather than depending on Vec's growth factor.
        let mut body = Vec::with_capacity(2 * 1024 * 1024);
        body.resize(1024 * 1024, b'a');
        body.push(b';');
        let payload_len = body.len();
        assert!(body.capacity() > payload_len);

        let source = into_module_source(body);

        assert_eq!(source.len(), payload_len);
        assert_eq!(source.capacity(), payload_len);
        assert!(source.ends_with(';'));
    }

    #[test]
    fn matches_module_utf8_decoding() {
        // Strip only one initial UTF-8 BOM; do not sniff UTF-16. Malformed
        // UTF-8, including truncated tails, follows the Encoding Standard.
        let cases: &[&[u8]] = &[
            b"",
            b"x",
            b"\xef\xbb\xbf",
            b"\xef\xbb\xbf\xef\xbb\xbfx",
            b"x\xef\xbb\xbfy",
            b"x\xf0\x9f",
            b"\xff\xfex\x00",
            b"\xef\xbb\xbf\xffx",
            b"x\xc2y\x80z",
        ];
        for &bytes in cases {
            let expected = UTF_8.decode_with_bom_removal(bytes).0;
            assert_eq!(into_module_source(bytes.to_vec()), expected);
        }
    }
}
