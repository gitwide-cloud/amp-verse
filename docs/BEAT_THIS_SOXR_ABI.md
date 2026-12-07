# Developer-only SoXR ABI and parity contract

Research date: 2026-12-07. This note specifies an optional, explicitly supplied
native library for a standalone Rust proof. It adds no base-player dependency,
ships no native binary, and authorizes no binary redistribution or release,
music-library mutation, or production resampling change.

## Source pins

The Python reference is `soxr==0.5.0.post1`, tag commit
`ebe422ceaf44c240bfc8e43a7e1dc023d9d584ba`. Its `libsoxr` gitlink is
`edbdb4081db14eb21729b57c4f2c813514ad0259`, in the maintainer's modified
libsoxr fork. Pin both commits; package version and the native `0.1.3` API
version alone do not identify a native build. Sources:
[wrapper tree](https://github.com/dofuuz/python-soxr/tree/ebe422ceaf44c240bfc8e43a7e1dc023d9d584ba),
[native header](https://github.com/dofuuz/soxr/blob/edbdb4081db14eb21729b57c4f2c813514ad0259/src/soxr.h),
[native implementation](https://github.com/dofuuz/soxr/blob/edbdb4081db14eb21729b57c4f2c813514ad0259/src/soxr.c).

## C types, layout, and calling convention

The header exposes ordinary C linkage. Bind functions with Rust `extern "C"`
and mirror structs with `#[repr(C)]`; neither packed structs nor Rust's native
layout is appropriate. The stream handle is an opaque `struct soxr *`;
`soxr_error_t` is `const char *`, with null meaning success. Input is
`const void *`; output is `void *`. C `size_t` maps to Rust `usize`, C `unsigned`
to `std::ffi::c_uint`, C `unsigned long` to `std::ffi::c_ulong`, and `double`
to `f64`. In particular, `unsigned long` is 32 bits on Windows x64 and 64 bits
on LP64 Linux x64: do not use `u64` or `usize` unconditionally. Reserved `e`
fields are actual mutable `void *` pointers, not integers or byte padding.
The following field sequences come directly from the
[pinned public header](https://github.com/dofuuz/soxr/blob/edbdb4081db14eb21729b57c4f2c813514ad0259/src/soxr.h).

| Struct | Fields in declaration order (C type) |
| --- | --- |
| `soxr_io_spec_t` | `itype` (`soxr_datatype_t`), `otype` (`soxr_datatype_t`), `scale` (`double`), `e` (`void *`), `flags` (`unsigned long`) |
| `soxr_quality_spec_t` | `precision`, `phase_response`, `passband_end`, `stopband_begin` (each `double`), `e` (`void *`), `flags` (`unsigned long`) |
| `soxr_runtime_spec_t` | `log2_min_dft_size`, `log2_large_dft_size`, `coef_size_kbytes`, `num_threads` (each `unsigned`), `e` (`void *`), `flags` (`unsigned long`) |

`soxr_datatype_t` is a C enum, not a pointer or byte. Ordinary MSVC/GCC/Clang
builds here use a 32-bit enum ABI, representable by `c_int` for the listed
values. A native build using nonstandard enum-size options must be rejected
unless its matching ABI is proven. `SOXR_FLOAT64_I = 1` means interleaved
double samples; `SOXR_FLOAT64_S = 5` means an array of channel-buffer pointers.
Passing a flat double buffer while selecting `_S` is invalid even for mono.
[Header enum and I/O types](https://github.com/dofuuz/soxr/blob/edbdb4081db14eb21729b57c4f2c813514ad0259/src/soxr.h).

For ordinary 64-bit Windows (LLP64) and Linux (LP64) layouts, I/O field offsets
are `0,4,8,16,24`, size 32, alignment 8; quality offsets are
`0,8,16,24,32,40`, size 48, alignment 8; runtime offsets are `0,4,8,12,16,24`,
size 32, alignment 8. These are consequences of the target C ABI, not extra
header guarantees. Verify `sizeof`, `_Alignof`/`alignof`, enum width and
`offsetof` using a small C probe compiled against the exact loaded library's
header/toolchain, compared with Rust `size_of`, `align_of`, and `offset_of!`.
On 32-bit targets the alignment rules differ; do not extrapolate these sizes.

## Required symbols and exact prototypes

These are the prototypes in the
[pinned header](https://github.com/dofuuz/soxr/blob/edbdb4081db14eb21729b57c4f2c813514ad0259/src/soxr.h):

```c
soxr_t soxr_create(double input_rate, double output_rate, unsigned num_channels,
    soxr_error_t *error, const soxr_io_spec_t *io,
    const soxr_quality_spec_t *quality, const soxr_runtime_spec_t *runtime);
soxr_error_t soxr_process(soxr_t, soxr_in_t in, size_t ilen, size_t *idone,
    soxr_out_t out, size_t olen, size_t *odone);
void soxr_delete(soxr_t);
soxr_error_t soxr_error(soxr_t);
const char *soxr_engine(soxr_t);
const char *soxr_version(void);
double soxr_delay(soxr_t);
soxr_io_spec_t soxr_io_spec(soxr_datatype_t itype, soxr_datatype_t otype);
soxr_quality_spec_t soxr_quality_spec(unsigned long recipe, unsigned long flags);
```

The two spec constructors return structs **by value**; their function pointer
types must declare these exact `repr(C)` return types. Resolve each symbol to
its exact typed signature using a dynamic loader's typed symbol facility;
never transmute an address into a guessed signature or generic function.
Keep the loaded library alive through every call, handle deletion, and borrowed
error/engine/version-string access. Copy those strings while the library and
handle remain valid, and do not free them. Check both creation error and null
handle; delete each successfully created handle exactly once, including error
paths. `soxr_strerror` is a header macro, not a required exported function.

All lengths/counts are frames (samples per channel). Native `idone`/`odone`
are pointers to `size_t`; creation's error out-parameter is a pointer to
`const char *`. An input length of zero alone does not signal final input;
the null input pointer does. Check every processing error before proceeding.
The reference wrapper passes a null `idone`, which the pinned native
implementation handles by accepting the supplied input length, buffering as
necessary. An implementation that supplies `idone` must honor partial input
consumption instead of skipping unconsumed frames.
[Header conventions and native processing](https://github.com/dofuuz/soxr/blob/edbdb4081db14eb21729b57c4f2c813514ad0259/src/soxr.c).

## HQ settings

Match the wrapper by calling `soxr_io_spec(dtype, dtype)` and
`soxr_quality_spec(4, 0)`, then `soxr_create(..., &io, &quality, NULL)`.
`SOXR_HQ` aliases `SOXR_20_BITQ = 4`; no additional phase, steep-filter,
double-precision, or variable-rate flags are requested. Float64 I/O does not
itself request `SOXR_DOUBLE_PRECISION` (16). A null runtime spec requests the
library default, documented as `soxr_runtime_spec(1)`.
[Wrapper constructors](https://github.com/dofuuz/python-soxr/blob/ebe422ceaf44c240bfc8e43a7e1dc023d9d584ba/src/soxr_ext.cpp),
[quality constants](https://github.com/dofuuz/soxr/blob/edbdb4081db14eb21729b57c4f2c813514ad0259/src/soxr.h).

Do not hand-fill quality using the approximate header comments. The constructor
computes precision 20, phase response 50, stopband 1, the passband from its
precision formula, a null reserved pointer, and internally adds
`RESET_ON_CLEAR = (1u << 31)` to the requested zero flags. Thus a constructor
result's `flags` need not be zero. The I/O constructor sets scale 1, reserved
pointer null and flags zero. Capture returned spec fields as receipts.
[Spec constructors](https://github.com/dofuuz/soxr/blob/edbdb4081db14eb21729b57c4f2c813514ad0259/src/soxr.c),
[internal flag](https://github.com/dofuuz/soxr/blob/edbdb4081db14eb21729b57c4f2c813514ad0259/src/internal.h).

## Pinned Python buffer and flush behavior

The public `resample()` preserves an ndarray's supported dtype; non-ndarray
inputs are first converted to float32. Mono is temporarily shaped `[frames,1]`
then squeezed back to one dimension. Critically, it selects the split-channel
path whenever `x.strides[0] == x.itemsize`, including ordinary contiguous mono
float64; otherwise it selects the interleaved C-contiguous path. The streaming
`ResampleStream(dtype='float64')` always makes input C-contiguous and selects
the interleaved float64 datatype. A flat/interleaved Rust mono proof must
explicitly report this layout difference from public mono `resample()` and
prove numerical parity against it rather than claiming identical dispatch.
[Python dispatch](https://github.com/dofuuz/python-soxr/blob/ebe422ceaf44c240bfc8e43a7e1dc023d9d584ba/src/soxr/__init__.py),
[native wrapper paths](https://github.com/dofuuz/python-soxr/blob/ebe422ceaf44c240bfc8e43a7e1dc023d9d584ba/src/soxr_ext.cpp).

For this proof's contiguous one-dimensional float64 Python reference, select
`SOXR_FLOAT64_S = 5` for both constructor arguments, with one channel. The
Rust-side pointer pattern corresponding to the pinned split path is:

```rust
// ffi_process has the exact extern "C" signature above; handle is valid.
// Output has already been allocated to olen f64 elements, not just reserved.
let ibufs: [*const f64; 1] = [input.as_ptr().add(idx)];
let mut obufs: [*mut f64; 1] = [output.as_mut_ptr().add(out_pos)];
let mut odone: usize = 0;
let error = ffi_process(
    handle, ibufs.as_ptr().cast(), chunk_frames, std::ptr::null_mut(),
    obufs.as_mut_ptr().cast(), olen - out_pos, &mut odone,
);
// Check error and odone <= olen - out_pos, then out_pos += odone.
// Rebuild obufs at the new out_pos before every call, including flush.
let mut obufs: [*mut f64; 1] = [output.as_mut_ptr().add(out_pos)];
odone = 0;
let error = ffi_process(
    handle, std::ptr::null(), 0, std::ptr::null_mut(),
    obufs.as_mut_ptr().cast(), olen - out_pos, &mut odone,
);
// Check error/count again; add this final odone and truncate to out_pos.
```

This is an unsafe FFI pattern, not a complete safe function: all pointer
arithmetic and calls require an enclosing audited unsafe block, validated
bounds, finite inputs/rates, lifetime guarantees and cleanup. Both the pointer
arrays and their backing buffers must outlive each call. The input argument
is the address of a one-element pointer array, cast to `const void *`;
the output argument is the address of a one-element pointer array, cast to
`void *`. At flush, the **outer input pointer** is null; an array containing a
null inner pointer does not express end-of-input. An output pointer array is
still supplied. In mono, a sample offset equals the frame offset; in the
general split wrapper each channel's output base is `y + olen * ch + out_pos`.
The reference makes one final flush and reports that call's actual `odone`;
record that count separately from preflush output and total actual length.
[Exact split-channel pointers and flush](https://github.com/dofuuz/python-soxr/blob/ebe422ceaf44c240bfc8e43a7e1dc023d9d584ba/src/soxr_ext.cpp).

For public whole-array `resample()`, both split and interleaved paths use:

1. `ilen = input frame count`; `olen = size_t(ilen * out_rate / in_rate + 1)`.
   This is a truncating floating conversion, not a `ceil` allocation rule.
   Allocate and zero `olen * channels` samples with checked arithmetic.
2. `div_len = size_t(max(1000.0, 48000 * in_rate / out_rate))`.
   Loop over input in those frame chunks. Each `soxr_process` receives null
   `idone`, remaining output capacity `olen - out_pos`, and an `odone` pointer.
   Advance `out_pos` by actual `odone`. Interleaved sample offsets multiply
   frames by channels; split paths pass arrays of per-channel pointers.
3. Make exactly one final `soxr_process(handle, NULL, 0, NULL, ..., remaining,
   &odone)` call, add its count, delete the handle, and return only `out_pos`
   frames. The capacity is not the output-length assertion. No librosa-style
   fix-length padding is performed in this package's public `resample()`.

For streaming calls, capacity instead includes previously pending output:
`size_t(soxr_delay(handle) + ilen * (out_rate / in_rate) + 1)`. Each call uses
the same internal subdivision. Only `last=True` triggers its one null-input
flush and permanently ends that stream until `clear()`; later input raises.
This distinction matters when designing a parity fixture: concatenating
separately initialized chunks is not equivalent to a continuous stream.
[Whole-array and streaming implementation](https://github.com/dofuuz/python-soxr/blob/ebe422ceaf44c240bfc8e43a7e1dc023d9d584ba/src/soxr_ext.cpp).

The native header permits repeated processing/draining; the pinned wrapper's
single-flush behavior is the reference recipe, not a universal guarantee for
arbitrary caller capacities. Reject nonfinite/nonpositive rates, impossible
capacities and out-of-range counts before allocation/FFI. A proof should
record input/output frame counts and actual flush count, compare the actual
outputs, and fail on errors rather than silently trimming/padding to a target.

## Required build and parity receipts

Record an explicit native library path and SHA-256, OS/architecture, compiler
and target ABI, matching header SHA/source commit, C/Rust layout probe results,
resolved symbol set, `soxr_version()`, `soxr_engine(handle)`, both returned
specs, rate/channels/dtype/layout/chunk/flush settings and frame counts. Record
Python package version, Python/NumPy versions, wheel filename and SHA-256 (or
source-build manifest), extension SHA-256 and `soxr.__libsoxr_version__`.
Keep native engine/build identity separate from package version.

The wrapper normally builds its fork statically into the extension;
`USE_SYSTEM_LIBSOXR=ON` instead links an external native library. In bundled
mode the Python-reported library version is generated from git describe;
system mode calls `soxr_version()`. These strings need not match each other
even where public API macros say `0.1.3`. Capture them rather than assuming
they match. Bundled wrapper options disable OpenMP, LSR bindings, shared
library builds and VR32. Native build choices include CR32/CR64 and SIMD
engines and FFT backends; matching a `0.1.3` string alone proves neither
source identity nor numerical parity. Record those CMake options, compiler
floating-point flags and CPU/SIMD environment when available; qualify any
missing build provenance explicitly.
[Wrapper build options](https://github.com/dofuuz/python-soxr/blob/ebe422ceaf44c240bfc8e43a7e1dc023d9d584ba/CMakeLists.txt),
[bundled version template](https://github.com/dofuuz/python-soxr/blob/ebe422ceaf44c240bfc8e43a7e1dc023d9d584ba/src/csoxr_ver_vcs.cpp.in),
[system version function](https://github.com/dofuuz/python-soxr/blob/ebe422ceaf44c240bfc8e43a7e1dc023d9d584ba/src/csoxr_version.cpp),
[native build options](https://github.com/dofuuz/soxr/blob/edbdb4081db14eb21729b57c4f2c813514ad0259/CMakeLists.txt).

The optional proof must fail clearly if the supplied library is absent,
incompatible, missing symbols or fails processing. No fallback algorithm
establishes SoXR parity. Use deterministic generated PCM fixtures and measure
length, maximum absolute error and RMS error before downstream mel/head/event
comparisons. A numerical parity claim requires actual measured results for
the supplied native build; this research note is not a passing parity receipt.

libsoxr and its wrapper identify LGPL-2.1-or-later licensing; bundled FFT code
has separate notices. This developer-only plan does not package those binaries
or change application licensing/dependencies. Any future distribution is a
separate implementation and license-review task.
[Native license/header](https://github.com/dofuuz/soxr/blob/edbdb4081db14eb21729b57c4f2c813514ad0259/src/soxr.h),
[wrapper license packaging](https://github.com/dofuuz/python-soxr/blob/ebe422ceaf44c240bfc8e43a7e1dc023d9d584ba/CMakeLists.txt).
