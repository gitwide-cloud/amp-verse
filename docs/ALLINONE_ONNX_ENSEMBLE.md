# Eight-fold runtime qualification

Developer evidence only. Builds on PR174 genuine original model parity and PR176
single-fold dynamic ONNX proof. Each fold retains strict checkpoint loading,
unchanged references, six short/full/long test lengths, fixed logits tolerances,
300s deadline, two CPU threads,8GiB address ceiling and2GiB lifetime peak RSS.
The workflow runs at most two folds concurrently, never eight on one machine.

Save reference and runtime raw logits for65 and10241 synthetic frames. The final
job requires exactly eight distinct fold identities, matching source/runtime and
checkpoint pins, intact models and bounded float32 logit files with matching
hashes/shapes and identical inputs across folds. Average raw logits, then sigmoid
the first three channels and softmax the ten labels. Compare ensemble probabilities
at the existing atol1e-5/rtol1e-5; averaging probabilities first is not equivalent.

All eight folds must pass their own six-length execution before aggregation runs.
Persist numerical and memory receipts plus failure logs; never replace a failed
fold with another fold or relabel a scalar/reference result as ONNX execution.

Acceptance pending. This does not qualify Rust integration, real stem input,
section/beat accuracy, model pack deployment or automatic library reanalysis.
RC47 stays immutable and model approval remains disabled. No owner media used.
