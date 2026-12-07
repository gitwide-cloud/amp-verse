//! Developer-only dynamic HQ parity. ABI is checked against a native C probe.
use super::*;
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
    if count > frontend::MAX_SAMPLES + 1 {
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
pub(super) struct Native {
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
pub(super) struct Converted {
    pub samples: Vec<f64>,
    pub engine: String,
    pub flushed: usize,
    pub settings: serde_json::Value,
}
impl Native {
    pub fn load(path: &Path, expected_hash: &str, abi: &serde_json::Value) -> Result<Self> {
        check_abi(abi)?;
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
            if fs::metadata(source)?.len() > limit || fingerprint(source)? != hash {
                return Err("Native ABI header/compiler/probe provenance changed".into());
            }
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
    pub fn convert(&self, input: &[f64], rate: u32) -> Result<Converted> {
        let count = capacity(input, rate)?;
        if rate == 22050 {
            return Ok(Converted {
                samples: input.to_vec(),
                engine: "matching-rate bypass".into(),
                flushed: 0,
                settings: json!({"bypass":true}),
            });
        }
        // SAFETY: checked native ABI; constructors return the declared repr(C) values.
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
        // SAFETY: valid constructor structs, one split channel, live error out pointer.
        let pointer = unsafe {
            (self.create)(
                rate as f64,
                22050.,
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
        let mut output = vec![0f64; count];
        let mut produced = 0;
        let chunk = (48000. * rate as f64 / 22050.).max(1000.) as usize;
        for block in input.chunks(chunk) {
            let source = [block.as_ptr()];
            // SAFETY: produced never exceeds initialized output capacity; one channel.
            let mut destination = [unsafe { output.as_mut_ptr().add(produced) }];
            let mut done = 0;
            // SAFETY: pointer arrays and buffers outlive this synchronous call. Null
            // idone matches the reference's accept/buffer-all-input contract.
            let error = unsafe {
                (self.process)(
                    handle.pointer.as_ptr(),
                    source.as_ptr().cast(),
                    block.len(),
                    ptr::null_mut(),
                    destination.as_mut_ptr().cast(),
                    count - produced,
                    &mut done,
                )
            };
            if !error.is_null() {
                return Err(unsafe { text(error) }?.into());
            }
            if done > count - produced {
                return Err("Native resampler output count invalid".into());
            }
            produced += done;
        }
        // SAFETY: same checked output offset; outer null input is the one final flush.
        let mut destination = [unsafe { output.as_mut_ptr().add(produced) }];
        let mut flushed = 0;
        let error = unsafe {
            (self.process)(
                handle.pointer.as_ptr(),
                ptr::null(),
                0,
                ptr::null_mut(),
                destination.as_mut_ptr().cast(),
                count - produced,
                &mut flushed,
            )
        };
        if !error.is_null() {
            return Err(unsafe { text(error) }?.into());
        }
        if flushed > count - produced {
            return Err("Native flush count invalid".into());
        }
        let error = unsafe { (self.error)(handle.pointer.as_ptr()) };
        if !error.is_null() {
            return Err(unsafe { text(error) }?.into());
        }
        output.truncate(produced + flushed);
        if output.iter().any(|v| !v.is_finite()) {
            return Err("Resampled output is not finite".into());
        }
        // SAFETY: handle and library remain live while copying this owned string.
        let engine = unsafe { text((self.engine)(handle.pointer.as_ptr())) }?;
        Ok(Converted {
            samples: output,
            engine,
            flushed,
            settings: json!({"io_type_in":io.input,"io_type_out":io.output,"scale":io.scale,"io_flags":io.flags,
                "quality_precision":quality.precision,"phase_response":quality.phase,"passband_end":quality.passband,
                "stopband_begin":quality.stopband,"quality_flags":quality.flags,"runtime_spec":"null (native default)"}),
        })
    }
}

#[cfg(test)]
mod tests {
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
}

#[derive(Deserialize)]
pub(super) struct Case {
    name: String,
    source_rate: u32,
    source_samples: usize,
    output_samples: usize,
    input: FixtureFile,
    output: FixtureFile,
}
pub(super) fn verify(
    root: &Path,
    native: &Native,
    cases: &[Case],
) -> Result<Vec<serde_json::Value>> {
    let mut required = BTreeMap::new();
    for rate in [16000, 44100, 48000] {
        for count in [1, 513, 1001, rate as usize * 8 + 17] {
            required.insert(format!("hq-{rate}-{count}"), (rate, count));
        }
    }
    required.insert("matching-rate-bypass".into(), (22050, 513));
    if cases.len() != required.len() {
        return Err("All thirteen resample oracles are required".into());
    }
    let mut results = Vec::new();
    for case in cases {
        if required.remove(&case.name) != Some((case.source_rate, case.source_samples))
            || case.source_samples > 48000 * 30
            || case.output_samples > frontend::MAX_SAMPLES + 1
        {
            return Err("Resample oracle identity or bounds differ".into());
        }
        let input = doubles(root, &case.input, case.source_samples)?;
        let expected = doubles(root, &case.output, case.output_samples)?;
        let converted = native.convert(&input, case.source_rate)?;
        if converted.samples.len() != expected.len() {
            return Err("Native/Python resample lengths differ".into());
        }
        let mut maximum = 0f64;
        let mut square = 0f64;
        let mut f32_maximum = 0f32;
        for (&a, &b) in converted.samples.iter().zip(&expected) {
            let error = (a - b).abs();
            maximum = maximum.max(error);
            square += error * error;
            f32_maximum = f32_maximum.max((a as f32 - b as f32).abs());
        }
        if maximum > 1e-7 || f32_maximum > 1e-6 {
            return Err(
                format!("Native/wheel HQ parity differs for{}: {maximum}", case.name).into(),
            );
        }
        results.push(json!({"name":case.name,"source_rate":case.source_rate,"source_samples":input.len(),
            "output_samples":expected.len(),"max_f64_error":maximum,"rms_error":if expected.is_empty(){0.}else{(square/expected.len() as f64).sqrt()},
            "max_f32_error":f32_maximum,"first_error":converted.samples.first().zip(expected.first()).map(|(a,b)|(a-b).abs()),
            "last_error":converted.samples.last().zip(expected.last()).map(|(a,b)|(a-b).abs()),"engine":converted.engine,
            "flushed_samples":converted.flushed,"settings":converted.settings,"native_version":native.version()}));
    }
    Ok(results)
}
