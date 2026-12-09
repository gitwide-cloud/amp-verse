# Android event timing JNI adapter research

Verified 2026-12-08. Research only; no adapter build, device scheduling, or Android acceptance is claimed. Local inspection: `amp-dj-policy` has only serde dependencies, primitive JNI exports in `src/lib.rs`, and `source_timing::{Alignment, SourceClock}`. Keep the original scalar/periodic branch unchanged. Identity, preparation review, and audio scheduling remain host responsibilities.

## Dependency and entry point

Current stable **jni 0.22.4**, released 2026-03-16, replaces the old 0.21 environment API. Its native parameter is `EnvUnowned<'caller>`; acquire `Env` through `with_env`, then resolve the outcome through an error policy. Do not copy a JNI function table, manually index it, or dereference Java pointers. [Release](https://github.com/jni-rs/jni-rs/releases/tag/v0.22.4), [migration guide](https://github.com/jni-rs/jni-rs/blob/v0.22.4/crates/jni/docs/0.22-MIGRATION.md).

Recommended manifest addition:

```toml
[target.'cfg(target_os = "android")'.dependencies]
jni = { version = "=0.22.4", default-features = false }
```

Keep all imports/exports behind `#[cfg(target_os = "android")]`. Defaults are already empty; do not enable `invocation` (embedding a JVM). The crate is `MIT OR Apache-2.0`, Rust minimum 1.85.0, edition 2024. Preserve the selected license/notice and audit the resolved lockfile's transitive licenses during packaging. Normal dependencies include JNI bindings/macros, encoding, errors, logging and parsing utilities; no audio analysis/model/codec dependency is required. [Crate manifest](https://github.com/jni-rs/jni-rs/blob/v0.22.4/crates/jni/Cargo.toml), [workspace manifest](https://github.com/jni-rs/jni-rs/blob/v0.22.4/Cargo.toml), [license](https://docs.rs/crate/jni/0.22.4).

## Smallest suitable boundary

Recommendation: one synchronous control-path call using typed `double[]` inputs plus scalar mode/rates/anchors; return a small fixed-layout `double[]` result. Use strings only for bounded diagnostics/protocol identifiers if necessary. Copy observed event coordinates to owned Rust vectors before policy evaluation. No retained Java references, callbacks, native worker, direct-buffer ownership, polling, or hidden fallback.

Proposal for explicit limits (product choices, not JNI limits): at most 65,536 doubles **total across all input arrays** (512 KiB), at most 16 output doubles, and at most 4,096 UTF-16 code units per input string. Inspect every array length and the checked sum before allocating/copying any array. Cap rejection must be visible; never truncate or replace events with display BPM. Validate finite values, paired lengths, strict time ordering, usable intervals, enums and anchors independently of host identity checks. The host must keep each input immutable during the call. Choose lower limits if actual fixtures support them.

Exact 0.22.4 array APIs are `array.len(env) -> Result<usize>`, `array.get_region(env, 0, &mut values)`, `JDoubleArray::new(env, n)`, and `array.set_region(env, 0, &values)`. `JDoubleArray` aliases `JPrimitiveArray<jdouble>`. Avoid deprecated `Env::get_double_array_region`. Region copies avoid get/release pinning bookkeeping, as Android recommends for copying. [Pinned array source](https://github.com/jni-rs/jni-rs/blob/v0.22.4/crates/jni/src/objects/jprimitive_array.rs), [Android region guidance](https://developer.android.com/ndk/guides/jni-tips#region_calls).

Illustrative helper using those signatures (not compiled here; apply aggregate validation before calling):

```rust
fn copy_events(
    env: &jni::Env<'_>,
    input: &jni::objects::JDoubleArray<'_>,
) -> Result<Vec<f64>, Box<dyn std::error::Error>> {
    let n = input.len(env)?; // null is an error
    if n > 65_536 {
        return Err(std::io::Error::other("event array exceeds limit").into());
    }
    let mut values = vec![0.0; n];
    input.get_region(env, 0, &mut values)?;
    Ok(values)
}
```

For bounded strings, first use `input.as_char_sequence().length(env)?`, reject negative/over-limit length, then `input.try_to_string(env)?`. Use `JString::from_str(env, diagnostic)?` for output; bound diagnostics before construction. These wrappers handle JNI modified UTF-8; arbitrary Rust UTF-8 must not be handed to raw `NewStringUTF`. [JCharSequence length](https://docs.rs/jni/latest/jni/objects/struct.JCharSequence.html#method.length), [JString methods](https://docs.rs/jni/0.22.4/jni/objects/struct.JString.html), [Android strings](https://developer.android.com/ndk/guides/jni-tips#utf-8_and_utf-16_strings).

JSON is reasonable only if an already versioned shared request schema justifies it: cap the Java string before conversion, cap nesting/event counts, reject unknown versions and invalid values, and return explicit errors. Here it adds serde_json to this crate plus text conversion/parsing for numeric arrays. Direct buffers require lifetime, capacity, alignment, byte-order and concurrent mutation rules; they add unnecessary unsafe ownership to a small control call. Typed copies are the narrower recommendation. [JNI direct buffer safety](https://docs.rs/jni/latest/jni/struct.Env.html#method.get_direct_buffer_address).

## Failure, cancellation, and qualification

Use `unowned_env.with_env(|env| -> Result<_, AdapterError> { ... }).resolve::<jni::errors::ThrowRuntimeExAndDefault>()`, with `AdapterError: std::error::Error + From<jni::errors::Error>`. Return the typed JNI wrapper (`JDoubleArray<'caller>` or `JString<'caller>`), not a retained raw pointer. This policy maps Rust errors/panics to Java `RuntimeException` and returns null/zero only while throwing; an already pending Java exception wins. Kotlin must treat exceptions/null as failure, never a valid timing value. Domain refusal (unknown phase, unequal local intervals, no observed boundary) should have an explicit result status/reason if it is normal UI behavior. [EnvUnowned](https://docs.rs/jni/latest/jni/struct.EnvUnowned.html), [error policy](https://docs.rs/jni/latest/jni/errors/struct.ThrowRuntimeExAndDefault.html).

Keep calls bounded and synchronous; JNI does not provide automatic coroutine cancellation of Rust work. Host cancellation/generation checks belong immediately before invocation and before consuming its result; cancellation must suppress scheduling, with no timer/polling retry. A generation check must also guard execution of any later scheduled launch. Do not put copying/JNI on the real-time audio callback. Never move `JNIEnv`/local references between threads; Android requires thread-local environments and explicit attachment for native-created Java callers. Most JNI operations are forbidden with pending exceptions, so propagate each failure immediately. [Android threads and exceptions](https://developer.android.com/ndk/guides/jni-tips).

Required implementation evidence: Android-target compile for exact locked crate; desktop dependency isolation; Kotlin/native signature agreement; CheckJNI emulator tests for null/empty/cap+1/malformed/NaN/Unicode inputs, policy refusal, exception propagation, repeated calls and cancelled/stale generations; parity fixtures using the same observed event data on desktop and Android. A JVM/CheckJNI failure must remain visible. These checks do not establish physical playback timing or completed scheduling support.
