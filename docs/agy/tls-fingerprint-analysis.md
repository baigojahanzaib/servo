# Deep Consult: `rustls` vs Chrome (BoringSSL) TLS ClientHello Fingerprint in Servo

**Scope:** Analysis only (no code changes). Grounded directly in the `feather-engine` checkout of `~/repos/servo` (`components/net/connector.rs`, `components/net/http_loader.rs`, `components/net/websocket_loader.rs`, `components/shared/net/lib.rs`, `Cargo.toml`, `Cargo.lock`) and the exact resolved crate sources in `~/.cargo/registry/src` (`rustls 0.23.46`, `hyper-rustls 0.27.10`, `rustls-platform-verifier 0.7.1`, `h2 0.4.20`).

---

## Executive Summary & Premise Audit

Before diving into the byte-level diff, inspecting the actual vendored `rustls 0.23.46` source and Servo's `Cargo.lock` / `components/net` uncovered **three critical facts** that revise common assumptions about Servo's current wire behavior:

1. **Extension ordering IS already randomized in `rustls 0.23.46`.** Contrary to older `rustls` 0.21/0.22 behavior, `rustls 0.23.46` shuffles order-insensitive ClientHello extensions per connection using a random 16-bit `order_seed` (`rustls-0.23.46/src/msgs/handshake.rs:1076-1095`). Fixed extension order is *not* the problem. The actual tells are **zero RFC 8701 GREASE**, a **10-cipher / 11-extension set** (vs Chrome's 15-cipher / 16-extension non-GREASE set), **`0x00ff` SCSV instead of `0xff01` `renegotiation_info`**, **13 signature schemes including draft post-quantum `ML_DSA_44/65/87` (`0x0904–0x0906`)**, and **missing `SCT`, `compress_certificate`, `ALPS`, and `ECH GREASE`**. Modern JA4 sorts cipher suites and extensions before hashing, so extension shuffling provides zero camouflage.
2. **Servo disables `rustls` default features (`Cargo.toml:224`), dropping two Chrome-aligned features `rustls 0.23.46` already supports.** Resolved via `cargo tree -p servo-net -e features -i rustls`, Servo compiles `rustls 0.23.46` with only `aws_lc_rs`, `logging`, `std`, and `tls12`. Neither `prefer-post-quantum` nor `brotli` is enabled. As a result, `X25519MLKEM768` (`0x11ec`) sits *last* in `supported_groups` (so Servo sends only a 32-byte `X25519` key share instead of Chrome 131+'s 1216-byte hybrid key share + 32-byte fallback), and `compress_certificate` (`0x001b`) is omitted entirely.
3. **Check `FEATHER_HONEST_UA_HOSTS` during live sign-in tests.** In `components/net/http_loader.rs:1779-1806`, `FEATHER_HONEST_UA_HOSTS` defaults to `"www.google.com,accounts.google.com"`, which rewrites the HTTP `User-Agent` to **Firefox 133** on `accounts.google.com`. If that default was active while the JS surface exposed Chrome-only APIs (`navigator.userAgentData`, `navigator.vendor = "Google Inc."`) and `connector.rs:49-53` sent Chrome 131 HTTP/2 `SETTINGS`, Google saw a 4-way contradiction (*Firefox HTTP UA + Chrome JS surface + Chrome H2 SETTINGS + Firefox H2 pseudo-header order + rustls TLS*). Even with that env var overridden to Chrome UA, SpiderMonkey (Servo's JS engine) vs V8 remains a major post-email BotGuard signal (see §2 & §4).

---

## 1. Exact Byte-Level Diff: Chrome 120–135+ (BoringSSL) vs Servo (`rustls 0.23.46` + `aws-lc-rs`)

### 1.1 Provenance of Servo's Current TLS Stack

- **Pinned crates (`Cargo.lock`):**
  - `rustls 0.23.46` (resolved features: `aws-lc-rs`, `aws_lc_rs`, `logging`, `std`, `tls12` — **no** `prefer-post-quantum`, **no** `brotli`, **no** `zlib`, **no** `fips`)
  - `aws-lc-rs 1.19.0`
  - `hyper 1.12.0`, `hyper-util 0.1.21`, `hyper-rustls 0.27.10`, `tokio-rustls 0.26.6`, `h2 0.4.20`
  - `rustls-platform-verifier 0.7.1`, `async-tungstenite 0.35.0`, `tungstenite 0.30.0`
- **Config construction (`components/net/connector.rs:375-391, 678-684`):**
  - `create_tls_config()` calls `rustls::ClientConfig::builder().dangerous().with_custom_certificate_verifier(Arc::new(verifier)).with_no_client_auth()`.
  - `CryptoProvider` is `rustls::crypto::aws_lc_rs::default_provider()` (`ports/servoshell/lib.rs:45`; fallback `components/net/connector.rs:414`).
  - `hyper_rustls::HttpsConnectorBuilder::new().with_tls_config(tls_config).https_or_http().enable_http1().enable_http2()` overwrites `tls_config.alpn_protocols` to `vec![b"h2", b"http/1.1"]` (`hyper-rustls-0.27.10/src/connector/builder.rs:346`).
  - WebSocket connections (`components/net/http_loader.rs:2535-2540`) clone the same base config with `alpn_protocols = vec![b"http/1.1"]`.

### 1.2 Computed JA4 Comparison (Initial HTTPS Connection to Domain)

Computed directly from the exact wire lists verified below:

| Client | JA4_a | JA4_b (sorted ciphers) | JA4_c (sorted exts excl. SNI/ALPN + wire-order sigalgs) | Full JA4 |
|---|---|---|---|---|
| **Chrome 131–132** (ALPS `0x4469`) | `t13d1516h2` | `8daaf6152771` | `02713d6af862` | `t13d1516h2_8daaf6152771_02713d6af862` |
| **Chrome 133+** (ALPS `0x44cd`) | `t13d1516h2` | `8daaf6152771` | `d8a2da3f94cd` | `t13d1516h2_8daaf6152771_d8a2da3f94cd` |
| **Servo (`rustls 0.23.46` + `aws-lc-rs`)** | `t13d1011h2` | `61a7ad8aa9b6` | `0d308c48d2a3` | `t13d1011h2_61a7ad8aa9b6_0d308c48d2a3` |

Every single section of JA4 (`JA4_a`, `JA4_b`, `JA4_c`) diverges from Chrome:
- `JA4_a`: cipher count `10` vs `15`, extension count `11` vs `16`.
- `JA4_b`: `00ff,1301,1302,1303,c02b,c02c,c02f,c030,cca8,cca9` vs Chrome's 15-suite list (includes 6 legacy TLS 1.2 suites, excludes `00ff`).
- `JA4_c`: 9 sorted non-SNI/ALPN extensions + 13 wire-order sigalgs (ending in `0904,0905,0906`) vs Chrome's 14 sorted extensions + 8 wire-order sigalgs.

### 1.3 Framing & Fixed Header Fields

| Field | Chrome 120–135+ (BoringSSL) | Servo (`rustls 0.23.46`) | Exact Source / Notes |
|---|---|---|---|
| Record ContentType | `0x16` (Handshake) | `0x16` (Handshake) | Match |
| Record `legacy_record_version` | `0x0301` (TLS 1.0) on initial CH; `0x0303` after HRR | `0x0301` on initial CH; `0x0303` after HRR | Match (`hs.rs:471-482`) |
| Handshake `legacy_version` | `0x0303` (TLS 1.2) | `0x0303` (TLS 1.2) | Match (`hs.rs:397`) |
| `random` | 32 random bytes | 32 random bytes | Match (`hs.rs:132`) |
| `legacy_session_id` | 32 random bytes (RFC 8446 App. D.4) | 32 random bytes | Match (`hs.rs:119`) |
| `compression_methods` | `[0x00]` (null, 1 byte length `0x01`) | `[0x00]` (null, 1 byte length `0x01`) | Match (`hs.rs:401`) |
| Total ClientHello wire size | **~1,700–1,800 bytes** (Chrome 124+ w/ PQ hybrid key share + ECH GREASE; ~517 B padded pre-PQ) | **~300–350 bytes** (single 32-byte X25519 share, no ECH GREASE, no padding) | **Huge diff** — Chrome spans 2 TCP segments (MSS ~1460 B); Servo fits in 1 tiny packet |

### 1.4 Cipher Suites (Exact Wire Order & Hex Values)

**Chrome 120–135+ (BoringSSL) — 16 entries on wire (1 GREASE + 15 real):**

| Pos | Hex | Name | Notes |
|---|---|---|---|
| 0 | `0x?a?a` | **GREASE** (e.g. `0x0a0a`..`0xfafa`) | Random RFC 8701 value per connection |
| 1 | `0x1301` | `TLS_AES_128_GCM_SHA256` | AES-128 **first** |
| 2 | `0x1302` | `TLS_AES_256_GCM_SHA384` | |
| 3 | `0x1303` | `TLS_CHACHA20_POLY1305_SHA256` | (First on CPUs without AES-NI) |
| 4 | `0xc02b` | `TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256` | ECDSA/RSA interleaved by cipher |
| 5 | `0xc02f` | `TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256` | |
| 6 | `0xc02c` | `TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384` | |
| 7 | `0xc030` | `TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384` | |
| 8 | `0xcca9` | `TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256` | |
| 9 | `0xcca8` | `TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256` | |
| 10 | `0xc013` | `TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA` | Legacy CBC (compat) |
| 11 | `0xc014` | `TLS_ECDHE_RSA_WITH_AES_256_CBC_SHA` | Legacy CBC (compat) |
| 12 | `0x009c` | `TLS_RSA_WITH_AES_128_GCM_SHA256` | Legacy static RSA (compat) |
| 13 | `0x009d` | `TLS_RSA_WITH_AES_256_GCM_SHA384` | Legacy static RSA (compat) |
| 14 | `0x002f` | `TLS_RSA_WITH_AES_128_CBC_SHA` | Legacy static RSA + CBC |
| 15 | `0x0035` | `TLS_RSA_WITH_AES_256_CBC_SHA` | Legacy static RSA + CBC |

**Servo (`rustls 0.23.46` + `aws-lc-rs`, `src/crypto/aws_lc_rs/mod.rs:102-121` + `src/client/hs.rs:391-394`) — 10 entries on wire (0 GREASE + 9 real + 1 SCSV):**

| Pos | Hex | Name | Diff vs Chrome |
|---|---|---|---|
| 0 | `0x1302` | `TLS13_AES_256_GCM_SHA384` | No leading GREASE; **AES-256 before AES-128** |
| 1 | `0x1301` | `TLS13_AES_128_GCM_SHA256` | Swapped order vs Chrome |
| 2 | `0x1303` | `TLS13_CHACHA20_POLY1305_SHA256` | Same relative position |
| 3 | `0xc02c` | `TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384` | All ECDSA grouped before all RSA; 256 before 128 |
| 4 | `0xc02b` | `TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256` | |
| 5 | `0xcca9` | `TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256` | |
| 6 | `0xc030` | `TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384` | |
| 7 | `0xc02f` | `TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256` | |
| 8 | `0xcca8` | `TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256` | |
| 9 | `0x00ff` | `TLS_EMPTY_RENEGOTIATION_INFO_SCSV` | **Chrome NEVER sends `0x00ff`** (uses ext `0xff01` instead). Also missing Chrome's 6 legacy suites (`c013,c014,009c,009d,002f,0035`) because `rustls` intentionally refuses CBC and non-PFS RSA. |

### 1.5 Extension Set, Ordering & GREASE Positions

**Ordering mechanics:**
- **Chrome 110+ (BoringSSL):** Pins **GREASE #1** (empty payload) strictly **first**, shuffles all order-insensitive middle extensions per connection, pins **GREASE #2** (`0x00` 1-byte payload) near the end (followed only by `padding` `0x0015` if ClientHello falls in 256–511 bytes, and `pre_shared_key` `0x0029` strictly last when resuming TLS 1.3).
- **Servo (`rustls 0.23.46`, `src/msgs/handshake.rs:1044-1095`):** Shuffles *all* order-insensitive extensions using `low_quality_integer_hash(((order_seed as u32) << 16) | ext_id)` with a fresh random `u16` `order_seed` per connection (`src/client/hs.rs:127, 379`). Only `EncryptedClientHelloOuterExtensions`, `EncryptedClientHello`, and `PreSharedKey` (in that order) are pinned at the end. **Zero GREASE extensions.**

**Extension-by-extension comparison (initial non-resumed HTTPS ClientHello):**

| Ext ID (Hex / Dec) | Extension Name | Chrome 120–135+ | Servo (`rustls 0.23.46`) | Diff Detail |
|---|---|---|---|---|
| `0x?a?a` (first) | **GREASE #1** | Present (0-byte payload, pinned first) | **ABSENT** | RFC 8701 |
| `0x0000` (0) | `server_name` (SNI) | Present (DNS hostname, type `0x00`) | Present (DNS hostname, type `0x00`) | Identical (`hs.rs:280-283`) |
| `0x0005` (5) | `status_request` (OCSP) | Present (`01 00 00 00 00`) | Present (`01 00 00 00 00`) | Identical (`hs.rs:233`, `handshake.rs:634-640`) |
| `0x000a` (10) | `supported_groups` | Present — **5 groups** (w/ GREASE + PQ first) | Present — **4 groups** (no GREASE, PQ last) | See §1.6 |
| `0x000b` (11) | `ec_point_formats` | Present (`01 00`, uncompressed) | Present (`01 00`, uncompressed) | Identical (`hs.rs:268`, `handshake.rs:217-224`) |
| `0x000d` (13) | `signature_algorithms` | Present — **8 schemes** (ascending SHA-256→512) | Present — **13 schemes** (descending + P-521 + Ed25519 + **ML-DSA**) | See §1.7 |
| `0x0010` (16) | `alpn` | Present (`["h2", "http/1.1"]`) | Present (`["h2", "http/1.1"]`) | Identical on HTTP (`hyper-rustls` `builder.rs:346`); `["http/1.1"]` on WS (`http_loader.rs:2540`) |
| `0x0012` (18) | `signed_certificate_timestamp` | **Present** (0-byte payload, RFC 6962 CT) | **ABSENT** | Enum exists in `msgs/enums.rs:124`, never populated in `ClientExtensions` |
| `0x0015` (21) | `padding` (RFC 7685) | Conditional (if CH 256–511 B; usually absent when PQ share pushes CH >1700 B) | **ABSENT** | Not implemented in `ClientExtensions` |
| `0x0017` (23) | `extended_master_secret` | Present (0-byte payload) | Present (0-byte payload) | Identical (`hs.rs:232`) |
| `0x001b` (27) | `compress_certificate` (RFC 8879) | **Present** (`02 00 02` = Brotli) | **ABSENT** (feature-gated off) | `rustls` supports it (`hs.rs:338`, `compress.rs:50-57`), but Servo omits `rustls/brotli` |
| `0x0023` (35) | `session_ticket` (RFC 5077) | Present (empty on initial CH) | Present (empty on initial CH; **omitted** on TLS 1.3 resumption per `hs.rs:568-609`) | Minor resumption diff: Chrome still emits empty `0x0023` on some TLS 1.3 resumptions |
| `0x0029` (41) | `pre_shared_key` | Present strictly last on TLS 1.3 resumption | Present strictly last on TLS 1.3 resumption | Same behavior (`hs.rs:608`, `handshake.rs:1057`) |
| `0x002b` (43) | `supported_versions` | `[GREASE, 0x0304, 0x0303]` (6 bytes) | `[0x0304, 0x0303]` (4 bytes) | Missing leading GREASE (`handshake.rs:720-729`) |
| `0x002d` (45) | `psk_key_exchange_modes` | `[0x01]` (`psk_dhe_ke`) | `[0x01]` (`psk_dhe_ke`) | Identical (`hs.rs:324-327`) |
| `0x0033` (51) | `key_share` | `[GREASE (1B 0x00), X25519MLKEM768 (1216B), X25519 (32B)]` | `[X25519 (32B)]` | See §1.6 |
| `0x4469` (17513) / `0x44cd` (17613) | `application_settings` (**ALPS**) | **Present** (`["h2"]`; `0x4469` in Chrome 120–132, `0x44cd` in Chrome 133+) | **ABSENT** | Completely unimplemented in `rustls` |
| `0xfe0d` (65037) | `encrypted_client_hello` (**ECH GREASE**) | **Present** (default since Chrome 117; outer GREASE payload alongside TLS 1.2) | **ABSENT** | `rustls` has `EchMode::Grease`, **but `with_ech()` forces TLS 1.3-only (`builder.rs:31`)** |
| `0xff01` (65281) | `renegotiation_info` | **Present** (`01 00`, empty renegotiated_connection) | **ABSENT** | `rustls` uses SCSV `0x00ff` in `cipher_suites` instead (`hs.rs:393`) |
| `0x?a?a` (last/pre-PSK) | **GREASE #2** | Present (1-byte `0x00` payload, pinned last before padding/PSK) | **ABSENT** | RFC 8701 |

*(Note: Chrome 135+ also began rolling out experimental `trust_anchors` `0xca34` on some platforms; Chrome 120–134 desktop consistently emits the 16 non-GREASE + 2 GREASE extensions above.)*

### 1.6 `supported_groups` (`0x000a`) & `key_share` (`0x0033`)

- **Chrome 131+ (BoringSSL):**
  - `supported_groups`: `[GREASE (0x?a?a), X25519MLKEM768 (0x11ec), X25519 (0x001d), secp256r1 (0x0017), secp384r1 (0x0018)]`
    *(Chrome 124–130 used draft `X25519Kyber768Draft00` `0x6399` in place of `0x11ec`; Chrome 120–123 omitted PQ.)*
  - `key_share`: **3 entries**:
    1. `GREASE` (`0x?a?a`, matching the GREASE group in `supported_groups`, 1-byte `0x00` payload)
    2. `X25519MLKEM768` (`0x11ec`, 1,216 bytes: 1,184-byte ML-KEM-768 encapsulation key + 32-byte X25519 pubkey)
    3. `X25519` (`0x001d`, 32 bytes)
- **Servo (`rustls 0.23.46`, `aws-lc-rs`, NO `prefer-post-quantum`):**
  - `supported_groups` (`src/crypto/aws_lc_rs/mod.rs:254-262`): `[X25519 (0x001d), secp256r1 (0x0017), secp384r1 (0x0018), X25519MLKEM768 (0x11ec)]`
  - `key_share` (`src/client/tls13.rs:306-328` + `src/client/hs.rs:289-315`): **1 entry only**:
    1. `X25519` (`0x001d`, 32 bytes)
  - *Note:* If `X25519MLKEM768` is moved to index 0 (via `prefer-post-quantum` or custom `CryptoProvider::kx_groups`), `rustls 0.23.46` automatically emits **2 shares**: `X25519MLKEM768` (1,216 B, PQ-first layout matching `draft-ietf-tls-ecdhe-mlkem`, `pq/mod.rs:14-24`) + `X25519` (32 B via `hybrid_component()`, `hs.rs:301-311`). Still missing the leading GREASE key share.

### 1.7 `signature_algorithms` (`0x000d`)

`rustls` populates `signature_algorithms` from `config.verifier.supported_verify_schemes()` (`hs.rs:227-231`). In Servo, `CertificateVerificationOverrideVerifier` delegates to `rustls_platform_verifier::Verifier` (or `WebPkiServerVerifier`), both of which return `CRYPTO_PROVIDER_CACHE.signature_verification_algorithms.supported_schemes()` (`rustls-platform-verifier-0.7.1/src/verification/*.rs`, `rustls-0.23.46/src/webpki/verify.rs:87-92`), which maps directly to `SUPPORTED_SIG_ALGS.mapping` (`rustls-0.23.46/src/crypto/aws_lc_rs/mod.rs:184-238`):

| Wire Pos | Chrome 120–135+ (8 schemes) | Servo `rustls 0.23.46` + `aws-lc-rs` (13 schemes) |
|---|---|---|
| 0 | `0x0403` `ecdsa_secp256r1_sha256` | `0x0503` `ECDSA_NISTP384_SHA384` *(P-384 first!)* |
| 1 | `0x0804` `rsa_pss_rsae_sha256` | `0x0403` `ECDSA_NISTP256_SHA256` |
| 2 | `0x0401` `rsa_pkcs1_sha256` | `0x0603` `ECDSA_NISTP521_SHA512` *(non-Chrome)* |
| 3 | `0x0503` `ecdsa_secp384r1_sha384` | `0x0807` `ED25519` *(non-Chrome)* |
| 4 | `0x0805` `rsa_pss_rsae_sha384` | `0x0806` `RSA_PSS_SHA512` *(512→256 reversed!)* |
| 5 | `0x0501` `rsa_pkcs1_sha384` | `0x0805` `RSA_PSS_SHA384` |
| 6 | `0x0806` `rsa_pss_rsae_sha512` | `0x0804` `RSA_PSS_SHA256` |
| 7 | `0x0601` `rsa_pkcs1_sha512` | `0x0601` `RSA_PKCS1_SHA512` |
| 8 | *(absent; older builds had `0x0201` SHA-1)* | `0x0501` `RSA_PKCS1_SHA384` |
| 9 | — | `0x0401` `RSA_PKCS1_SHA256` |
| 10 | — | **`0x0904` `ML_DSA_44`** *(draft PQ sig — huge rustls 0.23.46 tell!)* |
| 11 | — | **`0x0905` `ML_DSA_65`** |
| 12 | — | **`0x0906` `ML_DSA_87`** |

### 1.8 Summary of All 6 BoringSSL GREASE Injection Points vs `rustls`

1. `cipher_suites[0]`: `0x?a?a` — **rustls: none**
2. `extensions[0]`: `0x?a?a` (empty) — **rustls: none**
3. `extensions[last_pre_padding_psk]`: `0x?a?a` (`0x00`) — **rustls: none**
4. `supported_groups[0]`: `0x?a?a` — **rustls: none**
5. `key_share[0]`: same `0x?a?a` as `supported_groups[0]` (`0x00`) — **rustls: none**
6. `supported_versions[0]`: `0x?a?a` — **rustls: none**
*(Plus ECH GREASE extension `0xfe0d` — distinct from RFC 8701 `0x?a?a` values — which Chrome sends on every connection and Servo omits.)*

---

## 2. How Load-Bearing Each Difference Is for Google's Bot Detection

### 2.1 How Modern Edge Fingerprinting (JA4, Cloudflare, GFE) Evaluates ClientHello

Public research on JA4 (FoxIO), Cloudflare Bot Management, Akamai BMP, and Google Front End (GFE) confirms three structural rules about modern TLS bot detection:

1. **Exact-match JA3 is dead; set-based + feature-vector JA4/GFE scoring is live.** Because Chrome (since 106/110), Firefox (partially), and now `rustls 0.23` permute extension order, no modern detector relies on raw extension wire order. Instead, JA4 hashes **(a)** transport/version/SNI/cipher-count/ext-count/ALPN, **(b)** the *sorted* non-GREASE cipher suite set, and **(c)** the *sorted* non-GREASE extension set + *wire-ordered* `signature_algorithms`. First-party edges like GFE go further than JA4: they see the raw BoringSSL/OpenSSL/rustls ClientHello directly (including GREASE presence/count, `supported_groups` order, `key_share` groups/size, and ALPS negotiation) and pass a structured TLS/HTTP2 client classification token down to backend risk engines (like `accounts.google.com`).
2. **Consistency with claimed identity (`User-Agent` / `Sec-CH-UA`) matters far more than "good" TLS.** A `rustls` ClientHello (`t13d1011h2_61a7ad8aa9b6_0d308c48d2a3`) is not inherently malicious — curl/Rust tools send it. What triggers an instant high-confidence bot/impersonation flag is **UA-to-TLS contradiction**: claiming Chrome 120+ (or Firefox 133) while presenting a textbook `rustls` JA4 that belongs to *zero* mainstream consumer browsers. (This matches Feather's own causal A/B comment in `components/net/http_loader.rs:1767`: *"Chrome/Safari UA + rustls TLS = google /sorry"*.)
3. **Why Google rejects *after email entry* at `/v3/signin/rejected` (critical diagnostic clue).**
   - Pure GFE edge blocks (TLS/IP/H2 alone) fire on the *first* GET/POST (`/sorry` captcha or 403).
   - `accounts.google.com` intentionally serves the email-entry page even to flagged TLS fingerprints so that its client-side **BotGuard** (`bg` VM) JavaScript payload executes, collects JS/DOM/engine telemetry, and attaches an encrypted `bgRequest` token to the `lookup` / `identifier` RPC triggered when the user clicks "Next" after entering an email.
   - At that RPC, Google's sign-in risk scorer fuses **GFE transport features** (TLS ClientHello/JA4, H2 SETTINGS/pseudo-headers, QUIC/ALPS) + **BotGuard VM telemetry** + **session/IP/account reputation**.
   - **Implication:** TLS ClientHello is almost certainly a *heavy* negative feature in that fused score, **but the post-email timing is strong evidence that BotGuard's JS-engine telemetry is also in the loop** (see §4).

### 2.2 Load-Bearing Rating of Every ClientHello Diff

| Diff | Rating | Why (JA4 / Cloudflare / GFE Evidence) |
|---|---|---|
| **JA4_b Cipher Suite Set** (10 suites w/ `0x00ff` SCSV, missing 6 legacy Chrome suites) | **ALMOST CERTAINLY CHECKED (Decisive)** | Directly defines JA4_a (`10` vs `15`) and JA4_b (`61a7ad8aa9b6` vs `8daaf6152771`). `0x00ff` SCSV in `cipher_suites` paired with missing `0xff01` immediately rules out BoringSSL/Chrome and NSS/Firefox (both use ext `0xff01`). Impossible to match Chrome's JA4_b without matching the 15-suite set. |
| **JA4_c Extension Set** (11 vs 16 non-GREASE: missing `0x0012` SCT, `0x001b` compress_cert, `0x4469`/`0x44cd` ALPS, `0xfe0d` ECH, `0xff01` reneg_info) | **ALMOST CERTAINLY CHECKED (Decisive)** | Directly defines JA4_a (`11` vs `16`) and JA4_c. **ALPS (`0x4469`/`0x44cd`) is Google's own BoringSSL extension** — GFE literally negotiates ALPS with Chrome on every `accounts.google.com` TCP/H2 connection. A client claiming Chrome 131+ without ALPS, SCT, Brotli cert compression, ECH GREASE, or `renegotiation_info` is 100% distinguishable at GFE on byte 1. |
| **`signature_algorithms` Set & Wire Order** (13 schemes descending + `0x0807` Ed25519 + **`0x0904–0x0906` ML-DSA** vs Chrome's 8 ascending) | **ALMOST CERTAINLY CHECKED (Decisive)** | JA4_c explicitly hashes `signature_algorithms` in **unsorted wire order**! Advertising `ML_DSA_44/65/87` (`0x0904–0x0906`) + `Ed25519` (`0x0807`) + `P-521` (`0x0603`) in descending order (`0503` before `0403`) is a unique `rustls 0.23.46 + aws-lc-rs` signature that no Chrome or Firefox build emits. |
| **Zero RFC 8701 GREASE** (0 of 6 BoringSSL GREASE positions) | **ALMOST CERTAINLY CHECKED (High)** | Note: JA4 strips GREASE values before hashing, **but** Cloudflare Bot Management, Akamai, and GFE all record explicit boolean/count features (`has_grease`, GREASE in cipher/ext/groups/versions/key_share). Every Chrome version since Chrome 55 (2016) emits GREASE in all 6 positions; 0 GREASE with a Chrome UA is an instant non-BoringSSL indicator. |
| **Cipher Suite Wire Order** (`0x1302` AES-256 first vs Chrome's `0x1301` AES-128 first) | **LIKELY CHECKED (Medium–High)** | Ignored by JA4_b (which sorts ciphers), **but** checked by GFE/Cloudflare custom TLS classifiers and legacy JA3. AES-256-first + ECDSA-grouped-before-RSA is a classic `rustls` tell (BoringSSL puts `0x1301` first on AES-NI hardware). |
| **`supported_groups` Order & `key_share` PQ Hybrid** (`X25519` 32B only vs `[GREASE, X25519MLKEM768 (1216B), X25519 (32B)]`) | **LIKELY CHECKED (Medium–High)** | Not in JA4, **but** GFE explicitly monitors PQ adoption (`X25519MLKEM768` rolled out to 100% of desktop Chrome 131+ on Google properties). Offering `0x11ec` in `supported_groups` *after* `X25519` without a PQ key share (and ~320 B ClientHello vs ~1,750 B) is uniquely `rustls` without `prefer-post-quantum`. |
| **Extension Wire Ordering** (Permuted) | **PROBABLY IGNORED (Already parity)** | Chrome 110+ and `rustls 0.23.46` both randomize extension order per connection. One subtle caveat: BoringSSL pins GREASE #1 first and GREASE #2 last before PSK/padding, whereas `rustls` has no GREASE anchors. |
| **ALPN (`["h2", "http/1.1"]`)** | **CHECKED — ALREADY MATCHES** | Matches Chrome on HTTPS (`h2` first, `http/1.1` second) and WebSockets (`http/1.1`). |
| **Record/Handshake Version, 32-byte Session ID, OCSP `status_request`, `ec_point_formats`, `extended_master_secret`, `psk_key_exchange_modes`** | **CHECKED — ALREADY MATCH** | Wire-identical between `rustls 0.23.46` and BoringSSL. |
| **TLS 1.3 Resumption `session_ticket` (`0x0023`) omission & `padding` (`0x0015`)** | **PROBABLY IGNORED / LOW** | Secondary on first-contact sign-in connections; `padding` is usually omitted anyway once PQ key share exceeds 512 bytes. |

---

## 3. Implementation Options for Servo, Ranked

### 3.0 Architectural Audit: How Deep Does `rustls` Actually Reach in Servo?

A key finding from grepping the entire Servo workspace is that **Servo's TLS backend is surprisingly well-encapsulated**:

- **HTTP/HTTPS client (`components/net/connector.rs`):**
  - `create_tls_config()` (lines 375–391) builds `TlsConfig` (`pub type TlsConfig = rustls::ClientConfig;`).
  - `create_http_client()` (lines 678–702) wraps `ProxyConnector` with `hyper_rustls::HttpsConnectorBuilder` and wraps that in `InstrumentedConnector<ProxyConnector>` to extract `TlsHandshakeInfo` (lines 146–182) into `Connected::extra()`.
  - `CertificateVerificationOverrideVerifier` (lines 461–591) wraps `rustls_platform_verifier::Verifier` (or `WebPkiServerVerifier` on Android / `network_use_webpki_roots`), adding `ignore_certificate_errors` and `CertificateErrorOverrideManager` (per-cert exceptions + storing failing certs by host).
- **WebSockets (`components/net/websocket_loader.rs:34, 316, 343, 361` & `components/net/http_loader.rs:2535-2548`):**
  - Uses `tokio_rustls::TlsConnector` passed to `async_tungstenite::tokio::client_async_tls_with_connector_and_config`.
- **Shared IPC / DevTools types (`components/shared/net/lib.rs:30-31, 454-530` & `components/net/http_loader.rs:535-568`):**
  - `ServoProtocolVersion(ProtocolVersion)`, `ServoCipherSuite(CipherSuite)`, `ServoNamedGroup(NamedGroup)` are thin newtypes that serialize via `FromInto<u16>`! They only use `rustls` as a `u16` enum/name lookup — replacing them with `u16` or mapping from BoringSSL cipher/version/group IDs does **not** require changing IPC schemas or DevTools (`components/devtools/actors/network_event.rs:298`).
  - `CertificateDer<'static>` (`rustls-pki-types`) is just a DER byte wrapper and can stay unchanged even without `rustls`.
- **Test server (`components/net/test_util.rs:193`):** Uses `rustls::ServerConfig` + `tokio_rustls::TlsAcceptor` for local unit tests — completely independent of the client connector and does not need to be touched.
- **`aws-lc-rs` reach (`components/net/Cargo.toml:20,26`, `components/servo/Cargo.toml:41`, `ports/servoshell/lib.rs:45`):**
  - **Crucial finding:** `aws-lc-rs` / `aws-lc-sys` is ONLY used as `rustls`'s crypto provider in Servo (not by WebCrypto or `mozjs`). That eliminates the worst C symbol-collision hazard (`aws-lc-sys` vs `boring-sys`) *if* `rustls/aws-lc-rs` is switched off or replaced.

---

### Ranked Options (Ordered by Engineering ROI & Realism)

#### Rank 1 (Short-Term / Pre-Commit Gate): **Option (d) — Local TLS-Terminating Proxy *strictly as a 0.5-day A/B Diagnostic*, NOT as a Shipping Architecture**

- **Technical reality on "rewriting ClientHello":** You **cannot** rewrite a TLS 1.3 ClientHello in transit without terminating TLS. In TLS 1.3 (RFC 8446 §4.4.1–4.4.4), the server's `CertificateVerify` signature and both sides' `Finished` MACs are computed over the exact `Transcript-Hash(ClientHello || ServerHello || ...)`. Mutating a single byte of `rustls`'s ClientHello on the wire causes immediate handshake failure (`decrypt_error` / `bad_record_mac`).
- **What actually works:** A full **local MITM TLS-terminating proxy** (e.g., a ~80-line Go `uTLS` / `utls.HelloChrome_133` + `net/http2` Chrome-SETTINGS proxy, or `boring`-backed Rust proxy) running on `127.0.0.1`, wired into Servo via Servo's *already-implemented* `network_https_proxy_uri` (`components/net/connector.rs:632`) + `--ignore-certificate-errors` (or `CACertificates::Override` with a local CA).
- **Why this is terrible for shipping Feather:**
  - Ships a second networking daemon + local MITM CA (security liability, OS firewall prompts, broken certificate pinning / DevTools `TlsSecurityInfo` sees the proxy's synthetic cert instead of Google's, double TLS crypto overhead, WebSocket tunneling edge cases, breaks corporate proxies).
- **Why this is Rank 1 *right now* (as a 0.5-day experiment):**
  - Before spending 2–3 weeks replacing Servo's TLS stack, routing Feather through a local BoringSSL/uTLS proxy against `accounts.google.com` **proves or disproves causality in 1 hour**.
  - Specifically, you can A/B test:
    1. Chrome UA + Chrome JS surface + **true Chrome 133 BoringSSL/uTLS TLS + Chrome H2** → does `/v3/signin/rejected` clear?
    2. Firefox 133 UA + clean SpiderMonkey JS (no `userAgentData`) + **true Firefox 133 NSS/uTLS TLS + Firefox H2** → does `/v3/signin/rejected` clear?
  - If **neither** clears `/v3/signin/rejected`, you immediately saved 2–3 weeks of BoringSSL integration work and proved BotGuard/JS/DOM/IP is the blocking layer.

---

#### Rank 2 (Best Shipping Path *IF* Option (d) A/B Proves TLS Is Decisive): **Option (c) — Swapping Servo's Client TLS Backend to BoringSSL (`boring` + `tokio-boring` + `hyper-boring`)**

- **Why BoringSSL (not OpenSSL):**
  - BoringSSL **is** Chrome's actual TLS library. It natively implements every single Chrome ClientHello feature that `rustls` lacks: RFC 8701 GREASE in all 6 positions (`SSL_CTX_set_grease_enabled`), extension permutation (`SSL_CTX_set_permute_extensions`), Brotli certificate compression (`SSL_CTX_add_cert_compression_alg`), SCT (`SSL_CTX_enable_signed_cert_timestamps`), OCSP stapling (`SSL_CTX_enable_ocsp_stapling`), `renegotiation_info` (`0xff01`), **real ALPS (`0x44cd` / `0x4469`) negotiation** (`SSL_set_alps_use_new_codepoint` + `SSL_add_application_settings`), ECH GREASE alongside TLS 1.2, `X25519MLKEM768` hybrid key shares, and Chrome's exact 15 cipher suites (including legacy TLS 1.2 suites).
  - OpenSSL (`openssl` / `hyper-openssl`) is a **strictly worse choice** for the same invasiveness cost: stock OpenSSL lacks native GREASE, extension permutation, ALPS, and Chrome's exact BoringSSL wire quirks.
- **Ecosystem compatibility with Servo's `hyper 1.12` / `hyper-util 0.1.21`:**
  - Cloudflare's `boring` v5.x + `tokio-boring` v5.x + `hyper-boring` v5.x explicitly target **Hyper 1.0+ and `hyper-util 0.1`**. (Also worth evaluating `boring2`/`tokio-boring2`/`wreq-util` forks which expose newer BoringSSL Chrome 133+ knobs like `alps_use_new_codepoint` and `X25519MLKEM768` if upstream `boring` lags on a specific flag.)
- **Exact invasiveness in Servo (`components/net`):**
  1. **Connector replacement (`components/net/connector.rs`):** Moderate, well-localized (~300–500 LOC). Replace `HyperRustlsHttpsConnector<ProxyConnector>` with `hyper_boring::HttpsConnector<ProxyConnector>` (or a thin custom `tower::Service<Destination>` calling `tokio_boring::connect` over `ProxyConnector`). Update `InstrumentedStream` to read `protocol_version()`, `current_cipher()`, negotiated group, ALPN, and `peer_cert_chain()` from `tokio_boring::SslStream`.
  2. **Chrome-profile tuning on `SslConnectorBuilder`:** **Important gotcha** — default BoringSSL does *not* emit Chrome's ClientHello out of the box! You must explicitly configure:
     - `set_grease_enabled(true)` + `set_permute_extensions(true)`
     - Cipher list matching Chrome's 15 suites + TLS 1.3 defaults (`set_cipher_list`)
     - `set_curves_list("X25519MLKEM768:X25519:P-256:P-384")` (or `X25519:P-256:P-384` fallback)
     - `set_sigalgs_list("ecdsa_secp256r1_sha256:rsa_pss_rsae_sha256:rsa_pkcs1_sha256:ecdsa_secp384r1_sha384:rsa_pss_rsae_sha384:rsa_pkcs1_sha384:rsa_pss_rsae_sha512:rsa_pkcs1_sha512")`
     - Brotli cert decompression callback (reusing Servo's existing `brotli` crate), SCT, OCSP, ECH GREASE, ALPS (`h2` empty settings, new codepoint `0x44cd`), ALPN (`\x02h2\x08http/1.1`).
  3. **Certificate verification & overrides (`components/net/connector.rs:461-591`):** Non-trivial (~250–400 LOC). `rustls-platform-verifier` only implements `rustls::ServerCertVerifier`. With BoringSSL you must either:
     - Load OS trust roots (`rustls-native-certs` / `webpki-roots` / `openssl-probe`) into `X509StoreBuilder` + add `CACertificates::Override`, AND attach a custom verify callback (`set_custom_verify_callback` / `set_verify_callback`) to preserve `ignore_certificate_errors` and `CertificateErrorOverrideManager` (recording failing leaf DER into `certificates_failing_to_verify` and permitting `overrides`), OR
     - Delegate BoringSSL's `SSL_CTX_set_custom_verify` directly to `rustls-platform-verifier`'s OS-native verification (feasible on macOS/Windows/Linux, avoids losing OS AIA/revocation checks, though requires bridging `CertificateDer`).
  4. **WebSockets (`components/net/websocket_loader.rs`):** Moderate (~100–150 LOC). `async-tungstenite` does not have a built-in `tokio-boring` feature, so you perform `tokio_boring::connect` manually on the `TcpStream` (with ALPN `http/1.1`) and hand the resulting `SslStream` to `async_tungstenite::tokio::client_async_with_config` (which accepts any `AsyncRead + AsyncWrite + Unpin`).
  5. **Shared types (`components/shared/net/lib.rs:454-510`):** Small (~50 LOC). Replace `rustls::{ProtocolVersion, CipherSuite, NamedGroup}` fields with `u16` (or retain `rustls` purely as a tiny non-crypto type dep — though dropping `aws-lc-rs` completely is cleaner).
  6. **Build system & C/C++ toolchain hazard (BIGGEST practical friction):**
     - `boring-sys` compiles Google's BoringSSL from C/C++/ASM via **CMake + Ninja + Perl/Go + `bindgen` (libclang)** across Linux, macOS, Windows (MSVC), and Android if targeted.
     - **Symbol collision warning:** BoringSSL and `aws-lc-sys` share identical C symbol names (`SSL_*`, `EVP_*`, `X509_*`, `CRYPTO_*`). You **must** disable `aws-lc-rs` across the entire Servo build (remove `rustls/aws-lc-rs`, switch `components/net/test_util.rs` test server to `ring` or `boring`) OR enable `boring-sys`'s `prefix-symbols` feature. We verified via `grep` that `aws-lc-rs` is *not* used outside `rustls`/`net`/`servoshell`, so removing `aws-lc-rs` is cleanly possible.
     - **Downstream maintenance:** Tracking Chrome's BoringSSL updates (e.g., ALPS `17513→17613`, Kyber→ML-KEM, future `trust_anchors`) still requires periodic `boring` + config bumps every 6–12 months, though far less work than re-implementing TLS extensions in Rust.

---

#### Rank 3 (Viable Strategic Alternative): **Option (e) — Accepting the Boundary (with OAuth/System-Browser Handoff or Firefox-Aligned Strategy)**

- **Why this ranks ahead of patching `rustls`:**
  - Google's `/v3/signin/rejected` wall is **not a bug** — it is an intentional policy that also blocks GNOME Web (WebKitGTK), Ladybird, Falkon, Qutebrowser, and unmodified Firefox forks/embedded WebViews. Even after matching Chrome's TLS ClientHello byte-for-byte, Google retains multiple orthogonal detectors (HTTP/2 framing, HTTP/3 QUIC, `Sec-CH-UA*`, **BotGuard detecting SpiderMonkey vs V8**, missing Chromium binary/TPM/DBSC attestation).
  - Entering an arms race to impersonate Chrome inside a non-Chromium, SpiderMonkey-based browser is an ongoing maintenance treadmill: every 2–4 Chrome releases shifts JA4 (Chrome 124 Kyber → Chrome 131 ML-KEM → Chrome 133 ALPS `17613` → Chrome 135+ `trust_anchors`).
  - **Practical UX mitigation if accepting the boundary:** For native desktop browser shells like Feather, many independent browsers either (a) document Google Sign-In as a known upstream Google gatekeeping limitation, or (b) offer a "Sign in with system browser / passkey / cookie import" flow or isolate Google auth surfaces, rather than distorting the entire browser's TLS stack and build pipeline.
  - **Alternative non-impersonation angle worth testing in Option (d):** Feather already uses **SpiderMonkey** (Firefox's JS engine) and `h2` already uses **Firefox's HTTP/2 pseudo-header order (`m,s,a,p`)**! If Google allows clean Firefox logins without Chrome attestation, aligning to **Firefox** (NSS or BoringSSL-configured-as-Firefox + Firefox UA + *removing* Chrome-only JS shims like `userAgentData` on Google) is vastly more internally consistent than pretending SpiderMonkey is V8/Chrome.

---

#### Rank 4 (High Maintenance, Fragile, Hidden Protocol Traps): **Option (b) — uTLS-Style Explicit Fingerprint / Forked `rustls` (e.g. `craftls` or Internal Patch)**

- **Upstream `rustls` state:**
  - Long-standing issues — `#357` (*RFC 8701 GREASE*) and `#1932` (*Customize ClientHello message / fingerprinting*) — remain **unimplemented / explicitly out-of-scope** upstream. The `rustls` maintainers have consistently declined turning `rustls` into a browser-impersonation library, prioritizing minimal attack surface, strict RFC compliance, and zero legacy/weak ciphers (CBC, static RSA).
  - Upstream *did* add extension order randomization (`order_seed`, shipped in 0.23), RFC 8879 certificate compression (`cert_decompressors`), `X25519MLKEM768` (`prefer-post-quantum`), and `EchMode::Grease` — all for protocol/anti-ossification reasons, **not** fingerprint control.
- **Third-party `rustls` forks (`craftls`, etc.):**
  - Community forks like `craftls` exist as drop-in `[patch.crates-io]` experiments adding RFC 8701 GREASE, padding, and profile structs on top of `rustls`. However, they are small/unofficial, tend to lag upstream `rustls` security releases, and **still hit three hard protocol walls** when impersonating Chrome against Google:
    1. **ALPS (`0x44cd` / `0x4469`) is NOT a cosmetic dummy extension!** Unlike GREASE or SCT, **Google's GFE actively negotiates ALPS when a client advertises `0x44cd`/`0x4469`** and returns an `application_settings` extension inside TLS 1.3 `EncryptedExtensions` (`ServerExtensions`). In `rustls-0.23.46/src/client/tls13.rs`, receiving an unexpected extension in `EncryptedExtensions` (or failing to handle ALPS framing/peer settings) triggers an immediate fatal alert (`PeerMisbehaved::UnsolicitedEncryptedExtension`) unless you implement real ALPS parsing and state-machine support in `rustls`!
    2. **Chrome's 6 legacy TLS 1.2 cipher suites (`c013, c014, 009c, 009d, 002f, 0035`):** To match Chrome's JA4_b (`8daaf6152771`), you must advertise 6 cipher IDs that `rustls` cannot actually negotiate. Against Google (which always selects TLS 1.3 `0x1301`), advertising dummy wire IDs works — *until* a user visits an old TLS 1.2-only site that picks `0xc013` and the handshake explodes with `InappropriateHandshakeMessage` / unsupported suite!
    3. **ECH GREASE (`0xfe0d`) + TLS 1.2 coexistence:** Requires patching `rustls`'s `builder.rs:31` and `hs.rs:204` (`forbids_tls12`) so ECH GREASE can be sent while still offering TLS 1.2 in `supported_versions` and `cipher_suites`.
- **Verdict on Option (b):** Maintaining a custom security-critical TLS library fork (~600–1,000 LOC of non-trivial state-machine patches + rebasing on every `rustls` CVE release) to imperfectly imitate BoringSSL is strictly worse than just linking BoringSSL (Option c).

---

#### Rank 5 (Insufficient — Hard API Ceiling): **Option (a) — Upstream `rustls 0.23.46` Config Tuning**

Auditing every public field and builder method in `rustls-0.23.46/src/client/client_conn.rs`, `builder.rs`, and `crypto/mod.rs` shows **exactly what CAN and CANNOT be tuned today** with zero forks:

| Parameter | Controllable in `rustls 0.23.46` API? | Exact Mechanism | Remaining Gap vs Chrome |
|---|---|---|---|
| **Cipher suite order (among the 9 supported suites)** | **YES** | Build custom `CryptoProvider` cloning `aws_lc_rs::default_provider()`, reorder `cipher_suites` to `[1301, 1302, 1303, c02b, c02f, c02c, c030, cca9, cca8]`, pass to `ClientConfig::builder_with_provider()` | Still only **10 suites** (`0x00ff` SCSV hardcoded in `hs.rs:393`); **cannot** add Chrome's 6 legacy suites or leading GREASE. JA4_a stays `10`, JA4_b stays `61a7ad8aa9b6` (unchanged!). |
| **`supported_groups` order & PQ `key_share`** | **YES** | Enable `rustls/prefer-post-quantum` (or reorder `provider.kx_groups` to `[X25519MLKEM768, X25519, SECP256R1, SECP384R1]`). Automatically emits both `X25519MLKEM768` (1216B) + `X25519` (32B) key shares (`hs.rs:301-311`)! | Still missing leading GREASE group and leading GREASE key share. |
| **`compress_certificate` (`0x001b`, Brotli)** | **YES** | Enable `rustls/brotli` feature in `Cargo.toml` (or implement `CertDecompressor` using existing `brotli` dep and set `config.cert_decompressors`). | Adds 1 of the 5 missing extensions (`11 → 12`). |
| **`signature_algorithms` (`0x000d`) list & order** | **YES** | In `CertificateVerificationOverrideVerifier::supported_verify_schemes()` (`components/net/connector.rs:550`), return Chrome's exact 8 schemes in Chrome's ascending order (`[0403, 0804, 0401, 0503, 0805, 0501, 0806, 0601]`), dropping `P-521`, `Ed25519`, and **`ML_DSA_44/65/87`**! (Still verifies any RSA/ECDSA cert via `main_verifier`; only blocks rare Ed25519 leaf certs.) | **Best low-hanging fruit in `rustls`** — closes the signature-scheme tell completely! |
| **ALPN** | **YES** | `config.alpn_protocols` (already `["h2", "http/1.1"]` via `hyper-rustls`). | Already matches. |
| **ECH GREASE (`0xfe0d`)** | **TRAP / NO** | `ClientConfig::builder_with_provider(...).with_ech(EchMode::Grease(...))` exists, **but `builder.rs:31` hardcodes `with_protocol_versions(&[&TLS13])`**, stripping TLS 1.2 completely (`cipher_suites` drops to 3 suites, `session_ticket` drops, TLS 1.2 sites break!). | Unusable for Chrome parity. |
| **RFC 8701 GREASE (all 6 positions)** | **NO** | No API exists anywhere in `rustls 0.23.46`. | Hard wall. |
| **Missing extensions: `0x0012` SCT, `0x44cd` ALPS, `0xff01` `renegotiation_info`, `0x0015` padding** | **NO** | `ClientExtensions` (`msgs/handshake.rs:879`) has no fields/hooks for SCT, ALPS, or padding; `hs.rs:393` hardcodes `0x00ff` SCSV instead of `0xff01`. | Hard wall. |

**Best-case JA4 achievable with pure `rustls 0.23.46` tuning:**
- `JA4_a`: `t13d1012h2` (still `10` ciphers vs `15`, `12` exts vs `16`)
- `JA4_b`: `61a7ad8aa9b6` (**literally identical to untuned `rustls`** because JA4_b sorts ciphers!)
- `JA4_c`: Still missing `0012, 44cd, fe0d, ff01`, still 0 GREASE.
- **Conclusion:** Option (a) is worth doing *only* as general hygiene (`prefer-post-quantum` + `rustls/brotli` are good browser defaults anyway), **not** as a solution to Google Sign-In rejection. It will still classify immediately as `rustls` at GFE and Cloudflare.

---

## 4. Concrete Verdict, Effort Estimate & Honest Probability Assessment

### 4.1 Days vs. Weeks / Invasiveness

- **Closing the TLS ClientHello gap to Chrome parity is NOT lane-implementable in days with upstream `rustls`.** Tuning `rustls 0.23.46` takes ~0.5 days and hits a hard cryptographic/API wall: zero GREASE, unchanged `JA4_b`, missing SCT/ALPS/ECH-with-TLS1.2/`renegotiation_info`.
- **Closing the TLS ClientHello gap properly in Servo (Option c — BoringSSL via `boring`/`tokio-boring`/`hyper-boring`) is a 1.5–3 week project — moderately invasive in build/packaging, cleanly bounded in Rust architecture:**
  - *Rust code surface:* **Localized (~700–1,100 LOC)** across `components/net/connector.rs`, `components/net/websocket_loader.rs`, `components/net/http_loader.rs`, `components/shared/net/lib.rs`, and `components/net/Cargo.toml`. Because `hyper-boring` v5 supports `hyper 1.x`/`hyper-util 0.1` and `InstrumentedConnector` already encapsulates TLS extraction, the rest of Servo (`script`, `layout`, `constellation`, `devtools`) barely changes.
  - *Hidden time sinks (why 1.5–3 weeks, not 2–3 days):*
    1. **Cross-platform `boring-sys` build integration** (CMake, Ninja, Perl/Go, `bindgen`/libclang on Linux/macOS/Windows CI + removing `aws-lc-rs` cleanly to prevent C symbol collisions with `aws-lc-sys`).
    2. **Preserving Servo's certificate verification contract** (`rustls-platform-verifier` OS roots + `CACertificates::Override` + `CertificateErrorOverrideManager` + `ignore_certificate_errors` + WPT test compatibility).
    3. **Tuning BoringSSL to exact Chrome 133+ parity** (GREASE, extension permutation, Brotli cert compression, ALPS `0x44cd`, ECH GREASE, `X25519MLKEM768`, SCT, OCSP, sigalgs, ciphers) and verifying live packet captures against `tls.peet.ws` / Wireshark.

| Path | Engineering Effort | Architectural Invasiveness | Closes TLS JA4 Gap? | Honest Probability of Passing `accounts.google.com` |
|---|---|---|---|---|
| **Option (a): `rustls 0.23` tuning** | 0.5 day | Trivial | **No** (`t13d1012h2`, 0 GREASE, no ALPS/SCT/ECH/`ff01`) | **~5–10%** (virtually certain to still fail) |
| **Option (b): Forked `rustls` / `craftls`** | 1–2 weeks + permanent CVE rebase tax | High risk (custom TLS state machine, ALPS `EncryptedExtensions` & dummy CBC hazards) | Partial / fragile | **~15–25%** (breaks or lags Chrome quickly) |
| **Option (c): BoringSSL swap (`hyper-boring`) — TLS only** | **1.5–3 weeks** | Moderate (localized to `components/net` + C/C++ build deps) | **Yes (100% Chrome TLS parity)** | **~15–30% on TLS alone** (see §4.2!) |
| **Option (c) + H2/Header alignment (`h2` pseudo-header order, SETTINGS, `Sec-CH-UA*`)** | **2.5–4 weeks** | Moderate + fork/patch `h2` | **Yes (TLS + H2 + Headers)** | **~35–55%** (bounded by BotGuard JS/SpiderMonkey risk) |
| **Option (d): Local uTLS/BoringSSL proxy *as A/B diagnostic*** | **0.5–1 day** | **Zero Servo code changes** (uses existing `network_https_proxy_uri`) | **Yes (for experiment)** | **Diagnostic gate — measures exact pass/fail before spending weeks** |
| **Option (e): Accept boundary (or system-browser OAuth handoff)** | 0–2 days | None / UI-only | N/A | **100%** (via system browser handoff) or documented limitation |

### 4.2 Why TLS Parity Alone Only Has a ~15–30% Chance (Non-TLS Signals Still Firing in Servo)

Even if Servo emitted a **byte-for-byte identical Chrome 133 BoringSSL ClientHello tomorrow**, **four independent signals remain exposed** on `accounts.google.com` right now:

1. **HTTP/2 Fingerprint (`h2 0.4.20`):**
   - Feather tuned `MAX_HEADER_LIST_SIZE`, `INITIAL_WINDOW_SIZE`, and connection `WINDOW_UPDATE` in `components/net/connector.rs:49-53, 689-691`, **but**:
   - `h2-0.4.20/src/frame/headers.rs:719-735` hardcodes pseudo-header order as **`:method, :scheme, :authority, :path` (`m,s,a,p`)** — which is **Firefox's** order! Chrome sends **`:method, :authority, :scheme, :path` (`m,a,s,p`)**.
   - Servo does not advertise Chrome's `SETTINGS_HEADER_TABLE_SIZE = 65536` or `SETTINGS_ENABLE_PUSH = 0` (`h2` omits unset settings in `frame/settings.rs:229-255`), and does not support HTTP/3 (QUIC), which Chrome upgrades to on Google properties via `Alt-Svc`.
2. **Missing Client Hints (`Sec-CH-UA*`) & `FEATHER_HONEST_UA_HOSTS` Mismatch:**
   - Grep across `components/net/` confirms Servo sends **zero** `Sec-CH-UA`, `Sec-CH-UA-Mobile`, or `Sec-CH-UA-Platform` HTTP headers — Chrome sends all three on every `https://accounts.google.com` request.
   - Unless `FEATHER_HONEST_UA_HOSTS` was explicitly cleared in your test run, `components/net/http_loader.rs:1779-1806` sends a **Firefox 133 HTTP `User-Agent`** to `accounts.google.com` while the JS shim advertises Chrome (`userAgentData`, `vendor`). That cross-layer contradiction is an instant fail.
3. **BotGuard (`bg`) JS Engine Detection (SpiderMonkey vs. V8) — the Elephant in the Room:**
   - The fact that rejection happens **after email entry at `/v3/signin/rejected`** (not at initial GET `/sorry`) strongly implicates Google's **BotGuard** JS challenge payload.
   - Surface properties (`navigator.userAgentData`, `webdriver=false`, `pdfViewerEnabled`, `vendor`) are only the shallowest checks. BotGuard probes **engine-level artifacts** where Servo's **SpiderMonkey** engine diverges fundamentally from Chrome's **V8**:
     - `Error.prototype.stack` syntax (`fn@url:line:col` in SpiderMonkey vs `at fn (url:line:col)` in V8)
     - `Function.prototype.toString()` formatting, native-code getter descriptors, and `Object.getOwnPropertyNames(window)` / missing `window.chrome` internals (`chrome.runtime`, `chrome.loadTimes`, `chrome.csi`)
     - Math/transcendental floating-point precision differences (`Math.tan(-1e300)`, `Math.sinh`, etc. differ between SpiderMonkey/fdlibm and V8)
     - Canvas/WebGL renderer strings, Servo's WebRender/GPU rendering quirks, `Intl` formatting, and missing/stubbed Web APIs.
   - **A browser claiming to be Chrome (UA + Chrome TLS) while running SpiderMonkey inside BotGuard is a textbook high-confidence impersonation tell** — the exact pattern WebKitGTK/Epiphany and Ladybird hit on `accounts.google.com`.
4. **Sticky Rejection Cookies & Session Cold-Start:**
   - Once `accounts.google.com` flags a browser profile/cookie jar, it sets rejection markers that short-circuit subsequent retries even after fixing headers/TLS; any test must start from a clean cookie/storage state on a clean residential IP.

### 4.3 Recommended Cheapest Path With Realistic Odds

**Do NOT commit 2–3 weeks to a BoringSSL swap blind.** Follow a strict **measure-first two-stage gate**:

1. **Stage 0 (0.5–1 day, zero Servo changes): Run the Option (d) Local Proxy Causal A/B.**
   - Stand up a minimal local TLS-terminating proxy using Go `uTLS` (`HelloChrome_133` + Chrome H2 settings/pseudo-header order `m,a,s,p` + `Sec-CH-UA*` headers, and a second config with `HelloFirefox_133` + Firefox H2).
   - Point Feather at it via `network_https_proxy_uri` + `--ignore-certificate-errors` on a fresh profile/cookie jar and test **two profiles** against `accounts.google.com`:
     - **Profile A (Chrome-aligned):** Chrome UA + Chrome JS surface + Chrome 133 TLS/H2/Sec-CH-UA via proxy.
     - **Profile B (Firefox-aligned — often overlooked!):** Firefox 133 UA + **remove Chrome-only JS shims** (`userAgentData`, `vendor="Google Inc."`) so SpiderMonkey naturally looks like Firefox + Firefox 133 TLS/H2 via proxy.
   - **Decision matrix from that 1-day test:**
     - **If Profile A passes:** TLS + H2 was indeed decisive! Proceed with **Option (c) (`hyper-boring` Chrome profile)** + small `h2` pseudo-header/`Sec-CH-UA` patches (~2.5–3.5 weeks total, high confidence because causality is already proven).
     - **If Profile B passes (and Profile A fails):** BotGuard caught SpiderMonkey-claiming-to-be-Chrome, while accepting SpiderMonkey-as-Firefox! That is a **huge win**: `h2` already uses Firefox's `m,s,a,p` order, Firefox needs no `Sec-CH-UA`, and BoringSSL (or NSS) configured to match Firefox's ClientHello (no ALPS!) is *simpler* and far more durable than impersonating Chrome.
     - **If BOTH Profile A and Profile B still hit `/v3/signin/rejected`:** You just proved in 1 day that TLS ClientHello is **not sufficient** — BotGuard is rejecting Servo's SpiderMonkey/DOM/WebGL/behavioral footprint. **Stop immediately and take Option (e)** (accept the boundary / system-browser OAuth handoff), saving 3+ weeks of invasive TLS churn that would not have fixed Google Sign-In.
