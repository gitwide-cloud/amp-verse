//! Explicit dynamic HQ resampling. ABI is bound to a native C probe or verified pack.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub const RATE: usize = 22050;
pub const MAX_SAMPLES: usize = 30_000 * 441 - 1;
pub const BLOCK: usize = 16384;
const OUTPUT_BLOCK: usize = 65536;
fn fingerprint(path: &Path) -> Result<String> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > 64 * 1024 * 1024
    {
        return Err("Native provenance file type or size differs".into());
    }
    let mut input = fs::File::open(path)?.take(64 * 1024 * 1024 + 1);
    let mut hash = Sha256::new();
    let mut count = 0;
    let mut buffer = [0; 65536];
    loop {
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        count += n;
        if count > 64 * 1024 * 1024 {
            return Err("Native provenance file grew beyond its bound".into());
        }
        hash.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
use std::{
    ffi::{CStr, c_char, c_int, c_uint, c_ulong, c_void},
    ptr::{self, NonNull},
};

#[repr(C)]
#[derive(Clone, Copy)]
struct IoSpec {
    input: c_int,
    output: c_int,
    scale: f64,
    reserved: *mut c_void,
    flags: c_ulong,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Quality {
    precision: f64,
    phase: f64,
    passband: f64,
    stopband: f64,
    reserved: *mut c_void,
    flags: c_ulong,
}
type IoCtor = unsafe extern "C" fn(c_int, c_int) -> IoSpec;
type QualityCtor = unsafe extern "C" fn(c_ulong, c_ulong) -> Quality;
type Create = unsafe extern "C" fn(
    f64,
    f64,
    c_uint,
    *mut *const c_char,
    *const IoSpec,
    *const Quality,
    *const c_void,
) -> *mut c_void;
type Process = unsafe extern "C" fn(
    *mut c_void,
    *const c_void,
    usize,
    *mut usize,
    *mut c_void,
    usize,
    *mut usize,
) -> *const c_char;
type Delete = unsafe extern "C" fn(*mut c_void);
type Message = unsafe extern "C" fn(*mut c_void) -> *const c_char;
type Version = unsafe extern "C" fn() -> *const c_char;

fn check_abi(value: &serde_json::Value) -> Result<()> {
    use std::mem::{align_of, offset_of, size_of};
    let expected = json!({"io_size":size_of::<IoSpec>(),"io_align":align_of::<IoSpec>(),
      "io_offsets":[offset_of!(IoSpec,input),offset_of!(IoSpec,output),offset_of!(IoSpec,scale),offset_of!(IoSpec,reserved),offset_of!(IoSpec,flags)],
      "quality_size":size_of::<Quality>(),"quality_align":align_of::<Quality>(),
      "quality_offsets":[offset_of!(Quality,precision),offset_of!(Quality,phase),offset_of!(Quality,passband),offset_of!(Quality,stopband),offset_of!(Quality,reserved),offset_of!(Quality,flags)],
      "enum_size":size_of::<c_int>(),"ulong_size":size_of::<c_ulong>(),"float64_split":5,"hq":4});
    if usize::BITS != 64
        || expected
            .as_object()
            .ok_or("ABI schema")?
            .iter()
            .any(|(k, v)| value.get(k) != Some(v))
    {
        return Err("Native resampler header ABI differs from Rust bindings".into());
    }
    Ok(())
}
fn capacity(input: &[f64], rate: u32) -> Result<usize> {
    if ![16000, 22050, 44100, 48000].contains(&rate)
        || input.is_empty()
        || input.len() > 48000 * 30
        || input.iter().any(|v| !v.is_finite())
    {
        return Err("Resample input exceeds finite proof bounds".into());
    }
    let count = (input.len() as f64 * 22050. / rate as f64 + 1.) as usize;
    if count > RATE * 30 + 1 {
        return Err("Resampled duration exceeds proof bounds".into());
    }
    Ok(count)
}
unsafe fn text(pointer: *const c_char) -> Result<String> {
    if pointer.is_null() {
        return Err("Native resampler string missing".into());
    }
    // SAFETY: only trusted symbols from the hash-verified native library supply strings.
    Ok(unsafe { CStr::from_ptr(pointer) }.to_str()?.to_owned())
}
pub struct Native {
    _library: libloading::Library,
    io: IoCtor,
    quality: QualityCtor,
    create: Create,
    process: Process,
    delete: Delete,
    error: Message,
    engine: Message,
    version: String,
}
struct Handle<'a> {
    pointer: NonNull<c_void>,
    api: &'a Native,
}
impl Drop for Handle<'_> {
    fn drop(&mut self) {
        // SAFETY: each successfully created handle is owned once; library outlives it.
        unsafe { (self.api.delete)(self.pointer.as_ptr()) };
    }
}
pub struct Converted {
    pub samples: Vec<f64>,
    pub engine: String,
    pub flushed: usize,
    pub settings: serde_json::Value,
}
impl Native {
    pub fn load(path: &Path, expected_hash: &str, abi: &serde_json::Value) -> Result<Self> {
        check_abi(abi)?;
        if !path.is_absolute() {
            return Err("Native library selection must be absolute".into());
        }
        if abi["native_library_sha256"].as_str() != Some(expected_hash)
            || Path::new(
                abi["native_library_path"]
                    .as_str()
                    .ok_or("Probe native path missing")?,
            )
            .canonicalize()?
                != path.canonicalize()?
        {
            return Err("ABI probe is not bound to this native library".into());
        }
        for (name, limit) in [
            ("header", 1024 * 1024),
            ("compiler", 64 * 1024 * 1024),
            ("probe", 5 * 1024 * 1024),
        ] {
            let source = Path::new(
                abi[format!("{name}_path")]
                    .as_str()
                    .ok_or("ABI provenance path missing")?,
            );
            let hash = abi[format!("{name}_sha256")]
                .as_str()
                .ok_or("ABI provenance hash missing")?;
            if !source.is_absolute()
                || fs::metadata(source)?.len() > limit
                || fingerprint(source)? != hash
            {
                return Err("Native ABI header/compiler/probe provenance changed".into());
            }
        }
        Self::load_verified(path, expected_hash, abi)
    }
    /// Uses the immutable metadata produced by the full, pinned bundle reader.
    /// Shipped build evidence replaces build-machine compiler/probe paths only.
    pub fn load_attested(spec: &amp_structure::bundle::NativeSpec) -> Result<Self> {
        check_abi(spec.abi())?;
        Self::load_verified(spec.path(), spec.sha256(), spec.abi())
    }
    fn load_verified(path: &Path, expected_hash: &str, abi: &serde_json::Value) -> Result<Self> {
        if !path.is_absolute() {
            return Err("Native library selection must be absolute".into());
        }
        if fs::metadata(path)?.len() > 5 * 1024 * 1024 || fingerprint(path)? != expected_hash {
            return Err("Wrong native resampler identity".into());
        }
        // SAFETY: explicit provisioned library, verified ABI/hash, exact C signatures.
        unsafe {
            let library = libloading::Library::new(path)?;
            let version = text((*(library.get::<Version>(b"soxr_version\0")?))())?;
            if abi["version"].as_str() != Some(&version) {
                return Err("Native/probe resampler versions differ".into());
            }
            Ok(Self {
                io: *library.get(b"soxr_io_spec\0")?,
                quality: *library.get(b"soxr_quality_spec\0")?,
                create: *library.get(b"soxr_create\0")?,
                process: *library.get(b"soxr_process\0")?,
                delete: *library.get(b"soxr_delete\0")?,
                error: *library.get(b"soxr_error\0")?,
                engine: *library.get(b"soxr_engine\0")?,
                version,
                _library: library,
            })
        }
    }
    pub fn version(&self) -> &str {
        &self.version
    }
    pub fn stream(&self, rate: u32) -> Result<Stream<'_>> {
        if ![16000, 22050, 44100, 48000].contains(&rate) {
            return Err("Native rate is not qualified".into());
        }
        let (handle, settings) = if rate == RATE as u32 {
            (None, json!({"bypass":true}))
        } else {
            // SAFETY: hash/header ABI verified at load; exact repr(C) constructor types.
            let (io, quality) = unsafe { ((self.io)(5, 5), (self.quality)(4, 0)) };
            if io.input != 5
                || io.output != 5
                || io.scale != 1.
                || !io.reserved.is_null()
                || quality.precision != 20.
                || quality.phase != 50.
                || quality.stopband != 1.
                || !(0. ..1.).contains(&quality.passband)
                || !quality.reserved.is_null()
            {
                return Err("Native HQ constructors differ from the declared contract".into());
            }
            let mut error = ptr::null();
            // SAFETY: live validated constructor structs, one split channel, valid out pointer.
            let pointer = unsafe {
                (self.create)(
                    rate as f64,
                    RATE as f64,
                    1,
                    &mut error,
                    &io,
                    &quality,
                    ptr::null(),
                )
            };
            let handle = Handle {
                pointer: NonNull::new(pointer).ok_or("Native resampler creation failed")?,
                api: self,
            };
            if !error.is_null() {
                return Err(unsafe { text(error) }?.into());
            }
            (
                Some(handle),
                json!({"io_type_in":io.input,"io_type_out":io.output,"scale":io.scale,"io_flags":io.flags,
                "quality_precision":quality.precision,"phase_response":quality.phase,"passband_end":quality.passband,
                "stopband_begin":quality.stopband,"quality_flags":quality.flags,"runtime_spec":"null (native default)"}),
            )
        };
        Ok(Stream {
            handle,
            rate,
            received: 0,
            produced: 0,
            flushed: 0,
            output: vec![0.; OUTPUT_BLOCK],
            settings,
        })
    }
    pub fn convert(&self, input: &[f64], rate: u32) -> Result<Converted> {
        let maximum = capacity(input, rate)?;
        let mut output = Vec::with_capacity(maximum);
        let mut stream = self.stream(rate)?;
        for block in input.chunks(BLOCK) {
            stream.push(block, &mut |v| {
                output.extend_from_slice(v);
                Ok(())
            })?;
        }
        let stats = stream.finish(&mut |v| {
            output.extend_from_slice(v);
            Ok(())
        })?;
        if output.len() > maximum || output.len() != stats.samples {
            return Err("Native output capacity differs".into());
        }
        Ok(Converted {
            samples: output,
            engine: stats.engine,
            flushed: stats.flushed,
            settings: stats.settings,
        })
    }
}
pub struct Stats {
    pub samples: usize,
    pub engine: String,
    pub flushed: usize,
    pub settings: Value,
}
pub struct Stream<'a> {
    handle: Option<Handle<'a>>,
    rate: u32,
    received: usize,
    produced: usize,
    flushed: usize,
    output: Vec<f64>,
    settings: Value,
}
impl Stream<'_> {
    fn emit(&mut self, count: usize, sink: &mut impl FnMut(&[f64]) -> Result<()>) -> Result<()> {
        if count > self.output.len()
            || count > MAX_SAMPLES.saturating_sub(self.produced)
            || self.output[..count].iter().any(|v| !v.is_finite())
        {
            return Err("Native output shape or finite bound differs".into());
        }
        sink(&self.output[..count])?;
        self.produced += count;
        Ok(())
    }
    pub fn push(
        &mut self,
        input: &[f64],
        sink: &mut impl FnMut(&[f64]) -> Result<()>,
    ) -> Result<()> {
        let maximum = MAX_SAMPLES as u64 * self.rate as u64 / RATE as u64 + 2;
        if input.is_empty()
            || input.len() > BLOCK
            || input.iter().any(|v| !v.is_finite())
            || self.received as u64 + input.len() as u64 > maximum
        {
            return Err("Native input block shape or duration differs".into());
        }
        self.received += input.len();
        let count = if let Some(handle) = &self.handle {
            let source = [input.as_ptr()];
            let mut destination = [self.output.as_mut_ptr()];
            let mut done = 0;
            let mut consumed = 0;
            // SAFETY: one split channel; buffers and count out pointers are live and bounded.
            let error = unsafe {
                (handle.api.process)(
                    handle.pointer.as_ptr(),
                    source.as_ptr().cast(),
                    input.len(),
                    &mut consumed,
                    destination.as_mut_ptr().cast(),
                    self.output.len(),
                    &mut done,
                )
            };
            if !error.is_null() {
                return Err(unsafe { text(error) }?.into());
            }
            if consumed != input.len() {
                return Err(
                    "Native resampler did not consume the entire bounded input block".into(),
                );
            }
            done
        } else {
            self.output[..input.len()].copy_from_slice(input);
            input.len()
        };
        self.emit(count, sink)
    }
    pub fn finish(mut self, sink: &mut impl FnMut(&[f64]) -> Result<()>) -> Result<Stats> {
        if self.received == 0 {
            return Err("Native stream has no input".into());
        }
        let engine = if self.handle.is_some() {
            let mut drained = false;
            for _ in 0..32 {
                let handle = self.handle.as_ref().ok_or("Native handle missing")?;
                let mut destination = [self.output.as_mut_ptr()];
                let mut done = 0;
                // SAFETY: null outer input declares EOF; output remains one bounded split channel.
                let error = unsafe {
                    (handle.api.process)(
                        handle.pointer.as_ptr(),
                        ptr::null(),
                        0,
                        ptr::null_mut(),
                        destination.as_mut_ptr().cast(),
                        self.output.len(),
                        &mut done,
                    )
                };
                if !error.is_null() {
                    return Err(unsafe { text(error) }?.into());
                }
                self.emit(done, sink)?;
                self.flushed += done;
                if done == 0 {
                    drained = true;
                    break;
                }
            }
            if !drained {
                return Err("Native resampler tail exceeded its bounded drain".into());
            }
            let handle = self.handle.as_ref().ok_or("Native handle missing")?;
            // SAFETY: the uniquely owned handle and its library remain alive.
            let error = unsafe { (handle.api.error)(handle.pointer.as_ptr()) };
            if !error.is_null() {
                return Err(unsafe { text(error) }?.into());
            }
            unsafe { text((handle.api.engine)(handle.pointer.as_ptr())) }?
        } else {
            "matching-rate bypass".into()
        };
        Ok(Stats {
            samples: self.produced,
            engine,
            flushed: self.flushed,
            settings: self.settings,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    #[test]
    fn unsupported_nonfinite_and_excess_duration_are_rejected_before_ffi() {
        assert!(capacity(&[], 44100).is_err());
        assert!(capacity(&[f64::NAN], 44100).is_err());
        assert!(capacity(&[0.], 0).is_err());
        assert!(capacity(&vec![0.; 48000 * 30 + 1], 48000).is_err());
        assert!(capacity(&[0.; 1001], 44100).is_ok());
    }
    #[test]
    fn unproven_native_layout_is_rejected_before_loading() {
        assert!(check_abi(&json!({})).is_err());
        let mut abi = json!({"io_size":32,"io_align":8,"io_offsets":[0,4,8,16,24],
            "quality_size":48,"quality_align":8,"quality_offsets":[0,8,16,24,32,40],
            "enum_size":4,"ulong_size":std::mem::size_of::<c_ulong>(),"float64_split":5,"hq":4});
        assert!(check_abi(&abi).is_ok());
        abi["enum_size"] = json!(2);
        assert!(check_abi(&abi).is_err());
    }
    pub(crate) fn bypass() -> Stream<'static> {
        Stream {
            handle: None,
            rate: RATE as u32,
            received: 0,
            produced: 0,
            flushed: 0,
            output: vec![0.; OUTPUT_BLOCK],
            settings: json!({"bypass":true}),
        }
    }
    #[test]
    fn streaming_bypass_keeps_all_values_across_block_partitions() {
        let input: Vec<_> = (0..60001).map(|i| (i as f64 * 0.017).sin() * 2.1).collect();
        for block in [1, 513, BLOCK] {
            let mut stream = bypass();
            let mut actual = Vec::new();
            for part in input.chunks(block) {
                stream
                    .push(part, &mut |v| {
                        actual.extend_from_slice(v);
                        Ok(())
                    })
                    .unwrap();
            }
            let stats = stream
                .finish(&mut |v| {
                    actual.extend_from_slice(v);
                    Ok(())
                })
                .unwrap();
            assert_eq!(actual, input);
            assert_eq!(stats.samples, input.len());
            assert_eq!(stats.flushed, 0);
        }
    }
    #[test]
    fn invalid_or_over_budget_output_never_reaches_the_sink() {
        let mut stream = bypass();
        let mut calls = 0;
        let mut sink = |_: &[f64]| {
            calls += 1;
            Ok(())
        };
        assert!(stream.push(&[f64::INFINITY], &mut sink).is_err());
        assert!(stream.push(&vec![0.; BLOCK + 1], &mut sink).is_err());
        stream.produced = MAX_SAMPLES - 1;
        assert!(stream.push(&[0.; 2], &mut sink).is_err());
        assert_eq!(calls, 0);
    }
    #[test]
    fn empty_input_and_sink_failures_remain_errors() {
        assert!(bypass().finish(&mut |_| Ok(())).is_err());
        assert!(
            bypass()
                .push(&[0.], &mut |_| Err("destination failed".into()))
                .is_err()
        );
    }
}
