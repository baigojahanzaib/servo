/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use encoding_rs::UTF_8;

/// Decode the accumulated module response for an off-thread compile. An ordinary
/// valid UTF-8 response already owns exactly the storage a String needs.
pub(super) fn into_module_source(body: Vec<u8>) -> String {
    match String::from_utf8(body) {
        Ok(mut source) => {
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
